//! CSS: parser, selectores, cascada, variables y valores calculados.
use crate::app::hands::touch;
use crate::adblock::id_name;
use crate::html::{DOC, Dom, FRAG, ON, SVG, Sheet};
use crate::moves::{self, D, Ease, Frame, Frames, Moves};
use crate::paint::{Rule as Face, Webs, font_family};
use crate::shade::{self, Shade, Shades};
use crate::util::*;
use crate::{a, is, net, sw};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};

/// El sistema pide que no haya animaciones (`prefers-reduced-motion`).
pub static CALM: AtomicBool = AtomicBool::new(false);
/// La persona prefiere las webs con fondo oscuro.
pub static DARK: AtomicBool = AtomicBool::new(false);

/// Contexto de cálculo: escala de pantalla, ventana y tamaño de letra de la raíz.
#[derive(Clone, Copy, PartialEq)]
pub struct Env { pub s: f32, pub vw: f32, pub vh: f32, pub rem: f32, /** es para imprimir */ pub paper: bool, /** ancho y alto del contenedor en el que se está, o 0 si no hay */ pub cq: [f32; 2] }

/// px + pct*base; k: 0 auto/none, 1 valor, 2 min-content, 3 max-content, 4 fit-content
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Len { pub px: f32, pub pct: f32, pub k: u8, /** topes de min(), max() y clamp(): su sitio en `CAPS`, o 0 */ pub cap: u16 }
pub const ZERO: Len = Len { px: 0., pct: 0., k: 1, cap: 0 };
pub const AUTO: Len = Len { px: 0., pct: 0., k: 0, cap: 0 };
/// Lo que una medida con % lleva de más: los topes (mínimo, máximo) de min(), max() o clamp(), o la cuenta entera si no se puede resumir así. Cada una, una vez: casi ninguna medida lo lleva, y así las demás no engordan.
#[derive(PartialEq)] enum Cap { Two(f32, f32), Sum(Box<[u8]>, f32, Env) }
static CAPS: std::sync::RwLock<Vec<Cap>> = std::sync::RwLock::new(vec![]);
fn cap(c: Cap) -> u16 {
    if c == Cap::Two(f32::NEG_INFINITY, f32::INFINITY) { return 0; } let mut l = CAPS.write().unwrap_or_else(|e| e.into_inner()); if let Some(i) = l.iter().position(|x| *x == c) { return i as u16 + 1; }
    if l.len() > 4000 { return 0; } l.push(c); l.len() as u16   // límite: 4000 distintas por proceso; después, sin topes
}
impl Len {
    pub const fn px(px: f32) -> Len { Len { px, ..ZERO } }
    pub const fn pct(pct: f32) -> Len { Len { pct, ..ZERO } }
    const fn kw(k: u8) -> Len { Len { k, ..ZERO } }
    pub fn at(self, base: f32) -> f32 { let v = self.px + self.pct * base; if self.cap == 0 { return v; } match &CAPS.read().unwrap_or_else(|e| e.into_inner())[self.cap as usize - 1] { Cap::Two(lo, hi) => v.min(*hi).max(*lo), Cap::Sum(s, em, c) => { let mut k = Calc::new(c, s, *em); k.base = Some(base as f64); k.expr().map_or(v, |x| if x.px.is_nan() { 0. } else { x.px.clamp(-1e7, 1e7) as f32 }) } } }
    /// Es una medida concreta (no `auto` ni según el contenido).
    pub fn set(self) -> bool { self.k == 1 }
    pub fn fixed(self) -> bool { self.k == 1 && self.pct == 0. }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Display { None, Inline, Block, InlineBlock, ListItem, Flex, InlineFlex, Grid, InlineGrid, Table, InlineTable, RowGroup, Row, Cell, Caption, Contents }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pos { Static, Relative, Absolute, Fixed, Sticky }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Al { Auto, Start, End, Center, Stretch, Baseline, Between, Around, Evenly }
impl Al { pub fn or(self, o: Al) -> Al { if self == Al::Auto { o } else { self } } }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wsp { Normal, Nowrap, Pre, PreWrap, PreLine }
impl Wsp { pub fn wraps(self) -> bool { !matches!(self, Wsp::Nowrap | Wsp::Pre) } pub fn keeps(self) -> bool { matches!(self, Wsp::Pre | Wsp::PreWrap) } }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Va { Baseline, Sub, Super, Middle, Top, Bottom, Len }
/// "currentcolor" sin resolver.
pub const CUR: u32 = 0x00FE_FEFE;

/// Con qué se pinta un dibujo SVG: un color o, si `id` no es 0, el degradado que se llama así.
#[derive(Clone, Copy, PartialEq)]
pub struct Paint { pub c: u32, pub id: u32 }
/// Las imágenes que se guardan de un fondo, de arriba abajo.
// límite: de la cuarta en adelante no se pintan; casi nadie pone más
pub const LAYERS: usize = 3;
/// Una imagen de fondo o una máscara. `fit`: 1 cover, 2 contain. `repeat`: bit 0 en x, bit 1 en y.
#[derive(Clone, Copy, PartialEq)]
pub struct Layer { pub url: Span, /** no es un archivo: es un degradado, tal como está escrito */ pub grad: bool, pub w: Len, pub h: Len, pub x: Len, pub y: Len, pub fit: u8, pub repeat: u8 }
pub const BARE: Layer = Layer { url: NIL, grad: false, w: AUTO, h: AUTO, x: ZERO, y: ZERO, fit: 0, repeat: 3 };
/// Propiedades que se heredan.
#[derive(Clone, Copy, PartialEq)]
pub struct Inh {
    vars: u32, pub color: u32, /** `accent-color`: lo marcado de casillas y deslizadores */ pub accent: u32, pub font_px: f32, pub line_h: f32, pub letter: f32, /** relleno y trazo de los dibujos SVG, con su opacidad */ pub fill: Paint, pub stroke: Paint, pub stroke_w: f32, pub fill_a: f32, pub stroke_a: f32, /** 1: relleno par e impar; luego dos bits para las puntas y dos para las uniones */ pub pen: u8, pub sp_h: f32, pub sp_v: f32, /** opacidad dentro de un dibujo SVG, ya multiplicada; las cajas llevan la suya en `Style::op` */ pub alpha: f32, pub indent: Len, pub weight: u16, pub family: u16, /** `text-shadow` */ pub shade: Shades,
    /// 0 normal, 1 factor, 2 px
    pub lh_kind: u8,
    pub align: Al, pub wsp: Wsp, pub list: u8, pub transform: u8, pub deco: u8, pub italic: bool, pub visible: bool, pub collapse: bool, pub break_word: bool, /** `cursor` (`app::Cursor`; 0: el que toque) */ pub cursor: u8, /** `pointer-events: none`: los clics lo atraviesan */ pub ghost: bool, /** `user-select: none`: no se puede seleccionar */ pub nosel: bool, /** está dentro de algo con el fondo recortado por las letras */ pub lit: bool, /** `print-color-adjust: exact`: al imprimir, con sus fondos y sus colores */ pub exact: bool, /** el título de la tabla va debajo */ pub below: bool, /** `color-scheme`: 1 si va en oscuro; 2, aún no se ha dicho */ pub dark: u8,
}
#[derive(Clone, Copy, PartialEq)]
pub struct Style {
    pub i: Inh,
    pub w: Len, pub h: Len, pub min_w: Len, pub max_w: Len, pub min_h: Len, pub max_h: Len,
    pub m: [Len; 4], pub p: [Len; 4], pub inset: [Len; 4], pub radius: [Len; 4], /** `box-shadow` */ pub shade: Shades,
    pub bw: [f32; 4], pub bc: [u32; 4], pub bs: [u8; 4], pub bg: u32, /** la raya que rodea la caja sin ocupar sitio (`outline`): grosor y separación, color y cómo es */ pub ol: [f32; 2], pub oc: u32, pub os: u8,
    /** `object-fit`: 0 `fill`, 1 `contain`, 2 `cover`, 3 `none`, 4 `scale-down` */ pub fit: u8, pub back: [Layer; LAYERS], /** el fondo solo se ve a través de las letras */ pub btext: bool, /** forma que recorta el fondo */ pub mask: Layer, /** `clip-path` y `filter`, como están escritos, y `mix-blend-mode` */ pub snip: Span, pub filt: Span, /** `backdrop-filter`: lo que se le hace a lo de debajo */ pub glass: Span, pub blend: u8, /** lleva un degradado de máscara: no se dibuja el desvanecido, pero sí que nada se vea fuera de su caja */ pub crop: bool,
    pub z: Option<i32>, pub display: Display, pub pos: Pos, pub flt: u8, pub clear: u8, pub border_box: bool, pub clip: bool, /** `overflow` a lo ancho (3 bits) y a lo alto (3): 0 `visible`, 1 `hidden`, 2 `clip`, 3 `auto`, 4 `scroll`; otro si no quiere barra y el último si va desenfocado (`filter`) */ pub roll: u8, /** color del texto de ayuda de un campo; 0, el de siempre */ pub hint: u32, /** lo de dentro no cuenta para su ancho (`container-type`, `contain`) */ pub tight: bool, /** hace de contenedor: 1 por su ancho, 2 también por su alto; y cómo se llama */ pub cont: u8, pub cname: Atom, /** el grupo de variables es suyo, no heredado */ pub own: bool, pub valign: Va, pub valign_len: Len,
    pub col: bool, pub rev: bool, pub wrap: bool, pub justify: Al, pub items: Al, pub self_: Al, pub jitems: Al, pub jself: Al, pub acontent: Al,
    pub grow: f32, pub shrink: f32, pub basis: Len, pub order: i32, pub gap_r: Len, pub gap_c: Len,
    pub gcols: Span, pub grows: Span, pub gareas: Span, pub gcol: Span, pub grow_: Span, pub garea: Span, pub gauto_rows: Span, pub gflow_col: bool,
    pub content: Span, pub has_content: bool, /** `table-layout: fixed`: las columnas no dependen de lo que llevan */ pub tfixed: bool, /** lo que no cabe acaba en «…» */ pub ellip: bool, /** `appearance: none`: la página dibuja ella el control */ pub plain: bool, /** un deslizador: 1 de arriba abajo, 2 al revés, 4 de abajo arriba */ pub up: u8, /** líneas que se enseñan como mucho, o 0 */ pub clamp: u8, /** al imprimir: 1 empieza hoja, 2 la acaba, 4 no se parte, 8 no se separa de lo siguiente */ pub cut: u8, /** `touch-action`, lo que no deja hacer con los dedos: 1 mover a lo ancho, 2 a lo alto y 4 agrandar */ pub palm: u8, pub aspect: f32, pub op: f32,
    /// Lo que se mueve, en trozos sueltos separados por `\x01`: `translate`, `rotate`, `scale` y `transform`; las animaciones; y las transiciones. Y alrededor de qué punto se transforma.
    pub tr: Span, pub orig: Span, pub anim: Span, pub trans: Span,
}
const NIL: Span = Span { o: 0, l: 0 };
const ACCENT: u32 = 0xFF0B_57D0;
impl Style {
    /// ¿Se puede desplazar a mano lo de dentro, a lo ancho y a lo alto?
    pub fn rolls(&self) -> [bool; 2] { let (x, y) = (self.roll & 7, self.roll >> 3 & 7); let f = |a: u8, b: u8| a > 2 || (a == 0 && b != 0 && b != 2); [f(x, y), f(y, x)] }
    fn vars(&self) -> (u32, bool) { (self.i.vars, self.own) }
    /// ¿Se ve su caja?
    pub fn decorated(&self) -> bool { self.bg >> 24 != 0 || self.back.iter().any(|b| !b.url.is_empty()) || self.bw.iter().any(|&w| w != 0.) || self.shade.iter().any(Shade::seen) || self.rings() }
    pub fn rings(&self) -> bool { self.os != 0 && self.ol[0] > 0. }
    pub const INITIAL: Style = Style {
        i: Inh { vars: NONE, color: 0xFF00_0000, accent: ACCENT, font_px: 16., line_h: 0., letter: 0., fill: Paint { c: 0xFF00_0000, id: 0 }, stroke: Paint { c: 0, id: 0 }, stroke_w: 1., fill_a: 1., stroke_a: 1., pen: 0, sp_h: 0., sp_v: 0., alpha: 1., indent: ZERO, weight: 400, family: 0, shade: shade::NONE, lh_kind: 0, align: Al::Start, wsp: Wsp::Normal, list: 1, transform: 0, deco: 0, italic: false, visible: true, collapse: false, break_word: false, cursor: 0, ghost: false, nosel: false, lit: false, exact: false, below: false, dark: 0 },
        w: AUTO, h: AUTO, min_w: AUTO, max_w: AUTO, min_h: AUTO, max_h: AUTO, m: [ZERO; 4], p: [ZERO; 4], inset: [AUTO; 4], radius: [ZERO; 4], shade: shade::NONE, bw: [0.; 4], bc: [CUR; 4], bs: [0; 4], bg: 0, ol: [3., 0.], oc: CUR, os: 0,
        fit: 0, back: [BARE; LAYERS], btext: false, mask: BARE, snip: NIL, filt: NIL, glass: NIL, blend: 0, crop: false, z: None, display: Display::Inline, pos: Pos::Static, flt: 0, clear: 0, border_box: false, clip: false, roll: 0, hint: 0, tight: false, cont: 0, cname: 0, own: false, valign: Va::Baseline, valign_len: ZERO,
        col: false, rev: false, wrap: false, justify: Al::Auto, items: Al::Auto, self_: Al::Auto, jitems: Al::Auto, jself: Al::Auto, acontent: Al::Auto, grow: 0., shrink: 1., basis: AUTO, order: 0, gap_r: AUTO, gap_c: AUTO,
        gcols: NIL, grows: NIL, gareas: NIL, gcol: NIL, grow_: NIL, garea: NIL, gauto_rows: NIL, gflow_col: false, content: NIL, has_content: false, tfixed: false, ellip: false, plain: false, up: 0, clamp: 0, cut: 0, palm: 0, aspect: 0., op: 1., tr: NIL, orig: NIL, anim: NIL, trans: NIL,
    };
    pub fn inherit(par: &Style) -> Style { Style { i: par.i, ..Style::INITIAL } }
}

// ---------- escaneo ----------
fn skip_str(s: &[u8], mut p: usize) -> usize { let q = s[p]; p += 1; while p < s.len() && s[p] != q { p += if s[p] == b'\\' { 2 } else { 1 }; } (p + 1).min(s.len()) }
/// Letras que importan al cortar CSS: 1 = separadores, 2 = llaves, comillas y barra inversa.
const MARK: [u8; 256] = { let mut t = [0; 256]; let (a, b) = (b"()[];:,/! \t\n\r\x0C", b"{}\"'\\"); let mut i = 0; while i < a.len() { t[a[i] as usize] = 1; i += 1; } i = 0; while i < b.len() { t[b[i] as usize] = 3; i += 1; } t };
/// Avanza hasta uno de `stop` saltando cadenas y paréntesis.
pub fn scan_to(s: &[u8], mut p: usize, stop: &[u8]) -> usize {
    debug_assert!(stop.iter().all(|&c| MARK[c as usize] != 0)); let mut d = 0;
    while p < s.len() {
        let c = s[p]; if MARK[c as usize] == 0 { p += 1; continue; }
        if c == b'\\' { p += 2; continue; }
        if c == b'"' || c == b'\'' { p = skip_str(s, p); continue; }
        if d == 0 && stop.contains(&c) { return p; }
        if c == b'(' || c == b'[' { d += 1; } else if (c == b')' || c == b']') && d > 0 { d -= 1; }
        p += 1;
    }
    s.len()
}
/// `p` apunta a '{'; devuelve la posición de su '}'.
pub fn match_brace(s: &[u8], mut p: usize) -> usize {
    let mut d = 0;
    while p < s.len() {
        if MARK[s[p] as usize] & 2 == 0 { p += 1; continue; }
        match s[p] { b'\\' => { p += 2; continue; } b'"' | b'\'' => { p = skip_str(s, p); continue; } b'{' => d += 1, b'}' => { d -= 1; if d == 0 { return p; } } _ => {} }
        p += 1;
    }
    s.len()
}
/// Hasta 24 trozos, sin reservar memoria.
pub(crate) struct Parts<'a> { v: [&'a [u8]; 24], n: usize }
impl<'a> std::ops::Deref for Parts<'a> { type Target = [&'a [u8]]; fn deref(&self) -> &[&'a [u8]] { &self.v[..self.n] } }
pub(crate) fn split(s: &[u8], sep: u8) -> Parts<'_> {
    let mut r = Parts { v: [&[]; 24], n: 0 }; let mut p = 0;
    while r.n < 24 {
        if sep == b' ' {
            while p < s.len() && ws(s[p]) { p += 1; }
            if p >= s.len() { break; }
            let e = scan_to(s, p, b" \t\n\r\x0C"); r.v[r.n] = s.cut(p, e); r.n += 1; p = e;
        } else {
            let e = scan_to(s, p, &[sep]); let t = s.cut(p, e).trim_ascii(); if !t.is_empty() { r.v[r.n] = t; r.n += 1; }
            if e >= s.len() { break; } p = e + 1;
        }
    }
    r
}
pub(crate) fn fn_args(s: &[u8]) -> &[u8] { let Some(p) = s.findc(b'(', 0) else { return &[] }; let s = &s[p + 1..]; s.strip_suffix(b")").unwrap_or(s).trim_ascii() }

// ---------- longitudes ----------
#[derive(Clone, Copy)]
pub(crate) struct Val { pub px: f64, pub pct: f64, pub num: bool, /** topes, si es una medida con % dentro de min() o max() */ lo: f64, hi: f64 }
impl Default for Val { fn default() -> Val { Val { px: 0., pct: 0., num: false, lo: f64::NEG_INFINITY, hi: f64::INFINITY } } }
impl Val {
    fn plain(&self) -> bool { self.pct == 0. }
    fn capped(&self) -> bool { self.lo.is_finite() || self.hi.is_finite() }
    fn times(self, k: f64) -> Val { let (a, b) = if k == 0. { (f64::NEG_INFINITY, f64::INFINITY) } else if k < 0. { (self.hi * k, self.lo * k) } else { (self.lo * k, self.hi * k) }; Val { px: self.px * k, pct: self.pct * k, lo: a, hi: b, num: self.num } }
    fn plus(self, o: Val) -> Val { let (lo, hi) = if o.plain() { (self.lo + o.px, self.hi + o.px) } else if self.plain() { (o.lo + self.px, o.hi + self.px) } else { (f64::NEG_INFINITY, f64::INFINITY) }; Val { px: self.px + o.px, pct: self.pct + o.pct, num: self.num && o.num, lo, hi } }
}
pub(crate) struct Calc<'a> { s: &'a [u8], em: f32, c: &'a Env, p: usize, depth: u32, /** a qué equivale el 100 %, si ya se sabe */ base: Option<f64>, /** el resultado es aproximado: hay que rehacer la cuenta cuando se sepa */ rough: bool }
impl<'a> Calc<'a> {
    pub(crate) fn new(c: &'a Env, s: &'a [u8], em: f32) -> Self { Calc { s, em, c, p: 0, depth: 0, base: None, rough: false } }
    fn sp(&mut self) { while ws(self.s.at(self.p)) { self.p += 1; } }
    /// Comparar dos % en min()/max(): aproximado con el ancho de ventana.
    fn flat(&self, v: &Val) -> f64 { if v.num { v.px } else { (v.px + v.pct * self.c.vw as f64).min(v.hi).max(v.lo) } }
    fn least(&mut self, x: Val, y: Val) -> Val { self.rough |= !x.plain() && !y.plain(); if x.plain() == y.plain() { return if self.flat(&y) < self.flat(&x) { y } else { x }; } let (v, c) = if x.plain() { (y, x.px) } else { (x, y.px) }; Val { lo: v.lo.min(c), hi: v.hi.min(c), ..v } }
    fn most(&mut self, x: Val, y: Val) -> Val { self.least(x.times(-1.), y.times(-1.)).times(-1.) }
    pub(crate) fn expr(&mut self) -> Option<Val> {
        let mut x = self.term()?;
        loop { self.sp(); let k = match self.s.at(self.p) { b'+' => 1., b'-' => -1., _ => return Some(x) }; self.p += 1; let y = self.term()?; self.rough |= !x.plain() && !y.plain() && (x.capped() || y.capped()); x = x.plus(y.times(k)); }
    }
    fn term(&mut self) -> Option<Val> {
        let mut x = self.factor()?;
        loop {
            self.sp(); let o = self.s.at(self.p); if o != b'*' && o != b'/' { return Some(x); } self.p += 1; let y = self.factor()?;
            if o == b'/' { if !y.num || y.px == 0. { return None; } x = x.times(1. / y.px); }
            else if y.num { x = x.times(y.px); } else if x.num { x = y.times(x.px); } else { return None; }
        }
    }
    fn factor(&mut self) -> Option<Val> {
        self.sp(); self.depth += 1; if self.depth > 64 { return None; }
        let (s, c) = (self.s, self.s.at(self.p));
        if c == b'-' && (s.at(self.p + 1).is_ascii_alphabetic() || s.at(self.p + 1) == b'(') { self.p += 1; let v = self.factor()?; return Some(v.times(-1.)); }
        if c == b'(' { self.p += 1; let v = self.expr()?; self.sp(); if self.s.at(self.p) != b')' { return None; } self.p += 1; return Some(v); }
        if c.is_ascii_alphabetic() {
            let b = self.p; while s.at(self.p).is_ascii_alphabetic() || s.at(self.p) == b'-' { self.p += 1; }
            let f = &s[b..self.p]; if s.at(self.p) != b'(' { return None; } self.p += 1;
            let mut v = vec![]; loop { v.push(self.expr()?); self.sp(); if self.s.at(self.p) != b',' { break; } self.p += 1; }
            if self.s.at(self.p) != b')' { return None; } self.p += 1;
            return match f {
                b"calc" => Some(v[0]),
                b"min" => v.into_iter().reduce(|x, y| self.least(x, y)),
                b"max" => v.into_iter().reduce(|x, y| self.most(x, y)),
                b"clamp" if v.len() == 3 => { let x = self.least(v[1], v[2]); Some(self.most(v[0], x)) }
                _ => None,
            };
        }
        let b = self.p; if c == b'-' || c == b'+' { self.p += 1; }
        let mut dig = false; while s.at(self.p).is_ascii_digit() || s.at(self.p) == b'.' { dig |= s[self.p] != b'.'; self.p += 1; }
        if !dig { return None; }
        let mut n = numd(&s[b..self.p], 0.) as f64;
        if s.at(self.p) | 32 == b'e' && (s.at(self.p + 1).is_ascii_digit() || s.at(self.p + 1) == b'-') { self.p += 1; n *= 10f64.powf(numd(s.from(self.p), 0.) as f64); if s.at(self.p) == b'-' { self.p += 1; } while s.at(self.p).is_ascii_digit() { self.p += 1; } }
        if s.at(self.p) == b'%' { self.p += 1; return Some(match self.base { Some(b) => Val { px: n / 100. * b, ..Val::default() }, None => Val { pct: n / 100., ..Val::default() } }); }
        let u = self.p; while s.at(self.p).is_ascii_alphabetic() { self.p += 1; }
        if u == self.p { return Some(Val { px: n, num: true, ..Val::default() }); }
        let (sc, em, vw, vh) = (self.c.s as f64, self.em as f64, self.c.vw as f64, self.c.vh as f64); let [cw, ch] = [0, 1].map(|i| if self.c.cq[i] > 0. { self.c.cq[i] as f64 } else { [vw, vh][i] });
        let k = sw!(atom(&s[u..self.p]);
            "px" => sc, "em" => em, "rem" => self.c.rem as f64, "vw" | "dvw" | "svw" | "lvw" | "vi" => vw / 100., "vh" | "dvh" | "svh" | "lvh" | "vb" => vh / 100., "cqw" | "cqi" => cw / 100., "cqh" | "cqb" => ch / 100., "cqmin" => cw.min(ch) / 100., "cqmax" => cw.max(ch) / 100., "vmin" => vw.min(vh) / 100., "vmax" => vw.max(vh) / 100.,
            "pt" => sc * 4. / 3., "pc" => sc * 16., "in" => sc * 96., "cm" => sc * 96. / 2.54, "mm" => sc * 96. / 25.4, "ch" | "ex" => em * 0.5, "lh" => em * 1.2, _ => return None);
        Some(Val { px: n * k, ..Val::default() })
    }
}
pub fn parse_len(c: &Env, s: &[u8], em: f32) -> Option<Len> {
    let s = s.trim_ascii();
    match s { b"auto" | b"none" | b"normal" => return Some(AUTO), b"min-content" => return Some(Len::kw(2)), b"max-content" => return Some(Len::kw(3)), b"fit-content" | b"-moz-fit-content" => return Some(Len::kw(4)), _ => if s.starts_with(b"fit-content(") { return Some(Len::kw(4)); } }
    let mut k = Calc::new(c, s, em); let v = k.expr()?; k.sp();
    if k.p < s.len() || (v.num && v.px != 0.) { return None; }
    let f = |x: f64| if x.is_nan() { 0. } else { x.clamp(-1e7, 1e7) as f32 }; Some(Len { px: f(v.px), pct: if k.rough && v.plain() { 1e-9 } else { f(v.pct) }, k: 1, cap: if k.rough { cap(Cap::Sum(s.into(), em, *c)) } else if v.plain() { 0 } else { cap(Cap::Two(v.lo as f32, v.hi as f32)) } })
}
pub(crate) fn len_of(c: &Env, v: &[u8], em: f32) -> Option<Len> { parse_len(c, v, em).filter(|l| l.set()) }
/// Un `0%` que se nota que es un tanto por ciento: con un alto sin decidir no vale cero, sino lo que ocupe lo de dentro.
fn part(l: Len, v: &[u8]) -> Len { if l.k == ZERO.k && l.px == 0. && l.pct == 0. && v.ends_with(b"%") { Len { pct: f32::MIN_POSITIVE, ..l } } else { l } }
pub(crate) fn parse_num(c: &Env, s: &[u8], def: f32) -> f32 { Calc::new(c, s.trim_ascii(), 16.).expr().map_or(def, |v| if v.num { v.px } else { v.pct } as f32) }

// ---------- colores ----------
fn hex_color(h: &[u8]) -> Option<u32> {
    let d: Vec<u32> = h.iter().map(|&c| hexv(c)).collect::<Option<_>>()?; let two = |i: usize| d[i] * 16 + d[i + 1];
    match d.len() {
        3 | 4 => Some(d.get(3).map_or(255, |x| x * 17) << 24 | (d[0] * 17) << 16 | (d[1] * 17) << 8 | (d[2] * 17)),
        6 | 8 => Some(if d.len() == 8 { two(6) } else { 255 } << 24 | two(0) << 16 | two(2) << 8 | two(4)),
        _ => None,
    }
}
fn pack(c: [f64; 3], al: f64) -> u32 { let q = |v: f64| (v + 0.5).clamp(0., 255.) as u32; q(al * 255.) << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2]) }
/// Un color suelto, fuera de una página.
pub fn color(s: &[u8]) -> Option<u32> { parse_color(&Env { s: 1., vw: 0., vh: 0., rem: 16., paper: false, cq: [0.; 2] }, s, 0).filter(|&c| c != CUR) }
pub(crate) fn parse_color(c: &Env, s: &[u8], depth: u32) -> Option<u32> {
    let s = s.trim_ascii(); if s.is_empty() || depth > 4 { return None; }
    if s[0] == b'#' { return hex_color(&s[1..]); }
    let Some(par) = s.findc(b'(', 0) else {
        static MAP: OnceLock<Map<u64, u32>> = OnceLock::new();
        return sw!(atom(s); "transparent" => Some(0), "currentcolor" => Some(CUR), _ => MAP.get_or_init(|| { let mut m = Map::default(); let mut it = include_str!("datos/colores.txt").split_ascii_whitespace(); while let (Some(n), Some(v)) = (it.next(), it.next()) { m.insert(atom(n.as_bytes()), hex_color(v.as_bytes()).unwrap()); } m }).get(&atom(s)).copied());
    };
    let (f, args) = (atom(&s[..par]), fn_args(s));
    if is!(f, "light-dark") { return parse_color(c, split(args, b',').first()?, depth + 1); }
    if is!(f, "color-mix") {
        let p = split(args, b','); if p.len() < 3 { return None; }
        let mut w = [-1f64; 2]; let mut k = [0u32; 2];
        for i in 0..2 { let mut ok = None; for q in split(p[i + 1], b' ').iter() { if q.ends_with(b"%") { w[i] = numd(q, 0.) as f64 / 100.; } else { ok = parse_color(c, q, depth + 1); } } k[i] = ok.filter(|&x| x != CUR)?; }
        if w[0] < 0. { w[0] = if w[1] < 0. { 0.5 } else { 1. - w[1] }; } if w[1] < 0. { w[1] = 1. - w[0]; }
        let t = w[0] + w[1]; if t <= 0. { return None; }
        let mut r = [0f64; 4]; for i in 0..2 { let al = (k[i] >> 24) as f64 * w[i] / t; r[3] += al; for j in 0..3 { r[j] += (k[i] >> (16 - 8 * j) & 255) as f64 * al; } }
        return Some(if r[3] > 0. { pack([r[0] / r[3], r[1] / r[3], r[2] / r[3]], r[3] / 255.) } else { 0 });
    }
    let norm: Vec<u8> = args.iter().map(|&x| if x == b',' || x == b'/' { b' ' } else { x }).collect();
    let p = split(&norm, b' '); let p = if is!(f, "color") { p.get(1..)? } else { &p[..] }; if p.len() < 3 { return None; }
    let (mut v, mut pc) = ([0., 0., 0., 1f64], [false; 4]);
    for (i, t) in p.iter().take(4).enumerate() { if *t == b"none" { continue; } let x = Calc::new(c, t.strip_suffix(b"deg").unwrap_or(t), 16.).expr()?; pc[i] = !x.num; v[i] = if x.num { x.px } else { x.pct }; }
    let al = v[3].clamp(0., 1.);
    sw!(f;
        "rgb" | "rgba" => { for i in 0..3 { if pc[i] { v[i] *= 255.; } } Some(pack([v[0], v[1], v[2]], al)) },
        "color" => Some(pack([v[0] * 255., v[1] * 255., v[2] * 255.], al)),
        "hsl" | "hsla" => {
            let (h, sa, l) = (v[0].rem_euclid(360.) / 30., if pc[1] { v[1] } else { v[1] / 100. }, if pc[2] { v[2] } else { v[2] / 100. }); let k = sa * l.min(1. - l);
            let g = |n: f64| { let t = (n + h) % 12.; 255. * (l - k * (t - 3.).min(9. - t).min(1.).max(-1.)) }; Some(pack([g(0.), g(8.), g(4.)], al))
        },
        "oklch" | "oklab" => {
            let (li, mut x, mut y) = (v[0], v[1], v[2]); if pc[1] { x *= 0.4; }
            if is!(f, "oklch") { let (h, k) = (v[2].to_radians(), x); x = k * h.cos(); y = k * h.sin(); } else if pc[2] { y *= 0.4; }
            let (l, m, s) = ((li + 0.3963377774 * x + 0.2158037573 * y).powi(3), (li - 0.1055613458 * x - 0.0638541728 * y).powi(3), (li - 0.0894841775 * x - 1.291485548 * y).powi(3));
            let g = |c: f64| { let c = c.clamp(0., 1.); 255. * if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1. / 2.4) - 0.055 } };
            Some(pack([g(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s), g(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s), g(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)], al))
        },
        _ => None)
}

// ---------- @media / @supports ----------
fn media_feature(c: &Env, f: &[u8]) -> bool {
    let f = f.trim_ascii(); let (w, h) = (c.vw / c.s, c.vh / c.s);
    let val = |s: &[u8]| if let Some(k) = s.findc(b'/', 0) { numd(s[..k].trim_ascii(), 1.) / numd(s[k + 1..].trim_ascii(), 1.) } else { parse_len(c, s, 16. * c.s).filter(|l| l.px != 0.).map_or(numd(s, 0.), |l| l.px / c.s) };
    if let Some(k) = f.findc(b':', 0) {
        let v = f[k + 1..].trim_ascii();
        return sw!(atom(f[..k].trim_ascii());
            "min-width" | "min-device-width" | "min-inline-size" => w >= val(v), "max-width" | "max-device-width" | "max-inline-size" => w <= val(v), "min-height" | "min-block-size" => h >= val(v), "max-height" | "max-block-size" => h <= val(v),
            "width" | "inline-size" => w == val(v), "height" | "block-size" => h == val(v), "min-aspect-ratio" => w >= h * val(v), "max-aspect-ratio" => w <= h * val(v), "aspect-ratio" => (w - h * val(v)).abs() < 0.5,
            "orientation" => (v == b"landscape") == (w >= h), "prefers-color-scheme" => v == if DARK.load(Relaxed) && !c.paper { &b"dark"[..] } else { b"light" }, "prefers-reduced-motion" => v == if CALM.load(Relaxed) { &b"reduce"[..] } else { b"no-preference" }, "hover" | "any-hover" => v == if touch() { &b"none"[..] } else { b"hover" }, "pointer" | "any-pointer" => v == if touch() { &b"coarse"[..] } else { b"fine" }, "scripting" => v == b"enabled",
            "min-resolution" | "-webkit-min-device-pixel-ratio" => c.s >= numd(v, 0.), _ => false);
    }
    // Sintaxis de rango: (width >= 600px), (400px <= width <= 700px)
    let op = |x: &u8| b"<>=".contains(x);
    if !f.iter().any(op) { return matches!(f, b"color" | b"hover" | b"width"); }
    let ev = |s: &[u8]| match s.trim_ascii() { b"width" | b"inline-size" => w, b"height" | b"block-size" => h, b"aspect-ratio" => w / h, s => val(s) };
    let (mut p, mut left) = (0, None);
    loop {
        let e = f[p..].iter().position(op).map_or(f.len(), |x| x + p); let right = ev(&f[p..e]);
        if let Some((l, o, eq)) = left { let l: f32 = l; if !match (o, eq) { (b'<', false) => l < right, (b'<', true) => l <= right, (b'>', false) => l > right, (b'>', true) => l >= right, _ => l == right } { return false; } }
        if e >= f.len() { return true; }
        let eq = f.at(e + 1) == b'='; left = Some((right, f[e], eq)); p = e + 1 + eq as usize;
    }
}
/// "a and (b or c)", "not x"
fn condition(s: &[u8], leaf: &dyn Fn(&[u8], bool) -> bool, depth: u32) -> bool {
    let s = s.trim_ascii(); if depth > 12 { return false; }
    let (mut acc, mut or, mut neg, mut p) = (None, false, false, 0);
    while p < s.len() {
        while ws(s.at(p)) { p += 1; } if p >= s.len() { break; }
        let e = scan_to(s, p, b" \t\n\r"); let t = s.cut(p, e); p = e;
        if ieq(t, b"and") { or = false; continue; } if ieq(t, b"or") { or = true; continue; } if ieq(t, b"not") { neg = true; continue; } if ieq(t, b"only") { continue; }
        let mut v = if t[0] == b'(' { let i = fn_args(t); if i.at(0) == b'(' || istarts(i, b"not ") || istarts(i, b"selector(") { condition(i, leaf, depth + 1) } else { leaf(i, true) } } else { leaf(t, false) };
        if neg { v = !v; neg = false; }
        acc = Some(match acc { None => v, Some(x) => if or { x || v } else { x && v } });
    }
    acc.unwrap_or(true)
}
/// Ese valor de `break-before` o `break-after` pide hoja nueva.
fn leaf(v: &[u8]) -> bool { matches!(v, b"page" | b"always" | b"left" | b"right" | b"recto" | b"verso") }
/// `CSS.supports`: una condición entera o una sola propiedad con su valor.
pub fn supports(q: &[u8]) -> bool { let q = q.trim_ascii(); if q.starts_with(b"(") || istarts(q, b"not") || istarts(q, b"selector(") || istarts(q, b"font-") && !q.contains(&b':') { condition(q, &feature, 0) } else { supported(q) } }
/// Lo que se pregunta en un `@supports`, entre paréntesis o con `selector(…)` y compañía.
fn feature(t: &[u8], par: bool) -> bool {
    if istarts(t, b"selector(") { let a = fn_args(t).text().replace('&', ":scope"); let mut rs = Rules::default(); let mut p = SelParser { rs: &mut rs, s: a.as_bytes(), p: 0, bad: false, then: None, depth: 0 }; let l = p.list(false); return !p.bad && !l.is_empty() && rs.simples.iter().all(|s| s.k != K::Never); }
    if istarts(t, b"font-format(") { return t.ifind(b"woff", 0).is_some() || t.ifind(b"type", 0).is_some(); } par && supported(t)
}
pub fn media_matches(c: &Env, q: &[u8]) -> bool {
    let q = q.trim_ascii();
    q.is_empty() || split(q, b',').iter().any(|p| condition(p, &|t, paren| if paren { media_feature(c, t) } else { ieq(t, b"all") || ieq(t, if c.paper { b"print" } else { b"screen" }) }, 0))
}
fn supported(d: &[u8]) -> bool {
    const NO: [&[u8]; 9] = [b"-webkit-", b"-moz-", b"animation-timeline", b"animation-range", b"view-transition", b"anchor", b"scroll-timeline", b"line-clamp", b"writing-mode"];
    d.contains(&b':') && (d.ifind(b"backdrop-filter", 0).is_some() || !NO.iter().any(|n| d.ifind(n, 0).is_some()))
}

// ---------- estructuras de reglas ----------
#[derive(Clone, Copy, PartialEq)]
enum K { /** el dueño de la sombra, con lo que tiene que cumplir él (`op` 0) o alguien de los que lo rodean (1) */ Host, Scope, Has, Tag, Id, Class, Attr, Nth, NthLast, NthType, NthLastType, Not, Is, Root, Empty, Link, Checked, Disabled, Enabled, Never, /** campo vacío que enseña su texto de ayuda */ Blank, /** el ratón, la pulsación o el foco: `op` dice cuál */ Point, /** otro estado del elemento: `op` dice cuál */ State }
#[derive(Clone, Copy)]
struct Simple { k: K, op: u8, ci: bool, a: Atom, v: Span, na: i32, nb: i32 }
#[derive(Clone, Copy)]
struct Comp { o: u32, n: u32, /** relación con el compuesto de la izquierda */ comb: u8 }
#[derive(Clone, Copy, Default)]
struct Bloom([u64; 4]);
impl Bloom {
    fn add(&mut self, x: Atom) { self.0[(x >> 62) as usize] |= 1 << (x >> 32 & 63); self.0[(x >> 60 & 3) as usize] |= 1 << (x & 63); }
    fn has(&self, need: &Bloom) -> bool { (0..4).all(|i| need.0[i] & !self.0[i] == 0) }
}
/// `n` compuestos desde `c`, de izquierda a derecha.
#[derive(Clone, Copy)]
struct Sel { c: u32, n: u32, spec: u32, pseudo: u8, need: Bloom }
#[derive(Clone, Copy)]
struct Decl { prop: Atom, val: Span, imp: bool, custom: bool, has_var: bool }
struct Rule { sel: Sel, d: u32, n: u32, order: u32, origin: u8, /** de qué hoja es: 0, del navegador, y vale en todas partes; si no, su número, desde 1 */ doc: u16, /** capa (`@layer`), de menos a más; las reglas sin capa van por encima de todas */ layer: u16, /** solo vale si se cumple esta condición de su contenedor */ cond: u16 }
/// Un `:has(…)`: quién lo lleva, en qué acaba lo que busca, qué nombres salen, si depende de los vecinos y si mira hacia los lados.
struct Look { host: Comp, last: Comp, names: Vec<Atom>, loose: bool, side: bool }
/// Lo que hace que un cambio se note fuera de donde ocurre: alguien mira a lo que tiene delante, solo si es el último (de todos, o de los suyos), contando desde el final, si está vacío, o de una forma que no se sigue.
const AHEAD: u8 = 1; const LAST: u8 = 2; const LAST_T: u8 = 4; const BACK: u8 = 8; const EMPTY: u8 = 16; const ODD: u8 = 32;
#[derive(Default)]
struct Rules { /** qué hojas valen en la página, en el documento de cada marco y en cada sombra */ scopes: Map<Id, Vec<u64>>, /** reglas que desde una sombra cambian a su dueño (`:host`) o a lo que enseñan sus `<slot>`, y las que desde fuera cambian un `part` */ hosts: Vec<u32>, slotted: Vec<u32>, parts: Vec<u32>, ties: u8, looks: Vec<Look>, /** las capas en el orden en que aparecen, y en cuál se está leyendo */ layers: Vec<Vec<u8>>, layer: u16, /** condiciones de los `@container` (la de fuera, nombre y pregunta), y en cuál se está leyendo */ conts: Vec<(u16, Atom, Span)>, cond: u16, /** alguna medida depende del contenedor */ cq: bool, /** hay algún `revert`, `revert-layer` o `all`: lo del navegador se pone aparte, antes que lo de la web */ undo: bool, /** variables declaradas con `@property`: su valor inicial y si se heredan */ props: Map<Atom, (Option<Span>, bool)>, /** elemento al que se refiere `:scope` */ scope: Cell<Id>, /** elementos mirados por `:has()`: hay un tope */ seen: Cell<u32>, strs: Strs, simples: Vec<Simple>, comps: Vec<Comp>, subs: Vec<Sel>, decls: Vec<Decl>, rules: Vec<Rule>, id: Map<Atom, Vec<u32>>, cls: Map<Atom, Vec<u32>>, tag: Map<Atom, Vec<u32>>, any: Vec<u32>, order: u32, /** letras que traen las hojas */ faces: Vec<Face>, /** trozos de selector que dependen del ratón o del foco, hasta dónde llega su efecto (0 lo que cuelga de él, 1 sus hermanos, 2 todo) y de qué dependen */ hot: Map<u64, (Comp, u8, u8)>, /** los `@keyframes`: su texto y, si alguien los ha usado, ya leídos */ keys: RefCell<Map<Atom, (Span, Option<Rc<Frames>>)>> }

// ---------- selectores ----------
struct SelParser<'a, 'r> { rs: &'r mut Rules, s: &'a [u8], p: usize, bad: bool, /** `::slotted` y `::part` siguen en otro elemento: por dónde se llega a él y lo que ya se sabe que cumple */ then: Option<(u8, Vec<Simple>)>, depth: u32 }
fn unescape(v: &[u8], eat_ws: bool) -> Vec<u8> {
    let (mut o, mut i) = (vec![], 0);
    while i < v.len() {
        if v[i] != b'\\' { o.push(v[i]); i += 1; continue; }
        i += 1; if i >= v.len() { break; }
        if hexv(v[i]).is_none() { o.push(v[i]); i += 1; continue; }
        let (mut cp, mut k) = (0, 0); while k < 6 { let Some(d) = hexv(v.at(i)) else { break }; cp = cp * 16 + d; i += 1; k += 1; }
        if eat_ws && ws(v.at(i)) { i += 1; }
        put_utf8(&mut o, cp);
    }
    o
}
fn nth(t: &[u8]) -> Option<(i32, i32)> {
    let x: Vec<u8> = t.iter().filter(|&&c| !ws(c)).map(|c| c.to_ascii_lowercase()).collect();
    match &x[..] { b"odd" => return Some((2, 1)), b"even" => return Some((2, 0)), _ => if x.has(b"of") { return None; } }
    let Some(n) = x.findc(b'n', 0) else { return Some((0, num(&x)? as i32)) };
    Some((match &x[..n] { b"" | b"+" => 1, b"-" => -1, c => numd(c, 0.) as i32 }, numd(&x[n + 1..], 0.) as i32))
}
impl<'a> SelParser<'a, '_> {
    fn ident(&mut self) -> Cow<'a, [u8]> {
        let (s, b) = (self.s, self.p); let mut esc = false;
        while self.p < s.len() && (s[self.p].is_ascii_alphanumeric() || matches!(s[self.p], b'-' | b'_' | b'\\') || s[self.p] >= 0x80) { if s[self.p] == b'\\' { esc = true; self.p += 1; } self.p += 1; }
        self.p = self.p.min(s.len()); let v = &s[b..self.p]; if v.is_empty() { self.bad = true; }
        if esc { unescape(v, false).into() } else { v.into() }
    }
    fn compound(&mut self, spec: &mut u32, pseudo: &mut u8, comb: u8, mut v: Vec<Simple>) -> Comp {
        const CL: u32 = 1 << 10; let mut any = !v.is_empty(); let s = self.s;
        while self.p < s.len() && !self.bad {
            let c = s[self.p]; let mut x = Simple { k: K::Never, op: 0, ci: false, a: 0, v: Span::default(), na: 0, nb: 0 };
            match c {
                b'*' => { self.p += 1; any = true; if s.at(self.p) == b'|' { self.p += 1; } continue; }
                b'|' => { if any { self.bad = true; } self.p += 1; continue; }   // límite: `@namespace` no se lee, así que ningún prefijo vale
                b'#' => { self.p += 1; x.k = K::Id; x.a = exact(&self.ident()); *spec += 1 << 20; }
                b'.' => { self.p += 1; x.k = K::Class; x.a = exact(&self.ident()); *spec += CL; }
                b'[' => {
                    let e = scan_to(s, self.p + 1, b"]"); let t = s.cut(self.p + 1, e).trim_ascii(); if t.is_empty() { self.bad = true; break; } self.p = (e + 1).min(s.len()); x.k = K::Attr; *spec += CL;
                    if let Some(eq) = t.findc(b'=', 0) {
                        let mut ne = eq; x.op = b'='; if ne > 0 && b"~|^$*".contains(&t[ne - 1]) { ne -= 1; x.op = t[ne]; }
                        x.a = atom(t[..ne].trim_ascii()); let t = t[eq + 1..].trim_ascii();
                        let (val, rest) = if matches!(t.at(0), b'"' | b'\'') { let Some(q) = t.findc(t[0], 1) else { self.bad = true; break }; (&t[1..q], &t[q + 1..]) } else { t.split_at(t.findc(b' ', 0).unwrap_or(t.len())) };
                        x.v = self.rs.strs.put(val); x.ci = ieq(rest.trim_ascii(), b"i");
                    } else { x.a = atom(t); }
                }
                b':' => {
                    self.p += 1; let el = s.at(self.p) == b':'; if el { self.p += 1; }
                    let n = atom(&self.ident()); let mut args: &[u8] = &[];
                    if s.at(self.p) == b'(' { let e = scan_to(s, self.p + 1, b")"); args = s.cut(self.p + 1, e); self.p = (e + 1).min(s.len()); }
                    any = true;
                    if is!(n, "before" | "after" | "placeholder" | "-webkit-input-placeholder" | "-webkit-slider-runnable-track" | "-webkit-slider-thumb" | "backdrop") { *pseudo = sw!(n; "before" => 1, "after" => 2, "-webkit-slider-runnable-track" => 4, "-webkit-slider-thumb" => 5, "backdrop" => 6, _ => 3); *spec += 1; continue; }
                    if el && is!(n, "slotted" | "part") && self.depth <= 6 {
                        *spec += 1; let part = is!(n, "part"); let mut w = vec![]; if part { for t in args.split(|&c| ws(c)).filter(|t| !t.is_empty()) { w.push(Simple { k: K::Attr, op: b'~', a: a!("part"), v: self.rs.strs.put(t), ..x }); } } else {
                            let l = SelParser { rs: self.rs, s: args, p: 0, bad: false, then: None, depth: self.depth + 1 }.list(false); if !l.is_empty() { *spec += l.iter().map(|q| q.spec).max().unwrap_or(0); w.push(Simple { k: K::Is, v: Span { o: self.rs.subs.len() as u32, l: l.len() as u32 }, ..x }); self.rs.subs.extend(l); }
                        }
                        self.bad |= w.is_empty(); self.then = Some((if part { b'P' } else { b'S' }, w)); break;
                    }
                    if el { v.push(x); continue; }
                    *spec += CL; x.nb = 1;
                    sw!(n;
                        "first-child" => x.k = K::Nth, "last-child" => x.k = K::NthLast, "first-of-type" => x.k = K::NthType, "last-of-type" => x.k = K::NthLastType,
                        "only-child" => { v.push(Simple { k: K::Nth, ..x }); x.k = K::NthLast; }, "only-of-type" => { v.push(Simple { k: K::NthType, ..x }); x.k = K::NthLastType; },
                        "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                            x.k = sw!(n; "nth-child" => K::Nth, "nth-last-child" => K::NthLast, "nth-of-type" => K::NthType, _ => K::NthLastType);
                            match nth(args) { Some((na, nb)) => { x.na = na; x.nb = nb; } None => self.bad = true }
                        },
                        "not" | "is" | "where" | "matches" | "-webkit-any" | "-moz-any" => {
                            let not = is!(n, "not"); x.k = if not { K::Not } else { K::Is }; if self.depth > 6 { self.bad = true; break; }
                            let mut sub = SelParser { rs: self.rs, s: args, p: 0, bad: false, then: None, depth: self.depth + 1 }; let l = sub.list(!not); if sub.bad && not { self.bad = true; }
                            *spec -= CL; if !is!(n, "where") { *spec += l.iter().map(|q| q.spec).max().unwrap_or(0); }
                            x.v = Span { o: self.rs.subs.len() as u32, l: l.len() as u32 }; self.rs.subs.extend(l);
                        },
                        "root" => x.k = K::Root, "scope" => x.k = K::Scope, "empty" => x.k = K::Empty, "link" | "any-link" => x.k = K::Link, "checked" => x.k = K::Checked, "disabled" => x.k = K::Disabled, "enabled" => x.k = K::Enabled,
                        "has" => {
                            if self.depth > 2 { self.bad = true; break; } let (mut t, mut p) = (vec![], 0); while p < args.len() { let e = scan_to(args, p, b","); t.extend(b":scope "); t.extend(args[p..e].trim_ascii()); t.push(b','); p = e + 1; }   // cada selector parte del propio elemento
                            let l = SelParser { rs: self.rs, s: &t, p: 0, bad: false, then: None, depth: self.depth + 1 }.list(true); x.k = K::Has; *spec = *spec - CL + l.iter().map(|q| q.spec - CL).max().unwrap_or(0);
                            x.v = Span { o: self.rs.subs.len() as u32, l: l.len() as u32 }; self.rs.subs.extend(l);
                        },
                        "placeholder-shown" => x.k = K::Blank, "popover-open" => { x.k = K::State; x.op = b'P'; }, "hover" => { x.k = K::Point; x.op = b'h'; }, "active" => { x.k = K::Point; x.op = b'a'; }, "focus" => { x.k = K::Point; x.op = b'f'; }, "focus-within" => { x.k = K::Point; x.op = b'w'; }, "focus-visible" => { x.k = K::Point; x.op = b'v'; },
                        "target" | "fullscreen" | "-webkit-full-screen" | "indeterminate" | "invalid" | "user-invalid" | "valid" | "user-valid" | "in-range" | "out-of-range" | "required" | "optional" | "lang" | "dir" | "open" | "modal" | "defined" | "read-only" | "read-write" => { x.k = K::State; x.op = sw!(n; "target" => b't', "indeterminate" => b'n', "invalid" => b'i', "user-invalid" | "out-of-range" => b'I', "valid" => b'v', "user-valid" | "in-range" => b'V', "required" => b'q', "optional" => b'p', "lang" => b'l', "dir" => b'x', "open" => b'o', "modal" => b'm', "defined" => b'd', "read-only" => b'r', "read-write" => b'w', _ => b'u'); if !args.is_empty() { x.v = self.rs.strs.put(args); } },
                        "host" | "host-context" => { x.k = K::Host; x.op = is!(n, "host-context") as u8; if self.depth > 6 { self.bad = true; break; } if !args.trim_ascii().is_empty() {
                            let l = SelParser { rs: self.rs, s: args, p: 0, bad: false, then: None, depth: self.depth + 1 }.list(false); if l.is_empty() { self.bad = true; break; } *spec += l.iter().map(|q| q.spec).max().unwrap_or(0); x.v = Span { o: self.rs.subs.len() as u32, l: l.len() as u32 }; self.rs.subs.extend(l);
                        } },
                        "visited" | "autofill" | "-webkit-autofill" | "default" | "target-within" => {},
                        _ => self.bad = true);
                }
                _ if c.is_ascii_alphabetic() || c == b'_' || c == b'\\' || c >= 0x80 => { x.k = K::Tag; let t = self.ident(); x.a = atom(&t); let e = exact(&t) ^ crate::html::ODD; x.v = Span { o: (e >> 32) as u32, l: e as u32 }; *spec += 1; }
                _ => break,
            }
            v.push(x); any = true;
        }
        if !any { self.bad = true; }
        let o = self.rs.simples.len() as u32; let n = v.len() as u32; self.rs.simples.extend(v); Comp { o, n, comb }
    }
    fn one(&mut self) -> Sel {
        let mut sel = Sel { c: 0, n: 0, spec: 0, pseudo: 0, need: Bloom::default() }; let (mut cs, mut comb): (Vec<Comp>, u8) = (vec![], 0); let s = self.s; let sym = |c: u8| matches!(c, b'>' | b'+' | b'~');
        loop {
            while ws(s.at(self.p)) { self.p += 1; }
            if cs.is_empty() && sym(s.at(self.p)) { self.bad = true; return sel; }
            let mut c = self.compound(&mut sel.spec, &mut sel.pseudo, comb, vec![]); while let Some((k, v)) = self.then.take() { if self.bad { break; } cs.push(c); c = self.compound(&mut sel.spec, &mut sel.pseudo, k, v); } if self.bad { return sel; } cs.push(c);
            let b = self.p; while ws(s.at(self.p)) { self.p += 1; }
            let c = s.at(self.p); if self.p >= s.len() || c == b',' { break; }
            if sym(c) { comb = c; self.p += 1; } else if self.p > b { comb = b' '; } else { self.bad = true; return sel; }
        }
        for i in 1..cs.len() { if matches!(cs[i].comb, b' ' | b'>') { let l = cs[i - 1]; for x in &self.rs.simples[l.o as usize..(l.o + l.n) as usize] { if matches!(x.k, K::Tag | K::Id | K::Class) { sel.need.add(x.a); } } } }
        sel.c = self.rs.comps.len() as u32; sel.n = cs.len() as u32; self.rs.comps.extend(cs); sel
    }
    fn list(&mut self, forgiving: bool) -> Vec<Sel> {
        let mut r = vec![];
        while self.p < self.s.len() {
            let x = self.one();
            if self.bad { if !forgiving { return vec![]; } self.bad = false; self.p = scan_to(self.s, self.p, b","); } else { r.push(x); }
            if self.s.at(self.p) == b',' { self.p += 1; }
        }
        r
    }
}
fn nth_ok(s: &Simple, i: i32) -> bool { let d = i - s.nb; if s.na == 0 { d == 0 } else { d % s.na == 0 && d / s.na >= 0 } }
fn is_ctl(t: Atom) -> bool { is!(t, "input" | "button" | "select" | "textarea" | "option" | "fieldset") }

/// ¿Casa? `No`: quizá con otro hermano u otro antepasado. `NoSibling`: solo con otro antepasado. `Never`: con ninguno.
enum Fit { Yes, No, NoSibling, Never }
impl Rules {
    /// Las hojas que valen en ese árbol.
    fn on(&self, t: Id) -> &[u64] { self.scopes.get(&t).map_or(&[], |v| v) }
    /// Si dentro de `n`, o entre lo que le sigue, hay algo que case con `q` (que empieza por `:scope`).
    fn holds(&self, d: &Dom, q: &Sel, n: Id) -> bool {
        const MOST: u32 = 5_000_000; if q.n < 2 { return false; } let side = self.comps[q.c as usize + 1].comb; let hit = |c: Id| { self.seen.set(self.seen.get() + 1); d.n[c].tag != 0 && self.matches(d, q, c) }; let deep = |top: Id| d.all(top).take_while(|_| self.seen.get() < MOST).any(|c| c != top && hit(c));
        if side == b' ' || (side == b'>' && q.n > 2) { return deep(n); } if side == b'>' { return self.seen.get() < MOST && d.kids(n).any(hit); }
        let mut s = d.n[n].next; while s != NONE && self.seen.get() < MOST { if hit(s) || (q.n > 2 && deep(s)) { return true; } s = d.n[s].next; } false
    }
    fn matches(&self, d: &Dom, s: &Sel, n: Id) -> bool { matches!(self.from(d, s.c, s.n - 1, n), Fit::Yes) }
    /// Si no casa, dice qué queda por probar: sin eso, un selector con muchos espacios prueba todas las combinaciones de antepasados.
    fn from(&self, d: &Dom, base: u32, i: u32, n: Id) -> Fit {
        let c = &self.comps[(base + i) as usize];
        if !self.comp(d, c, n) { return Fit::No; } if i == 0 { return Fit::Yes; }
        match c.comb {
            b'>' => { let p = d.n[n].parent; if p == DOC || p == NONE { return Fit::Never; } match self.from(d, base, i - 1, p) { Fit::Yes => Fit::Yes, Fit::Never => Fit::Never, _ => Fit::NoSibling } }
            b' ' => { for p in d.up(n).skip(1).filter(|&p| p != DOC) { let r = self.from(d, base, i - 1, p); if matches!(r, Fit::Yes | Fit::Never) { return r; } } Fit::Never }
            b'S' => { let mut p = d.slot_of(n); while let Some(q) = p { if matches!(self.from(d, base, i - 1, q), Fit::Yes) { return Fit::Yes; } p = d.slot_of(q); } Fit::Never }
            b'P' => match d.owner(d.tree(n)) { Some(h) if matches!(self.from(d, base, i - 1, h), Fit::Yes) => Fit::Yes, _ => Fit::Never },   // límite: sin `exportparts`
            b'+' => { let mut p = d.n[n].prev; while p != NONE && d.n[p].tag == 0 { p = d.n[p].prev; } if p == NONE { Fit::NoSibling } else { self.from(d, base, i - 1, p) } }
            _ => { let mut p = d.n[n].prev; while p != NONE { if d.n[p].tag != 0 { let r = self.from(d, base, i - 1, p); if !matches!(r, Fit::No) { return r; } } p = d.n[p].prev; } Fit::NoSibling }
        }
    }
    fn comp(&self, d: &Dom, c: &Comp, n: Id) -> bool { let l = &self.simples[c.o as usize..(c.o + c.n) as usize]; if d.n[n].fl & FRAG != 0 && d.n[n].tag != 0 { return l.iter().any(|s| matches!(s.k, K::Host | K::Scope)) && l.iter().all(|s| self.veiled(d, s, n)); } l.iter().all(|s| self.simple(d, s, n)) }
    /// Desde dentro de una sombra, su dueño solo se ve como `:host`.
    fn veiled(&self, d: &Dom, s: &Simple, n: Id) -> bool {
        let one = |p: Id| self.subs[s.v.o as usize..(s.v.o + s.v.l) as usize].iter().any(|q| self.matches(d, q, p)); if s.k == K::Scope { return self.scope.get() == n; } let Some(h) = d.owner(n) else { return false };
        match s.k { K::Host if s.op == 1 => d.way(h).any(|p| p != DOC && one(p)), K::Host => s.v.l == 0 || one(h), K::Tag | K::Id | K::Class | K::Attr => false, _ => self.simple(d, s, h) }
    }
    fn simple(&self, d: &Dom, s: &Simple, n: Id) -> bool {
        let e = &d.n[n]; let root = |p: Id| p == DOC || (p != NONE && is!(d.n[p].tag, "#document"));
        match s.k {
            K::Tag => e.tag == s.a || (d.foreign(n) && e.tag == (s.v.o as u64) << 32 | s.v.l as u64), K::Id => e.id == s.a, K::Class => d.classes(n).contains(&s.a),
            K::Attr => d.attr_opt(n, s.a).is_some_and(|v| {
                let x = self.strs.get(s.v); let eq = |y: &[u8]| if s.ci { ieq(x, y) } else { x == y }; let fits = !x.is_empty() && v.len() >= x.len();
                match s.op {
                    0 => true, b'=' => eq(v), b'^' => fits && eq(&v[..x.len()]), b'$' => fits && eq(&v[v.len() - x.len()..]), b'*' => !x.is_empty() && if s.ci { v.ifind(x, 0) } else { v.find(x, 0) }.is_some(),
                    b'|' => eq(v) || (v.at(x.len()) == b'-' && eq(&v[..x.len()])), _ => v.split(|&c| ws(c)).any(|t| !t.is_empty() && eq(t)),
                }
            }),
            K::Nth => nth_ok(s, e.idx as i32), K::NthLast => e.parent != NONE && nth_ok(s, d.n[e.parent].nelem as i32 - e.idx as i32 + 1),
            K::NthType => { let (mut k, mut p) = (1, e.prev); while p != NONE { k += (d.n[p].tag == e.tag) as i32; p = d.n[p].prev; } nth_ok(s, k) }
            K::NthLastType => { let (mut k, mut p) = (1, e.next); while p != NONE { k += (d.n[p].tag == e.tag) as i32; p = d.n[p].next; } nth_ok(s, k) }
            K::Not => !self.subs[s.v.o as usize..(s.v.o + s.v.l) as usize].iter().any(|q| self.matches(d, q, n)),
            K::Is => self.subs[s.v.o as usize..(s.v.o + s.v.l) as usize].iter().any(|q| self.matches(d, q, n)),
            K::Has => { let was = self.scope.replace(n); let r = self.subs[s.v.o as usize..(s.v.o + s.v.l) as usize].iter().any(|q| self.holds(d, q, n)); self.scope.set(was); r }
            K::Root => root(e.parent), K::Scope => if self.scope.get() == DOC { root(e.parent) } else { n == self.scope.get() }, K::Empty => d.kids(n).all(|c| d.n[c].tag == 0 && (d.n[c].fl & crate::html::COMMENT != 0 || d.data(c).is_empty())), K::Link => is!(e.tag, "a") && d.has(n, a!("href")), K::Checked => if is!(e.tag, "option") { d.ticked(n) } else { e.fl & ON != 0 && !is!(e.tag, "select") },
            K::Disabled => is_ctl(e.tag) && d.has(n, a!("disabled")), K::Enabled => is_ctl(e.tag) && !d.has(n, a!("disabled")), K::Never | K::Host => false, K::Blank => e.fl & crate::html::FULL == 0 && d.has(n, a!("placeholder")) && d.attr(n, a!("value")).is_empty(), K::Point => d.pointed(n, s.op), K::State => self.state(d, s, n),
        }
    }
    /// El estado de un elemento que no depende del ratón ni del foco.
    fn state(&self, d: &Dom, s: &Simple, n: Id) -> bool {
        let t = d.n[n].tag; let ctl = is!(t, "input" | "select" | "textarea"); let edits = || (d.is_text(n) && !d.has(n, a!("readonly")) && !d.has(n, a!("disabled"))) || d.up(n).find_map(|p| d.attr_opt(p, a!("contenteditable"))).is_some_and(|v| !ieq(v, b"false"));
        match s.op {
            b'q' => ctl && d.has(n, a!("required")), b'p' => ctl && !d.has(n, a!("required")), b'w' => edits(), b'r' => !edits(), b't' => d.goal != 0 && d.n[n].id == d.goal, b'd' => !d.spell(t).contains('-') || d.known.contains_key(&t) || d.n[n].fl & SVG != 0,
            b'o' => is!(t, "details" | "dialog") && d.has(n, a!("open")), b'm' => d.tops.contains(&(n, 1)), b'P' => d.tops.contains(&(n, 2)), b'u' => d.full == n, b'n' => (is!(t, "progress") && !d.has(n, a!("value"))) || d.has(n, a!("nav-half")),
            b'i' | b'v' => (ctl || is!(t, "form" | "fieldset")) && d.bad.contains_key(&n) == (s.op == b'i'), b'I' | b'V' => ctl && d.used.contains_key(&n) && d.bad.contains_key(&n) == (s.op == b'I'),
            b'l' => { let v = d.up(n).find_map(|p| d.attr_opt(p, a!("lang"))).unwrap_or(b""); split(self.strs.get(s.v), b',').iter().any(|x| { let x = x.trim_ascii().unquote(); let x = x.strip_prefix(b"*-").unwrap_or(x); !x.is_empty() && istarts(v, x) && matches!(v.at(x.len()), 0 | b'-') }) }
            b'x' => { let v = d.up(n).find_map(|p| d.attr_opt(p, a!("dir"))).unwrap_or(b"ltr"); ieq(self.strs.get(s.v).trim_ascii(), if ieq(v, b"rtl") { b"rtl" } else { b"ltr" }) } _ => false,
        }
    }
    /// Lo mismo que `comp`, dando por bueno lo que depende del ratón o del foco.
    fn might(&self, d: &Dom, c: &Comp, n: Id) -> bool { let l = &self.simples[c.o as usize..(c.o + c.n) as usize]; if l.iter().any(|s| s.k == K::Host) { return d.shadow(n).is_some() || l.iter().any(|s| s.k == K::Host && s.op == 1); } l.iter().all(|s| s.k == K::Point || (matches!(s.k, K::Not | K::Is) && self.fickle(s)) || self.simple(d, s, n)) }
    fn fickle(&self, s: &Simple) -> bool { self.subs[s.v.o as usize..(s.v.o + s.v.l) as usize].iter().any(|q| self.comps[q.c as usize..(q.c + q.n) as usize].iter().any(|c| self.simples[c.o as usize..(c.o + c.n) as usize].iter().any(|x| x.k == K::Point || (matches!(x.k, K::Not | K::Is) && self.fickle(x))))) }
    /// Apunta qué hay que volver a mirar cuando cambia el documento. `arg`: el `:has()` que lo contiene.
    fn tie(&mut self, q: Sel, mut arg: Option<&mut Look>) {
        for i in q.c..q.c + q.n {
            let c = self.comps[i as usize]; let mut bits = if matches!(c.comb, b'+' | b'~') { AHEAD } else { 0 };
            for k in c.o..c.o + c.n {
                let x = self.simples[k as usize]; let one = (x.na, x.nb) == (0, 1); bits |= match x.k { K::Nth | K::NthType => AHEAD, K::NthLast if one => LAST, K::NthLastType if one => LAST_T, K::NthLast | K::NthLastType => BACK, K::Empty => EMPTY, _ => 0 };
                if let Some(l) = &mut arg { match x.k { K::Tag | K::Id | K::Class | K::Attr => l.names.push(x.a), K::Checked => l.names.extend([a!("checked"), a!("selected")]), K::Disabled | K::Enabled => l.names.push(a!("disabled")), K::State => l.names.extend([a!("required"), a!("readonly"), a!("disabled"), a!("open"), a!("lang"), a!("dir"), a!("nav-top")]), K::Link => l.names.push(a!("href")), K::Blank => l.names.extend([a!("placeholder"), a!("value")]), _ => {} } }
                for j in if x.k == K::Tag { 0..0 } else { x.v.o..x.v.o + x.v.l } { match x.k {
                    K::Not | K::Is | K::Host => { let s = self.subs[j as usize]; self.tie(s, arg.as_deref_mut()); }
                    K::Has if arg.is_some() => self.ties |= ODD,
                    K::Has => { let s = self.subs[j as usize]; let mut l = Look { host: c, last: self.comps[(s.c + s.n - 1) as usize], names: vec![], loose: false, side: s.n > 1 && matches!(self.comps[s.c as usize + 1].comb, b'+' | b'~') }; self.tie(s, Some(&mut l)); self.looks.push(l); }
                    _ => break,
                } }
            }
            match &mut arg { Some(l) => l.loose |= bits != 0, None => self.ties |= bits }
        }
    }
    /// ¿Podría casar? Da por bueno lo que depende de los vecinos o de lo de dentro.
    fn rough(&self, d: &Dom, c: &Comp, n: Id) -> bool {
        d.n[n].tag != 0 && self.simples[c.o as usize..(c.o + c.n) as usize].iter().all(|s| match s.k { K::Has | K::Host | K::Not | K::Nth | K::NthLast | K::NthType | K::NthLastType | K::Empty | K::Scope => true, K::Is => self.subs[s.v.o as usize..(s.v.o + s.v.l) as usize].iter().any(|q| self.rough(d, &self.comps[(q.c + q.n - 1) as usize], n)), _ => self.simple(d, s, n) })
    }
    /// Apunta lo afectado: el elemento y, si alguien mira hacia delante, los que le siguen.
    fn mark(&self, d: &Dom, n: Id, o: &mut Vec<Id>) { o.push(n); if self.ties & AHEAD != 0 { self.after(d, d.n[n].next, o); } }
    fn after(&self, d: &Dom, mut n: Id, o: &mut Vec<Id>) { while n != NONE { if d.n[n].tag != 0 { o.push(n); } n = d.n[n].next; } }
    /// Apunta los que llevan un `:has()` al que le puede importar que algo haya cambiado dentro de `par`: que haya entrado o salido `moved`, o que cambien esos nombres.
    fn seen_by(&self, d: &Dom, par: Id, moved: &[Id], names: &[Atom], o: &mut Vec<Id>) {
        const MOST: usize = 2000; for l in &self.looks {
            if !names.is_empty() && !l.names.iter().any(|a| names.contains(a)) { continue; } let mut hosts = vec![];
            for p in d.up(par).filter(|&p| p != DOC) { if !l.side { if self.rough(d, &l.host, p) { hosts.push(p); } } else { let mut s = d.n[p].prev; while s != NONE { if self.rough(d, &l.host, s) { hosts.push(s); } s = d.n[s].prev; } } }
            if l.side { hosts.extend(d.kids(par).filter(|&c| self.rough(d, &l.host, c))); } if hosts.is_empty() { continue; }
            let mut last = |e: Id| self.rough(d, &l.last, e); if !names.is_empty() || moved.iter().any(|&m| last(m) || d.every(m).any(&mut last)) || (l.loose && (last(par) || d.every(par).enumerate().any(|(i, e)| i > MOST || last(e)))) { for h in hosts { self.mark(d, h, o); } }
        }
    }
    /// Apunta lo que en un selector depende del ratón o del foco. `far`: hasta dónde llega lo que tenga a la derecha. Dice de qué depende su último trozo.
    fn watch(&mut self, q: &Sel, mut far: u8, inner: bool) -> u8 {
        let mut last = 0; for i in (0..q.n).rev() {
            let c = self.comps[(q.c + i) as usize]; let (mut on, mut h) = (0, 0u64); for k in c.o..c.o + c.n { let x = self.simples[k as usize]; for v in [x.k as u64, x.a, x.v.o as u64 | (x.v.l as u64) << 32, x.op as u64 | (x.na as u32 as u64) << 8, x.nb as u32 as u64] { h = (h ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23); }
                match x.k { K::Point => on |= match x.op { b'h' => 1, b'a' => 2, _ => 4 }, K::Not | K::Is | K::Host | K::Has => for j in x.v.o..x.v.o + x.v.l { let s = self.subs[j as usize]; let has = x.k == K::Has; let o = self.watch(&s, if has { 2 } else { far }, !has); if !has { on |= o; } }, _ => {} } }
            if i + 1 == q.n { last = on; } if on != 0 && !(inner && i + 1 == q.n) { let e = self.hot.entry(h).or_insert((c, far, on)); e.1 = e.1.max(far); } if matches!(c.comb, b'+' | b'~') { far = far.max(1); }
        } last
    }
}

// ---------- hojas de estilo ----------
/// Un selector suelto, para `querySelector` y compañía.
pub struct Query { rs: Rules, l: Vec<Sel> }
impl Query {
    pub fn new(s: &[u8]) -> Option<Query> { let mut rs = Rules::default(); let mut p = SelParser { rs: &mut rs, s, p: 0, bad: false, then: None, depth: 0 }; let l = p.list(false); if p.bad || l.is_empty() || s.trim_ascii().ends_with(b",") { return None; } Some(Query { rs, l }) }
    pub fn is(&self, d: &Dom, n: Id, scope: Id) -> bool { self.rs.scope.set(scope); self.rs.seen.set(0); self.l.iter().any(|q| q.pseudo == 0 && self.rs.matches(d, q, n)) }
}

struct SheetParser<'r> { rs: &'r mut Rules, c: &'r Env, /** clases, identificadores y etiquetas de la página, y los que han hecho descartar alguna regla */ names: &'r Map<Atom, ()>, lost: &'r mut Map<Atom, ()>, origin: u8, doc: u16, base: &'r str, depth: u32 }
impl SheetParser<'_> {
    fn value(&mut self, prop: Atom, v: &[u8]) -> Span {
        if let Some(mut u) = v.ifind(b"url(", 0) {   // las rutas son relativas a la hoja, no a la página
            let (mut o, mut p) = (vec![], 0);
            loop {
                let e = scan_to(v, u + 4, b")"); let r = v.cut(u + 4, e).trim_ascii().unquote();
                o.extend_from_slice(&v[p..u]); o.extend_from_slice(b"url(\""); if istarts(r, b"data:") { o.extend_from_slice(r); } else { o.extend_from_slice(net::resolve(self.base, r).as_bytes()); } o.extend_from_slice(b"\")");
                p = (e + 1).min(v.len()); match v.ifind(b"url(", p) { Some(x) => u = x, None => break }
            }
            o.extend_from_slice(&v[p..]); return self.rs.strs.put(&o);
        }
        if is!(prop, "content" | "font-family" | "font") || v.contains(&b'"') || v.has(b"var(") || !v.iter().any(|c| c.is_ascii_uppercase()) { return self.rs.strs.put(v); }
        let mut o = v.to_ascii_lowercase(); if v.ifind(b"path(", 0).is_some() { for (o, &c) in o.iter_mut().zip(v) { if matches!(c, b'M' | b'L' | b'H' | b'V' | b'C' | b'S' | b'Q' | b'T' | b'A') { *o = c; } } }   // en un trazado las mayúsculas dicen otra cosa
        self.rs.strs.put(&o)
    }
    fn decl(&mut self, t: &[u8], out: &mut Vec<Decl>) {
        let Some(c) = t.findc(b':', 0) else { return }; let far = apart(&t[c + 1..]); let (name, mut v) = (t[..c].trim_ascii(), far.trim_ascii());
        if name.is_empty() || name[0] == b'*' || name[0] == b'_' { return; }
        let mut imp = false; if let Some(b) = v.iter().rposition(|&x| x == b'!') { if ieq(v[b + 1..].trim_ascii(), b"important") { imp = true; v = v[..b].trim_ascii(); } }
        let custom = name.starts_with(b"--"); let prop = if custom { exact(name) } else { atom(name) }; if v.is_empty() && !custom { return; }
        self.rs.cq |= v.has(b"cqw") || v.has(b"cqi") || v.has(b"cqh") || v.has(b"cqm") || v.has(b"cqb"); let has_var = v.has(b"var("); let val = if custom && v.ifind(b"url(", 0).is_none() { self.rs.strs.put(v) } else { self.value(prop, v) };
        self.rs.undo |= is!(prop, "all") || v.len() < 13 && v.get(..6).is_some_and(|b| ieq(b, b"revert")); out.push(Decl { prop, val, imp, custom, has_var });
    }
    /// Los selectores que podrían coincidir con algo de la página. Suelen ser una de cada diez: el resto de reglas ni se analizan.
    fn selectors(&mut self, sel: &[u8]) -> Vec<Sel> {
        let len = |r: &Rules| (r.comps.len(), r.simples.len()); let at = len(self.rs); let mut sp = SelParser { rs: self.rs, s: sel, p: 0, bad: false, then: None, depth: 0 }; let mut l = sp.list(false); if sp.bad { l.clear(); }
        fn known(rs: &Rules, q: &Sel, names: &Map<Atom, ()>, lost: &mut Map<Atom, ()>) -> bool { rs.comps[q.c as usize..(q.c + q.n) as usize].iter().all(|c| rs.simples[c.o as usize..(c.o + c.n) as usize].iter().all(|x| { if x.k == K::Has { return rs.subs[x.v.o as usize..(x.v.o + x.v.l) as usize].iter().any(|q| known(rs, q, names, lost)); } let ok = !matches!(x.k, K::Tag | K::Id | K::Class) || names.contains_key(&x.a); if !ok { lost.insert(x.a, ()); } ok })) }
        let (rs, names, lost) = (&mut *self.rs, self.names, &mut *self.lost); l.retain(|q| known(rs, q, names, lost));
        if l.is_empty() { rs.comps.truncate(at.0); rs.simples.truncate(at.1); } l
    }
    fn add(&mut self, l: Vec<Sel>, ds: Vec<Decl>) {
        if ds.is_empty() || l.is_empty() { return; }
        let rs = &mut *self.rs; let (d, n) = (rs.decls.len() as u32, ds.len() as u32); rs.decls.extend(ds); rs.order += 1;
        for sel in l {
            let c = rs.comps[(sel.c + sel.n - 1) as usize]; let (mut id, mut cl, mut tg, mut never) = (0, 0, 0, false);
            for x in &rs.simples[c.o as usize..(c.o + c.n) as usize] { match x.k { K::Id => id = x.a, K::Class => cl = x.a, K::Tag => tg = x.a, K::Never => never = true, _ => {} } }
            if never { continue; }   // nunca puede coincidir (:hover...): ni se guarda
            rs.watch(&sel, 0, false); rs.tie(sel, None); let r = rs.rules.len() as u32; rs.rules.push(Rule { sel, d, n, order: rs.order, origin: self.origin, doc: self.doc, layer: if rs.layer == 0 { 1023 } else { rs.layer }, cond: rs.cond });
            if c.comb == b'S' { &mut rs.slotted } else if c.comb == b'P' { &mut rs.parts } else if rs.simples[c.o as usize..(c.o + c.n) as usize].iter().any(|x| x.k == K::Host) { &mut rs.hosts } else if id != 0 { rs.id.entry(id).or_default() } else if cl != 0 { rs.cls.entry(cl).or_default() } else if tg != 0 { rs.tag.entry(tg).or_default() } else { &mut rs.any }.push(r);
        }
    }
    /// Una letra que trae la web. Del archivo vale el primero que se sepa leer.
    fn face(&mut self, b: &[u8]) {
        let mut r = Face { fam: 0, url: String::new(), w: (400, 400), it: false, hide: false, range: vec![] }; let mut p = 0; while p < b.len() {
            let e = scan_to(b, p, b";"); let t = b.cut(p, e); p = e + 1; let Some(c) = t.findc(b':', 0) else { continue }; let v = t[c + 1..].trim_ascii();
            sw!(atom(t[..c].trim_ascii());
                "font-family" => r.fam = atom(v.unquote()), "font-style" => r.it = istarts(v, b"italic") || istarts(v, b"oblique"),
                "font-weight" => { let w: Vec<u16> = split(v, b' ').iter().map(|x| sw!(atom(x); "normal" => 400, "bold" => 700, _ => numd(x, 400.).clamp(1., 1000.) as u16)).collect(); if let (Some(&a), Some(&z)) = (w.first(), w.last()) { r.w = (a.min(z), a.max(z)); } },
                "font-display" => r.hide = ieq(v, b"block"), "unicode-range" => r.range = split(v, b',').iter().filter_map(|x| { let x = x.strip_prefix(b"U+").or(x.strip_prefix(b"u+"))?.text(); let (a, z) = x.split_once('-').unwrap_or((&x, &x)); let n = |s: &str, k: &str| u32::from_str_radix(&s.replace('?', k), 16).ok(); Some((n(a, "0")?, n(z, "F")?)) }).collect(),
                "src" => if r.url.is_empty() { r.url = split(v, b',').iter().find_map(|x| { let i = x.ifind(b"url(", 0)? + 4; let e = scan_to(x, i, b")"); let u = x.cut(i, e).trim_ascii().unquote(); let rest = &x[e.min(x.len())..]; let ok = match rest.ifind(b"format(", 0) { Some(k) => { let f = rest.cut(k + 7, scan_to(rest, k + 7, b")")).trim_ascii().unquote(); [&b"woff"[..], b"truetype", b"opentype"].iter().any(|k| istarts(f, k)) } None => { let u = &u[..u.iter().position(|c| b"?#".contains(c)).unwrap_or(u.len())]; istarts(u, b"data:") || ![&b".eot"[..], b".svg"].iter().any(|k| u.ends_with(k)) } }; (ok && !u.is_empty()).then(|| if istarts(u, b"data:") { u.text() } else { net::resolve(self.base, u) }) }).unwrap_or_default(); }, _ => {});
        }
        if r.fam != 0 && !r.url.is_empty() { self.rs.faces.push(r); }
    }
    /// Una variable con nombre y apellidos. Su tipo no se mira: solo lo que vale de entrada y si se hereda.
    fn property(&mut self, name: &[u8], b: &[u8]) {
        let (mut init, mut inh, mut p) = (None, true, 0); while p < b.len() { let e = scan_to(b, p, b";"); let t = b.cut(p, e); p = e + 1; let Some(c) = t.findc(b':', 0) else { continue }; let v = t[c + 1..].trim_ascii(); sw!(atom(t[..c].trim_ascii()); "inherits" => inh = !ieq(v, b"false"), "initial-value" => init = Some(self.rs.strs.put(v)), _ => {}); }
        if name.starts_with(b"--") { self.rs.props.insert(exact(name), (init, inh)); }
    }
    /// Declaraciones, con reglas anidadas.
    fn block(&mut self, sel: &[u8], b: &[u8]) {
        if self.depth >= 10 { return; } self.depth += 1;
        let (mut ds, mut nested, mut p) = (vec![], vec![], 0); let l = self.selectors(sel); if l.is_empty() && !b.contains(&b'{') { self.depth -= 1; return; }
        while p < b.len() {
            while p < b.len() && (ws(b[p]) || b[p] == b';') { p += 1; } if p >= b.len() { break; }
            let e = scan_to(b, p, b";{");
            if b.at(e) == b'{' { let f = match_brace(b, e); nested.push((b.cut(p, e).trim_ascii(), b.cut(e + 1, f))); p = f + 1; continue; }
            if !l.is_empty() { self.decl(b.cut(p, e), &mut ds); } p = e + 1;
        }
        self.add(l, ds);
        for (h, body) in nested {
            if h.at(0) == b'@' { if self.at_ok(h) { let was = (self.rs.layer, self.rs.cond); self.enter(h, true); self.block(sel, body); (self.rs.layer, self.rs.cond) = was; } continue; }
            let par = [b":is(", sel, b")"].concat(); let mut out = vec![];
            for (i, q) in split(h, b',').iter().enumerate() { if i > 0 { out.push(b','); } if q.contains(&b'&') { for &c in *q { if c == b'&' { out.extend_from_slice(&par); } else { out.push(c); } } } else { out.extend_from_slice(&par); out.push(b' '); out.extend_from_slice(q); } if out.len() > 1 << 16 { break; } }
            if out.len() <= 1 << 16 { self.block(&out, body); }
        }
        self.depth -= 1;
    }
    fn at_ok(&self, h: &[u8]) -> bool {
        let q = h.iter().position(|c| b" (\t\n".contains(c)).unwrap_or(h.len()); let (at, pre) = h.split_at(q);
        sw!(atom(at); "@media" => media_matches(self.c, pre), "@supports" => condition(pre, &feature, 0), "@layer" | "@document" | "@container" => true, _ => false)
    }
    /// Apunta las capas que nombra un `@layer` y, si es para leerla, entra en ella.
    // límite: las de dentro de otra van por orden de aparición, no por debajo de lo suelto de su madre
    fn enter(&mut self, h: &[u8], go: bool) {
        let rs = &mut *self.rs; if go && istarts(h, b"@container") {
            let h = h[10..].trim_ascii(); let e = h.iter().position(|&c| ws(c) || c == b'(').unwrap_or(h.len()); let w = &h[..e]; let named = e > 0 && !is!(atom(w), "not" | "style") && h.at(e) != b'('; let q = if named { h[e..].trim_ascii() } else { h };
            if rs.conts.len() < 60000 { let q = rs.strs.put(q); rs.conts.push((rs.cond, if named { atom(w) } else { 0 }, q)); } rs.cond = rs.conts.len() as u16;
        }
        if !istarts(h, b"@layer") { return; } let up = if rs.layer == 0 { vec![] } else { [&rs.layers[rs.layer as usize - 1][..], b"."].concat() }; let anon = format!("#{}", rs.layers.len()).into_bytes(); let mut l: Vec<&[u8]> = split(&h[6..], b',').iter().copied().collect(); if l.is_empty() { l.push(b""); }
        for n in l { let n = n.trim_ascii(); let n = [&up[..], if n.is_empty() { &anon } else { n }].concat(); let i = rs.layers.iter().position(|x| *x == n).unwrap_or_else(|| { if rs.layers.len() < 1022 { rs.layers.push(n); } rs.layers.len() - 1 }); if go { rs.layer = i as u16 + 1; } }
    }
    fn rules(&mut self, s: &[u8]) {
        if self.depth >= 10 { return; } self.depth += 1; let mut p = 0;
        while p < s.len() {
            while p < s.len() && (ws(s[p]) || s[p] == b';' || s[p] == b'}') { p += 1; } if p >= s.len() { break; }
            if s[p..].starts_with(b"<!--") { p += 4; continue; } if s[p..].starts_with(b"-->") { p += 3; continue; }
            let e = scan_to(s, p, if s[p] == b'@' { b";{" } else { b"{" }); if e >= s.len() { break; }
            let head = s.cut(p, e).trim_ascii(); if s[e] == b';' { self.enter(head, false); p = e + 1; continue; }
            let f = match_brace(s, e); let body = s.cut(e + 1, f); p = f + 1;
            if ieq(head, b"@font-face") { self.face(body); } else if istarts(head, b"@property ") { self.property(head[10..].trim_ascii(), body); } else if let Some(k) = head.ifind(b"keyframes", 0).filter(|&k| head[0] == b'@' && k < 10) { let t = self.rs.strs.put(body); self.rs.keys.get_mut().insert(atom(head[k + 9..].trim_ascii().unquote()), (t, None)); } else if head.at(0) == b'@' { if self.at_ok(head) { let was = (self.rs.layer, self.rs.cond); self.enter(head, true); self.rules(body); (self.rs.layer, self.rs.cond) = was; } } else { self.block(head, body); }
        }
        self.depth -= 1;
    }
    fn sheet(&mut self, t: &[u8]) { self.rules(&bare(t)); }
}
/// Sin comentarios.
fn bare(t: &[u8]) -> Vec<u8> { let t = t.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(t); let (mut o, mut p) = (Vec::with_capacity(t.len()), 0); while p < t.len() { let c = t.find(b"/*", p).unwrap_or(t.len()); o.extend_from_slice(&t[p..c]); p = t.find(b"*/", c + 2).map_or(t.len(), |e| e + 2); } o }

// ---------- lo que ven los scripts ----------
/// Las reglas de una hoja, sin entrar en ellas: cabecera y cuerpo (sin él, las que acaban en punto y coma). Con `nested`, las que hay dentro de otra, saltando sus declaraciones.
pub fn split_rules(t: &[u8], nested: bool) -> Vec<(String, Option<String>)> {
    let s = &bare(t)[..]; let (mut l, mut p) = (vec![], 0);
    while p < s.len() {
        while p < s.len() && (ws(s[p]) || s[p] == b';' || s[p] == b'}') { p += 1; } if p >= s.len() { break; } if s[p..].starts_with(b"<!--") { p += 4; continue; } if s[p..].starts_with(b"-->") { p += 3; continue; }
        let at = s[p] == b'@'; let e = scan_to(s, p, if at || nested { b";{" } else { b"{" }); if e >= s.len() && !at { break; } let head = s.cut(p, e).trim_ascii();
        if s.at(e) != b'{' { if at { l.push((head.text(), None)); } p = e + 1; continue; } let f = match_brace(s, e); if !(nested && head.starts_with(b"--")) { l.push((head.text(), Some(s.cut(e + 1, f).trim_ascii().text()))); } p = f + 1;
    } l
}
/// Las propiedades sueltas que hay en una abreviada, con su valor (vacío si depende de una variable). Nada si `k` no es de las que se separan.
// límite: `font`, `flex`, `grid`, `transition`, `animation` y compañía se dejan enteras; separarlas aquí cuando algún script las busque sueltas.
pub fn expand(k: &str, v: &str) -> Vec<(String, String)> {
    const SIDES: [&str; 4] = ["top", "right", "bottom", "left"]; const TRIO: [&str; 3] = ["width", "style", "color"]; const BG: [&str; 8] = ["image", "position", "size", "repeat", "attachment", "origin", "clip", "color"];
    let four = |a: &str, b: &str| -> Vec<String> { SIDES.iter().map(|s| format!("{a}{s}{b}")).collect() }; let three = |a: &str| -> Vec<String> { TRIO.iter().map(|s| format!("{a}-{s}")).collect() }; let own = |l: &[&str]| -> Vec<String> { l.iter().map(|s| format!("{k}-{s}")).collect() };
    let names = match k { "background" => own(&BG), "border" => SIDES.iter().flat_map(|s| three(&format!("border-{s}"))).collect(), "border-top" | "border-right" | "border-bottom" | "border-left" | "outline" | "column-rule" => three(k), "border-color" => four("border-", "-color"), "border-style" => four("border-", "-style"), "border-width" => four("border-", "-width"), "margin" | "padding" => four(&format!("{k}-"), ""), "inset" => four("", ""), "list-style" => own(&["position", "image", "type"]), "text-decoration" => own(&["line", "style", "color", "thickness"]), _ => return vec![] };
    let b = v.as_bytes(); let all = |v: &str| names.iter().map(|n| (n.clone(), v.to_string())).collect(); if b.has(b"var(") || b.has(b"env(") { return all(""); } if is!(atom(b), "inherit" | "initial" | "unset" | "revert" | "revert-layer") { return all(v); }
    let is_color = |t: &[u8]| color(t).is_some() || ieq(t, b"currentcolor") || t.find(b"(", 0).is_some_and(|p| is!(atom(&t[..p]), "color" | "color-mix" | "light-dark" | "oklch" | "oklab" | "lab" | "lch" | "hwb" | "rgb" | "rgba" | "hsl" | "hsla")); let is_line = |t: &[u8]| is!(atom(t), "none" | "hidden" | "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset" | "auto" | "wavy");
    let is_image = |t: &[u8]| istarts(t, b"url(") || t.ifind(b"gradient(", 0).is_some() || istarts(t, b"image-set(") || istarts(t, b"-webkit-image-set("); let put = |l: Vec<String>| -> Vec<(String, String)> { names.iter().cloned().zip(l.into_iter().map(|v| if v.is_empty() { "initial".into() } else { v })).collect() }; let add = |s: &mut String, t: &[u8]| { if !s.is_empty() { s.push(' '); } *s += &t.text(); };
    match k {
        "background" => {
            let mut o = vec![String::new(); 8]; let l = split(b, b','); for (i, y) in l.iter().enumerate() {
                let mut r = vec![String::new(); 8]; let mut size = false;
                for mut t in split(y, b' ').iter().copied() { if t.findc(b'(', 0).is_none() { if let Some(q) = t.findc(b'/', 0) { if q > 0 { add(&mut r[1], &t[..q]); } size = true; t = &t[q + 1..]; if t.is_empty() { continue; } } } let j = if is_image(t) || ieq(t, b"none") { 0 } else if is_color(t) { 7 } else { sw!(atom(t); "repeat" | "no-repeat" | "repeat-x" | "repeat-y" | "round" | "space" => 3, "scroll" | "fixed" | "local" => 4, "border-box" | "padding-box" | "content-box" | "text" => if r[5].is_empty() { 5 } else { 6 }, _ => if size { 2 } else { 1 }) }; add(&mut r[j], t); }
                if r[6].is_empty() { r[6] = r[5].clone(); } for j in 0..7 { if i > 0 { o[j] += ", "; } o[j] += if r[j].is_empty() { "initial" } else { &r[j] }; } o[7] = r[7].clone();
            } for x in &mut o[..7] { if x.split(", ").all(|p| p == "initial") { x.clear(); } } put(o)
        }
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" | "outline" | "column-rule" => { let mut r = vec![String::new(); 3]; for t in split(b, b' ').iter().copied() { let j = if is_line(t) { 1 } else if is_color(t) { 2 } else { 0 }; add(&mut r[j], if t == b"0" { b"0px" } else { t }); } let n = names.len() / 3; put(std::iter::repeat_n(r, n).flatten().collect()) }
        "list-style" | "text-decoration" => { let mut r = vec![String::new(); names.len()]; for t in split(b, b' ').iter().copied() { let j = if k == "list-style" { if is_image(t) { 1 } else if is!(atom(t), "inside" | "outside") { 0 } else { 2 } } else if is_color(t) { 2 } else if is!(atom(t), "none" | "underline" | "overline" | "line-through" | "blink") { 0 } else if is_line(t) { 1 } else { 3 }; add(&mut r[j], t); } put(r) }
        _ => { let l = split(b, b' '); let n = l.len(); if n == 0 || n > 4 { return all(""); } put([0, 1, 2, 3].iter().map(|&i| l[if i < n { i } else if i == 3 && n > 1 { 1 } else { 0 }].text()).collect()) }
    }
}

/// Los fotogramas de un `@keyframes`, o los que escribe un script.
pub fn frames(t: &[u8]) -> Frames {
    let (mut o, mut p) = (vec![], 0); while o.len() < 400 {
        let b = scan_to(t, p, b"{"); if b >= t.len() { break; } let e = match_brace(t, b); let (sel, body) = (t.cut(p, b), t.cut(b + 1, e)); p = e + 1;
        for at in split(sel, b',').iter().filter_map(|s| if ieq(s, b"from") { Some(0.) } else if ieq(s, b"to") { Some(1.) } else { num(s.strip_suffix(b"%")?).map(|v| v / 100.) }) {
            let mut f = Frame { at, ds: vec![], ease: None }; let mut q = 0; while q < body.len() {
                let e = scan_to(body, q, b";"); let d = body.cut(q, e); q = e + 1; let Some(c) = d.findc(b':', 0) else { continue }; let (p, v) = (atom(d[..c].trim_ascii()), d[c + 1..].trim_ascii()); if is!(p, "animation-timing-function") { f.ease = Ease::new(v); continue; }
                let (e, var) = (moves::bits(p), v.has(b"var(")); if e != 0 && !v.is_empty() { f.ds.push(D { p, v: if var { v.into() } else { v.to_ascii_lowercase().into() }, e, var }); }
            } o.push(f);
        }
    } Frames::new(o)
}

// ---------- variables ----------
#[derive(Default)]
struct Vars { sets: Vec<(u32, Span)>, names: Vec<Atom>, vals: Vec<Span> }
impl Vars {
    /// Lo que vale una variable para quien tiene ese grupo, que es suyo o heredado.
    fn find(&self, rs: &Rules, (mut set, own): (u32, bool), n: Atom) -> Option<Span> {
        let p = if rs.props.is_empty() { None } else { rs.props.get(&n) }; let still = p.is_some_and(|p| !p.1); if still && !own { set = NONE; }
        while set != NONE { let (up, r) = self.sets[set as usize]; let (a, b) = (r.o as usize, (r.o + r.l) as usize); if let Ok(i) = self.names[a..b].binary_search(&n) { let v = self.vals[a + i]; if rs.strs.get(v) == b"initial" { break; } return Some(v); } if still { break; } set = up; }
        p.and_then(|p| p.0)
    }
    fn subst(&self, rs: &Rules, set: (u32, bool), v: &[u8], out: &mut Vec<u8>, depth: u32) -> bool {
        // También hay tope de vueltas: variables vacías que se llaman unas a otras no crecen, pero no acaban nunca.
        thread_local! { static LEFT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; } if depth == 0 { LEFT.set(20_000); } let left = LEFT.get(); if depth > 12 || left == 0 { return false; } LEFT.set(left - 1); let mut p = 0;
        loop {
            if out.len() > 65536 { return false; }
            let Some(b) = v.find(b"var(", p) else { out.extend_from_slice(v.from(p)); return true };
            out.extend_from_slice(&v[p..b]); let (e, c) = (scan_to(v, b + 4, b")"), scan_to(v, b + 4, b",)")); let (name, mark) = (v.cut(b + 4, c.min(e)).trim_ascii(), out.len());
            let ok = self.find(rs, set, exact(name)).map(|x| rs.strs.get(x)).is_some_and(|x| self.subst(rs, set, x, out, depth + 1));
            if !ok { out.truncate(mark); if c >= e || !self.subst(rs, set, v.cut(c + 1, e).trim_ascii(), out, depth + 1) { return false; } }
            p = (e + 1).min(v.len());
        }
    }
}

/// Las hojas comprimidas pegan lo que va detrás de un paréntesis («url(a)no-repeat», «var(--a)minmax(0,1fr)»): se separa.
pub(crate) fn apart(v: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let glued = |i: usize| v[i] == b')' && matches!(v.at(i + 1), b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'#' | b'_'); if !(0..v.len()).any(glued) { return v.into(); }
    let (mut o, mut i, mut q) = (Vec::with_capacity(v.len() + 8), 0, 0u8);
    while i < v.len() { let c = v[i]; o.push(c); if c == b'\\' && i + 1 < v.len() { i += 1; o.push(v[i]); } else if q != 0 { if c == q { q = 0; } } else if c == b'"' || c == b'\'' { q = c; } else if c == b'(' && v[..i].ends_with(b"url") && !matches!(v.at(i + 1), b'"' | b'\'') { let e = v.findc(b')', i).unwrap_or(v.len() - 1); o.extend_from_slice(&v[i + 1..e]); i = e.max(i + 1); continue; } else if glued(i) { o.push(b' '); } i += 1; } o.into()
}
// ---------- aplicación de propiedades ----------
fn conts(v: &[u8]) -> u8 { if v.ifind(b"inline-size", 0).is_some() { 1 } else { 2 * v.ifind(b"size", 0).is_some() as u8 } }
fn align_of(v: &[u8]) -> Al {
    let p = split(v, b' '); let v = p.last().copied().unwrap_or(v);
    sw!(atom(v); "start" | "flex-start" | "left" | "self-start" => Al::Start, "end" | "flex-end" | "right" | "self-end" => Al::End, "center" => Al::Center, "stretch" => Al::Stretch, "baseline" => Al::Baseline, "space-between" => Al::Between, "space-around" => Al::Around, "space-evenly" => Al::Evenly, _ => Al::Auto)
}
fn border_style(v: &[u8]) -> Option<u8> { sw!(atom(v); "none" | "hidden" => Some(0), "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => Some(1), "dashed" => Some(2), "dotted" => Some(3), _ => None) }
fn ring_style(v: &[u8]) -> Option<u8> { if ieq(v, b"auto") { Some(1) } else { border_style(v) } }
fn border_width(c: &Env, v: &[u8], em: f32) -> Option<f32> {
    match v { b"thin" => Some(c.s), b"medium" => Some(3. * c.s), b"thick" => Some(5. * c.s), _ => { let l = parse_len(c, v, em).filter(|l| l.set())?; Some(if l.px > 0. && l.px < 1. { 1. } else { l.px.max(0.).floor() }) } }
}
fn font_size(c: &Env, s: &mut Style, par: &Style, v: &[u8]) {
    let k = c.s; let p = par.i.font_px;
    s.i.font_px = sw!(atom(v); "xx-small" => 9. * k, "x-small" => 10. * k, "small" => 13. * k, "medium" => 16. * k, "large" => 18. * k, "x-large" => 24. * k, "xx-large" => 32. * k, "smaller" => p * 0.83, "larger" => p * 1.2,
        _ => match parse_len(c, v, p) { Some(l) if l.set() => l.at(p).clamp(0., 2000.), _ => return });
}
fn line_height(c: &Env, s: &mut Style, v: &[u8]) {
    if v == b"normal" { s.i.lh_kind = 0; return; } let Some(x) = Calc::new(c, v, s.i.font_px).expr() else { return };
    if x.num { s.i.lh_kind = 1; s.i.line_h = x.px as f32; } else { s.i.lh_kind = 2; s.i.line_h = (x.px + x.pct * s.i.font_px as f64) as f32; }
}
fn background(c: &Env, strs: &mut Strs, s: &mut Style, v: &[u8], shorthand: bool) {
    if shorthand { s.bg = 0; s.back = [BARE; LAYERS]; s.btext = false; } else { for b in &mut s.back { b.url = NIL; } }
    const MID: Len = Len::pct(0.5);
    for (i, layer) in split(v, b',').iter().enumerate() {
        let mut deep = 0; let apart: Vec<u8> = layer.iter().flat_map(|&c| { deep += (c == b'(') as i32 - (c == b')') as i32; let own = c == b'/' && deep == 0; [own.then_some(b' '), Some(c), own.then_some(b' ')] }).flatten().collect();   // `0/20px`: la posición y el tamaño pueden ir pegados
        let t = split(&apart, b' '); let (mut npos, mut size) = (0, false); let mut b = *s.back.get(i).unwrap_or(&BARE);
        for &x in t.iter() {
            if x.ifind(b"gradient(", 0).is_some_and(|p| p < 24) { (b.url, b.grad) = (strs.put(x), true); continue; }
            if let Some(p) = x.ifind(b"url(", 0) { (b.url, b.grad) = (strs.put(x.cut(p + 4, scan_to(x, p + 4, b")")).trim_ascii().unquote()), false); continue; }   // de un `image-set`, la primera
            if !shorthand { continue; }
            if let Some(k) = parse_color(c, x, 0) { s.bg = k; continue; }
            match x { b"no-repeat" => b.repeat = 0, b"repeat-x" => b.repeat = 1, b"repeat-y" => b.repeat = 2, b"text" => s.btext = true, _ => {} }
            if x == b"/" { size = true; continue; }
            if x == b"cover" { b.fit = 1; continue; } if x == b"contain" { b.fit = 2; continue; }
            let l = match x { b"center" => MID, b"right" => { npos = 0; Len::pct(1.) } b"left" => { npos = 0; ZERO } b"bottom" => { npos = 1; Len::pct(1.) } b"top" => { npos = 1; ZERO } _ => match parse_len(c, x, s.i.font_px) { Some(l) if l.set() => l, _ => continue } };
            if size { if b.w.k != 0 { b.h = l; } else { b.w = l; } continue; }
            if npos == 0 { b.x = l; if t.len() == 1 || x == b"center" { b.y = MID; } } else if npos == 1 { b.y = l; } npos += 1;
        }
        if let Some(k) = s.back.get_mut(i) { *k = b; }
    }
}
/// inherit / initial / unset: copia el campo del padre o del valor inicial.
/// `revert-layer` deja lo que hubiera sin su capa (que empieza en `at`) y `revert`, sin nada de lo que dice la web. Se miran las declaraciones desde `j`; devuelve dónde queda la capa.
/// límite: solo quita la misma propiedad; un `margin-left:revert-layer` no deshace el `margin` de su capa.
fn undo(rs: &Rules, ds: &mut Vec<Decl>, mut j: usize, mut at: usize) -> usize {
    while let Some(d) = ds.get(j) {
        let v = rs.strs.get(d.val); let from = if ieq(v, b"revert-layer") { at } else if ieq(v, b"revert") { 0 } else { j += 1; continue }; let (p, all, mut i, mut low, len) = (d.prop, is!(d.prop, "all"), 0, 0, ds.len());
        let kept = !all && !d.custom && ds[from..j].iter().any(|d| is!(d.prop, "all")); if kept { j += 1; }   // tras un `all:unset` no basta con quitar: hay que volver a poner lo del navegador
        let end = if kept { j - 1 } else { j + 1 }; ds.retain(|d| { let gone = i >= from && i < end && (d.prop == p || all && !d.custom); low += (gone && i < at) as usize; i += 1; !gone }); j = j + !kept as usize - (len - ds.len()); at -= low;
    } at
}
fn apply_wide(c: &Env, s: &mut Style, par: &Style, prop: Atom, v: &[u8]) {
    if v[0] == b'r' && moves::slot_of(prop).is_none() { return; }
    let inh = is!(prop, "color" | "font" | "font-size" | "font-weight" | "font-family" | "font-style" | "line-height" | "letter-spacing" | "text-align" | "white-space" | "list-style-type" | "list-style" | "text-transform" | "visibility" | "text-decoration" | "text-decoration-line" | "cursor" | "pointer-events" | "text-indent" | "fill" | "stroke" | "stroke-width" | "accent-color" | "text-shadow" | "caption-side" | "print-color-adjust" | "-webkit-print-color-adjust" | "color-adjust");
    let mut init = Style::INITIAL; init.i.font_px = 16. * c.s; let f = if v == b"inherit" || (v == b"unset" && inh) || ieq(v, b"currentcolor") { par } else { &init };
    sw!(prop;
        "color" => s.i.color = f.i.color, "accent-color" => s.i.accent = f.i.accent, "font-size" => s.i.font_px = f.i.font_px, "font-weight" => s.i.weight = f.i.weight, "font-family" => s.i.family = f.i.family, "font-style" => s.i.italic = f.i.italic, "letter-spacing" => s.i.letter = f.i.letter, "fill" => s.i.fill = f.i.fill, "stroke" => s.i.stroke = f.i.stroke, "stroke-width" => s.i.stroke_w = f.i.stroke_w, "text-align" => s.i.align = f.i.align, "white-space" => s.i.wsp = f.i.wsp, "list-style-type" | "list-style" => s.i.list = f.i.list, "text-transform" => s.i.transform = f.i.transform,
        "touch-action" | "-ms-touch-action" => s.palm = f.palm, "break-before" | "page-break-before" | "break-after" | "page-break-after" | "break-inside" | "page-break-inside" => s.cut = f.cut, "print-color-adjust" | "-webkit-print-color-adjust" | "color-adjust" => s.i.exact = f.i.exact, "caption-side" => s.i.below = f.i.below, "visibility" => s.i.visible = f.i.visible, "text-decoration" | "text-decoration-line" => s.i.deco = f.i.deco, "cursor" => s.i.cursor = f.i.cursor, "pointer-events" => s.i.ghost = f.i.ghost, "user-select" | "-webkit-user-select" => s.i.nosel = f.i.nosel, "text-indent" => s.i.indent = f.i.indent, "line-height" => { s.i.lh_kind = f.i.lh_kind; s.i.line_h = f.i.line_h; },
        "font" => { let i = &f.i; s.i.font_px = i.font_px; s.i.family = i.family; s.i.weight = i.weight; s.i.italic = i.italic; s.i.lh_kind = i.lh_kind; s.i.line_h = i.line_h; },
        "display" => s.display = f.display, "position" => s.pos = f.pos, "float" => s.flt = f.flt, "clear" => s.clear = f.clear, "width" => s.w = f.w, "height" => s.h = f.h, "min-width" => s.min_w = f.min_w, "max-width" => s.max_w = f.max_w, "min-height" => s.min_h = f.min_h, "max-height" => s.max_h = f.max_h,
        "margin" => s.m = f.m, "margin-top" => s.m[0] = f.m[0], "margin-right" => s.m[1] = f.m[1], "margin-bottom" => s.m[2] = f.m[2], "margin-left" => s.m[3] = f.m[3], "padding" => s.p = f.p, "padding-top" => s.p[0] = f.p[0], "padding-right" => s.p[1] = f.p[1], "padding-bottom" => s.p[2] = f.p[2], "padding-left" => s.p[3] = f.p[3],
        "inset" => s.inset = f.inset, "top" => s.inset[0] = f.inset[0], "right" => s.inset[1] = f.inset[1], "bottom" => s.inset[2] = f.inset[2], "left" => s.inset[3] = f.inset[3],
        "background" => { s.bg = f.bg; s.back = f.back; s.btext = false; }, "background-color" => s.bg = f.bg, "background-image" => for i in 0..LAYERS { (s.back[i].url, s.back[i].grad) = (f.back[i].url, f.back[i].grad); }, "border" => { s.bs = [0; 4]; s.bw = [0.; 4]; }, "border-radius" => s.radius = f.radius, "box-shadow" => s.shade = f.shade, "text-shadow" => s.i.shade = f.i.shade, "border-width" => s.bw = f.bw, "border-style" => s.bs = f.bs, "border-color" => s.bc = f.bc,
        "vertical-align" => s.valign = f.valign, "overflow" => (s.clip, s.roll) = (f.clip, f.roll), "box-sizing" => s.border_box = f.border_box, "align-items" => s.items = f.items, "align-self" => s.self_ = f.self_, "justify-content" => s.justify = f.justify, "flex-grow" => s.grow = f.grow, "flex-shrink" => s.shrink = f.shrink, "flex-basis" => s.basis = f.basis, "flex-direction" => { s.col = f.col; s.rev = f.rev; }, "flex-wrap" => s.wrap = f.wrap, "order" => s.order = f.order, "aspect-ratio" => s.aspect = f.aspect,
        "z-index" => s.z = f.z, "filter" => s.filt = f.filt, "backdrop-filter" | "-webkit-backdrop-filter" => s.glass = f.glass, "clip-path" | "-webkit-clip-path" => s.snip = f.snip, "mix-blend-mode" => s.blend = f.blend, "opacity" => s.op = f.op, "transform-origin" => s.orig = NIL, "animation" | "animation-name" => s.anim = NIL, "transition" | "transition-property" => s.trans = NIL, "content" => { s.content = f.content; s.has_content = f.has_content; },
        "all" => { let vars = s.i.vars; *s = Style::inherit(par); s.i.vars = vars; }, _ => {});
}
pub(crate) fn apply(c: &Env, strs: &mut Strs, s: &mut Style, par: &Style, prop: Atom, v: &[u8]) {
    // cambia un trozo de los que van juntos en un solo texto
    let slot = |strs: &mut Strs, o: &mut Span, n: usize, i: usize, v: &[u8]| { let key = (exact(v), *o, (n * 16 + i) as u32); if let Some(&p) = strs.made.get(&key) { *o = p; return; } let t = strs.get(*o); let l: Vec<&[u8]> = t.split(|&c| c == 1).collect(); let l: Vec<&[u8]> = (0..n).map(|k| if k == i { v } else { l.get(k).copied().unwrap_or(b"") }).collect(); let t = if l.iter().all(|x| x.is_empty()) { vec![] } else { l.join(&1) }; *o = strs.put(&t); strs.made.insert(key, *o); };
    let wide = matches!(v, b"none" | b"inherit" | b"initial" | b"unset" | b"revert" | b"revert-layer"); if let Some(k) = moves::slot_of(prop).filter(|&k| k < 4) { slot(strs, &mut s.tr, 4, k, if wide { b"" } else { v }); return; }
    if matches!(v, b"inherit" | b"initial" | b"unset" | b"revert" | b"revert-layer") || (is!(prop, "color") && ieq(v, b"currentcolor")) { apply_wide(c, s, par, prop, v); return; }
    let em = s.i.font_px; let len = |o: &mut Len| if let Some(l) = parse_len(c, v, em) { *o = l; };
    let four = |f: &mut dyn FnMut(usize, &[u8])| { let p = split(v, b' '); if p.is_empty() { return; } let n = p.len(); for (i, k) in [0, if n > 1 { 1 } else { 0 }, if n > 2 { 2 } else { 0 }, if n > 3 { 3 } else if n > 1 { 1 } else { 0 }].into_iter().enumerate() { f(i, p[k]); } };
    let len4 = |d: &mut [Len; 4], neg: bool| four(&mut |i, x| if let Some(l) = parse_len(c, x, em) { if neg || !l.set() || l.px + l.pct >= 0. { d[i] = l; } });
    let pair = || -> Option<(Len, Len)> { let p = split(v, b' '); let x = parse_len(c, p.first()?, em)?; Some((x, p.get(1).and_then(|q| parse_len(c, q, em)).unwrap_or(x))) };
    let border = |s: &mut Style, sides: &[usize]| {
        let (mut w, mut st, mut col) = (3. * c.s, 0, CUR);
        for p in split(v, b' ').iter() { if let Some(b) = border_style(p) { st = b; } else if let Some(x) = border_width(c, p, em) { w = x; } else if let Some(k) = parse_color(c, p, 0) { col = k; } }
        for &i in sides { s.bw[i] = w; s.bs[i] = st; s.bc[i] = col; }
    };
    let bw = |o: &mut f32| if let Some(w) = border_width(c, v, em) { *o = w; }; let bs = |o: &mut u8| if let Some(b) = border_style(v) { *o = b; }; let col = |o: &mut u32| if let Some(k) = parse_color(c, v, 0) { *o = k; };
    let paint = |o: &mut Paint| if v == b"none" { *o = Paint { c: 0, id: 0 }; } else if let Some(u) = v.strip_prefix(b"url(") { let e = u.findc(b')', 0).unwrap_or(u.len()); let r = u[..e].trim_ascii().unquote(); if let Some(i) = r.findc(b'#', 0) { *o = Paint { c: u.get(e + 1..).and_then(|k| parse_color(c, k, 0)).unwrap_or(0), id: exact(&r[i + 1..]) as u32 }; } } else if let Some(k) = parse_color(c, v, 0) { *o = Paint { c: k, id: 0 }; };
    let flat; let v = if v.has(b"calc(") && is!(prop, "grid-column" | "grid-row" | "grid-area" | "grid-column-start" | "grid-column-end" | "grid-row-start" | "grid-row-end") {   // `span calc(21 / 3)`: la cuenta, ya hecha
        let (mut o, mut p) = (vec![], 0); while let Some(i) = v.find(b"calc(", p) { let e = (scan_to(v, i + 5, b")") + 1).min(v.len()); o.extend_from_slice(&v[p..i]); o.extend_from_slice((parse_num(c, &v[i..e], 1.).round() as i32).to_string().as_bytes()); p = e; } o.extend_from_slice(&v[p..]); flat = o; &flat[..]
    } else { v };
    let list = split(v, b','); let nth = |i: usize| list[i % list.len().max(1)];   // lo que toca a cada imagen del fondo
    let half = |strs: &mut Strs, o: &mut Span, end: bool| { let t = strs.get(*o); let k = t.findc(b'/', 0); let (a, b) = (t.cut(0, k.unwrap_or(t.len())).trim_ascii(), k.map_or(t, |k| &t[k + 1..]).trim_ascii()); let or = |x: &[u8]| if x.is_empty() || (k.is_none() && !x[0].is_ascii_alphabetic()) { b"auto".to_vec() } else { x.to_vec() }; let t = if end { [if a.is_empty() { b"auto" } else { a }, b"/", v].concat() } else { [v, b"/", &or(b)].concat() }; *o = strs.put(&t); };
    let tiled = |v: &[u8]| match v { b"no-repeat" | b"no-repeat no-repeat" => 0, b"repeat-x" | b"repeat no-repeat" => 1, b"repeat-y" | b"no-repeat repeat" => 2, _ => 3 }; let place = |strs: &mut Strs, l: &mut Layer, v: &[u8]| { let mut t = Style::INITIAL; t.i.font_px = em; background(c, strs, &mut t, v, true); l.x = t.back[0].x; l.y = t.back[0].y; };
    let size = |l: &mut Layer, v: &[u8]| match v { b"cover" => l.fit = 1, b"contain" => l.fit = 2, _ => { l.fit = 0; let p = split(v, b' '); let g = |i: usize| p.get(i).and_then(|q| parse_len(c, q, em)).unwrap_or(AUTO); l.w = g(0); l.h = g(1); } };
    sw!(prop;
        "display" => { use Display::*; s.display = sw!(atom(v); "none" | "table-column" | "table-column-group" => None, "inline" => Inline, "block" | "flow-root" | "-webkit-box" => Block, "inline-block" | "-webkit-inline-box" => InlineBlock,   // las `-webkit-box` que quedan son para enseñar pocas líneas
            "list-item" => ListItem, "flex" | "-webkit-flex" | "-ms-flexbox" => Flex, "inline-flex" => InlineFlex, "grid" => Grid, "inline-grid" => InlineGrid, "table" => Table, "inline-table" => InlineTable, "table-row-group" | "table-header-group" | "table-footer-group" => RowGroup, "table-row" => Row, "table-cell" => Cell, "table-caption" => Caption, "contents" => Contents, _ => s.display); },
        "position" => s.pos = sw!(atom(v); "static" => Pos::Static, "relative" => Pos::Relative, "absolute" => Pos::Absolute, "fixed" => Pos::Fixed, "sticky" | "-webkit-sticky" => Pos::Sticky, _ => s.pos),
        "float" => s.flt = match v { b"left" | b"inline-start" => 1, b"right" | b"inline-end" => 2, _ => 0 }, "clear" => s.clear = match v { b"left" => 1, b"right" => 2, b"both" => 3, _ => 0 }, "box-sizing" => s.border_box = v == b"border-box",
        "width" | "inline-size" => len(&mut s.w), "height" | "block-size" => len(&mut s.h), "min-width" | "min-inline-size" => len(&mut s.min_w), "max-width" | "max-inline-size" => len(&mut s.max_w), "min-height" | "min-block-size" => len(&mut s.min_h), "max-height" | "max-block-size" => len(&mut s.max_h),
        "margin" => len4(&mut s.m, true), "padding" => len4(&mut s.p, false), "inset" => len4(&mut s.inset, true),
        "margin-top" | "margin-block-start" => len(&mut s.m[0]), "margin-right" | "margin-inline-end" => len(&mut s.m[1]), "margin-bottom" | "margin-block-end" => len(&mut s.m[2]), "margin-left" | "margin-inline-start" => len(&mut s.m[3]),
        "margin-inline" => if let Some((x, y)) = pair() { s.m[3] = x; s.m[1] = y; }, "margin-block" => if let Some((x, y)) = pair() { s.m[0] = x; s.m[2] = y; }, "padding-inline" => if let Some((x, y)) = pair() { s.p[3] = x; s.p[1] = y; }, "padding-block" => if let Some((x, y)) = pair() { s.p[0] = x; s.p[2] = y; }, "inset-inline" => if let Some((x, y)) = pair() { s.inset[3] = x; s.inset[1] = y; }, "inset-block" => if let Some((x, y)) = pair() { s.inset[0] = x; s.inset[2] = y; },
        "padding-top" | "padding-block-start" => len(&mut s.p[0]), "padding-right" | "padding-inline-end" => len(&mut s.p[1]), "padding-bottom" | "padding-block-end" => len(&mut s.p[2]), "padding-left" | "padding-inline-start" => len(&mut s.p[3]),
        "top" | "inset-block-start" => len(&mut s.inset[0]), "right" | "inset-inline-end" => len(&mut s.inset[1]), "bottom" | "inset-block-end" => len(&mut s.inset[2]), "left" | "inset-inline-start" => len(&mut s.inset[3]),
        "border" => border(s, &[0, 1, 2, 3]), "border-top" | "border-block-start" => border(s, &[0]), "border-right" | "border-inline-end" => border(s, &[1]), "border-bottom" | "border-block-end" => border(s, &[2]), "border-left" | "border-inline-start" => border(s, &[3]), "border-block" => border(s, &[0, 2]), "border-inline" => border(s, &[1, 3]),
        "outline" => { (s.ol[0], s.oc, s.os) = (3., CUR, 0); for x in split(v, b' ').iter().copied() { if let Some(b) = ring_style(x) { s.os = b; } else if let Some(w) = border_width(c, x, em) { s.ol[0] = w; } else if let Some(k) = parse_color(c, x, 0) { s.oc = k; } } },
        "outline-width" => if let Some(w) = border_width(c, v, em) { s.ol[0] = w; }, "outline-style" => if let Some(b) = ring_style(v) { s.os = b; }, "outline-color" => if let Some(k) = parse_color(c, v, 0) { s.oc = k; }, "outline-offset" => if let Some(l) = parse_len(c, v, em) { s.ol[1] = l.px; },
        "border-width" => four(&mut |i, x| if let Some(w) = border_width(c, x, em) { s.bw[i] = w; }), "border-style" => four(&mut |i, x| if let Some(b) = border_style(x) { s.bs[i] = b; }), "border-color" => four(&mut |i, x| if let Some(k) = parse_color(c, x, 0) { s.bc[i] = k; }),
        "border-top-width" | "border-block-start-width" => bw(&mut s.bw[0]), "border-right-width" | "border-inline-end-width" => bw(&mut s.bw[1]), "border-bottom-width" | "border-block-end-width" => bw(&mut s.bw[2]), "border-left-width" | "border-inline-start-width" => bw(&mut s.bw[3]), "border-top-style" | "border-block-start-style" => bs(&mut s.bs[0]), "border-right-style" | "border-inline-end-style" => bs(&mut s.bs[1]), "border-bottom-style" | "border-block-end-style" => bs(&mut s.bs[2]), "border-left-style" | "border-inline-start-style" => bs(&mut s.bs[3]),
        "border-top-color" | "border-block-start-color" => col(&mut s.bc[0]), "border-right-color" | "border-inline-end-color" => col(&mut s.bc[1]), "border-bottom-color" | "border-block-end-color" => col(&mut s.bc[2]), "border-left-color" | "border-inline-start-color" => col(&mut s.bc[3]),
        "border-radius" => { let p = split(v.cut(0, scan_to(v, 0, b"/")), b' '); if !p.is_empty() { let n = p.len(); for (i, k) in [0, 1 % n, if n > 2 { 2 } else { 0 }, if n > 3 { 3 } else { 1 % n }].into_iter().enumerate() { if let Some(l) = parse_len(c, p[k], em).filter(|l| l.px + l.pct >= 0.) { s.radius[i] = l; } } } },
        "border-block-width" => for (i, x) in split(v, b' ').iter().copied().cycle().take(2).enumerate() { if let Some(w) = border_width(c, x, em) { s.bw[[0, 2][i]] = w; } }, "border-block-style" => for (i, x) in split(v, b' ').iter().copied().cycle().take(2).enumerate() { if let Some(b) = border_style(x) { s.bs[[0, 2][i]] = b; } }, "border-block-color" => for (i, x) in split(v, b' ').iter().copied().cycle().take(2).enumerate() { if let Some(k) = parse_color(c, x, 0) { s.bc[[0, 2][i]] = k; } }, "border-inline-width" => for (i, x) in split(v, b' ').iter().copied().cycle().take(2).enumerate() { if let Some(w) = border_width(c, x, em) { s.bw[[3, 1][i]] = w; } }, "border-inline-style" => for (i, x) in split(v, b' ').iter().copied().cycle().take(2).enumerate() { if let Some(b) = border_style(x) { s.bs[[3, 1][i]] = b; } }, "border-inline-color" => for (i, x) in split(v, b' ').iter().copied().cycle().take(2).enumerate() { if let Some(k) = parse_color(c, x, 0) { s.bc[[3, 1][i]] = k; } }, 
        "border-top-left-radius" | "border-start-start-radius" => len(&mut s.radius[0]), "border-top-right-radius" | "border-start-end-radius" => len(&mut s.radius[1]), "border-bottom-right-radius" | "border-end-end-radius" => len(&mut s.radius[2]), "border-bottom-left-radius" | "border-end-start-radius" => len(&mut s.radius[3]),
        "color" => if let Some(k) = parse_color(c, v, 0).filter(|&k| k != CUR) { s.i.color = k; }, "background-color" => col(&mut s.bg), "background" => background(c, strs, s, v, true), "background-image" => background(c, strs, s, v, false),
        "background-clip" | "-webkit-background-clip" => s.btext = v.has(b"text"), "-webkit-text-fill-color" => if let Some(k) = parse_color(c, v, 0).filter(|&k| k != CUR) { s.i.color = k; },
        "background-repeat" => if !list.is_empty() { for i in 0..LAYERS { s.back[i].repeat = tiled(nth(i)); } }, "background-size" => if !list.is_empty() { for i in 0..LAYERS { size(&mut s.back[i], nth(i)); } }, "background-position" => if !list.is_empty() { for i in 0..LAYERS { place(strs, &mut s.back[i], nth(i)); } },
        "font-size" => font_size(c, s, par, v), "font-weight" => s.i.weight = match v { b"bold" => 700, b"normal" => 400, b"bolder" => par.i.weight.max(700), b"lighter" => 300, _ => numd(v, s.i.weight as f32).clamp(1., 1000.) as u16 },
        "font-style" => s.i.italic = v.starts_with(b"italic") || v.starts_with(b"oblique"), "font-family" => s.i.family = font_family(v),
        "font" => { short_font(c, s, par, v); },
        "line-height" => line_height(c, s, v), "letter-spacing" => if let Some(l) = parse_len(c, v, em) { s.i.letter = l.px; }, "text-indent" => len(&mut s.i.indent),
        "text-align" => s.i.align = match v { b"center" | b"-webkit-center" => Al::Center, b"right" | b"end" => Al::End, b"left" | b"start" | b"justify" => Al::Start, _ => s.i.align },
        "text-decoration" | "text-decoration-line" => s.i.deco = if v.starts_with(b"none") { 0 } else { v.has(b"underline") as u8 | (v.has(b"line-through") as u8) << 1 }, "text-transform" => s.i.transform = match v { b"uppercase" => 1, b"lowercase" => 2, b"capitalize" => 3, _ => 0 },
        "white-space" => s.i.wsp = match v { b"nowrap" => Wsp::Nowrap, b"pre" => Wsp::Pre, b"pre-wrap" | b"break-spaces" => Wsp::PreWrap, b"pre-line" => Wsp::PreLine, b"normal" => Wsp::Normal, _ => s.i.wsp }, "text-wrap" => if v == b"nowrap" { s.i.wsp = Wsp::Nowrap; },
        "overflow-wrap" | "word-wrap" => s.i.break_word = v != b"normal", "word-break" => if v != b"normal" && v != b"keep-all" { s.i.break_word = true; },
        "vertical-align" => s.valign = sw!(atom(v); "baseline" => Va::Baseline, "sub" => Va::Sub, "super" => Va::Super, "middle" => Va::Middle, "top" | "text-top" => Va::Top, "bottom" | "text-bottom" => Va::Bottom, _ => if let Some(l) = parse_len(c, v, em) { s.valign_len = l; Va::Len } else { s.valign }),
        "list-style" | "list-style-type" => for p in split(v, b' ').iter() { s.i.list = sw!(atom(p); "none" => 0, "disc" => 1, "circle" => 2, "square" => 3, "decimal" => 4, "lower-alpha" | "lower-latin" => 5, "upper-alpha" | "upper-latin" => 6, "lower-roman" => 7, "upper-roman" => 8, _ => s.i.list); },
        "box-shadow" | "-webkit-box-shadow" => if let Some(l) = shade::list(c, v, em, false) { s.shade = l; }, "text-shadow" => if let Some(l) = shade::list(c, v, em, true) { s.i.shade = l; },
        "opacity" => s.op = parse_num(c, v, 1.).clamp(0., 1.), "transform-origin" => s.orig = strs.put(v),
        "animation" | "-webkit-animation" => s.anim = if wide { NIL } else { strs.put(&moves::apart_all(v, 8).join(&1)) }, "transition" | "-webkit-transition" => s.trans = if wide { NIL } else { strs.put(&moves::apart_all(v, 4).join(&1)) },
        "animation-name" => slot(strs, &mut s.anim, 8, 0, v), "animation-duration" => slot(strs, &mut s.anim, 8, 1, v), "animation-timing-function" => slot(strs, &mut s.anim, 8, 2, v), "animation-delay" => slot(strs, &mut s.anim, 8, 3, v), "animation-iteration-count" => slot(strs, &mut s.anim, 8, 4, v), "animation-direction" => slot(strs, &mut s.anim, 8, 5, v), "animation-fill-mode" => slot(strs, &mut s.anim, 8, 6, v), "animation-play-state" => slot(strs, &mut s.anim, 8, 7, v),
        "transition-property" => slot(strs, &mut s.trans, 4, 0, v), "transition-duration" => slot(strs, &mut s.trans, 4, 1, v), "transition-timing-function" => slot(strs, &mut s.trans, 4, 2, v), "transition-delay" => slot(strs, &mut s.trans, 4, 3, v),
        "contain" => s.tight = v.ifind(b"size", 0).is_some() || v == b"strict", "container-type" => { s.cont = conts(v); s.tight = s.cont > 0; }, "container-name" => s.cname = atom(v), // límite: un solo nombre por contenedor
        "container" => { let i = v.findc(b'/', 0).unwrap_or(v.len()); s.cname = atom(v[..i].trim_ascii()); s.cont = conts(&v[i..]); s.tight = s.cont > 0; },
        "filter" => s.filt = if ieq(v, b"none") { NIL } else { strs.put(v) }, "backdrop-filter" | "-webkit-backdrop-filter" => s.glass = if ieq(v, b"none") { NIL } else { strs.put(v) }, "clip-path" | "-webkit-clip-path" => s.snip = if ieq(v, b"none") { NIL } else { strs.put(v) }, "clip" => if s.snip.is_empty() && istarts(v, b"rect(") { let mut o = v[5..].to_vec(); for c in &mut o { if *c == b',' { *c = b' '; } } s.snip = strs.put(&[b"clip(", &o[..]].concat()); }, "mix-blend-mode" => s.blend = crate::board::OPS[11..].iter().position(|o| ieq(v, o.as_bytes())).map_or(0, |i| i as u8 + 11),
        "touch-action" | "-ms-touch-action" => s.palm = match v { b"auto" | b"manipulation" | b"" => 0, _ => { let has = |w: &[u8]| v.split(|c| *c == b' ').any(|t| t.starts_with(w)); 7 & !(has(b"pan-x") as u8 | has(b"pan-left") as u8 | has(b"pan-right") as u8 | (has(b"pan-y") as u8 | has(b"pan-up") as u8 | has(b"pan-down") as u8) << 1 | (has(b"pinch") as u8) << 2) } }, "break-before" | "page-break-before" => s.cut = s.cut & !1 | leaf(v) as u8, "break-after" | "page-break-after" => s.cut = s.cut & !10 | (leaf(v) as u8) << 1 | (v.starts_with(b"avoid") as u8) << 3, "break-inside" | "page-break-inside" => s.cut = s.cut & !4 | (v.starts_with(b"avoid") as u8) << 2, "print-color-adjust" | "-webkit-print-color-adjust" | "color-adjust" => s.i.exact = v == b"exact", "caption-side" => s.i.below = v == b"bottom", "visibility" => s.i.visible = v == b"visible", "pointer-events" => s.i.ghost = v == b"none", "user-select" | "-webkit-user-select" => s.i.nosel = v == b"none", "object-fit" => s.fit = sw!(atom(v); "contain" => 1, "cover" => 2, "none" => 3, "scale-down" => 4, _ => 0), "overflow" | "overflow-x" | "overflow-y" => { let l = split(v, b' '); let k = |i: usize| sw!(atom(l.get(i).or(l.first()).copied().unwrap_or(b"")); "visible" => 0u8, "hidden" => 1, "clip" => 2, "scroll" => 4, _ => 3); if !is!(prop, "overflow-y") { s.roll = s.roll & !7 | k(0); } if !is!(prop, "overflow-x") { s.roll = s.roll & !56 | k(1) << 3; } s.clip = s.roll & 63 != 0; }, "scrollbar-width" => s.roll = s.roll & 63 | ((v == b"none") as u8) << 6, "z-index" => s.z = if v == b"auto" { None } else { Some(numd(v, 0.) as i32) }, "cursor" => { let w = v.rsplit(|&c| c == b',').next().unwrap_or(v).trim_ascii().text(); s.i.cursor = crate::app::CURSORS.iter().find(|c| c.1.split(' ').any(|n| n == w)).map_or(0, |c| c.0 as u8); },
        "border-collapse" => s.i.collapse = v == b"collapse", "border-spacing" => if let Some((x, y)) = pair() { s.i.sp_h = x.px; s.i.sp_v = y.px; },
        "flex-direction" => { s.col = v.starts_with(b"column"); s.rev = v.ends_with(b"reverse"); }, "flex-wrap" => s.wrap = v.starts_with(b"wrap"), "flex-flow" => { s.col = v.has(b"column"); s.rev = v.has(b"-reverse"); s.wrap = v.has(b"wrap") && !v.has(b"nowrap"); },
        "flex-grow" => s.grow = parse_num(c, v, 0.).max(0.), "flex-shrink" => s.shrink = parse_num(c, v, 1.).max(0.), "flex-basis" => if v == b"content" { s.basis = AUTO; } else { len(&mut s.basis); s.basis = part(s.basis, v); },
        "flex" => match v {
            b"none" => { s.grow = 0.; s.shrink = 0.; s.basis = AUTO; } b"auto" => { s.grow = 1.; s.shrink = 1.; s.basis = AUTO; }
            _ => { s.grow = 1.; s.shrink = 1.; s.basis = part(ZERO, b"0%"); let mut k = 0; for p in split(v, b' ').iter() { match Calc::new(c, p, em).expr() { Some(x) if x.num && k < 2 => { let n = (x.px as f32).max(0.); if k == 0 { s.grow = n; } else { s.shrink = n; } k += 1; } _ => if let Some(l) = parse_len(c, p, em) { s.basis = part(l, p); } } } }
        },
        "order" => s.order = numd(v, 0.) as i32, "justify-content" => s.justify = align_of(v), "align-items" => s.items = align_of(v), "align-self" => s.self_ = align_of(v), "align-content" => s.acontent = align_of(v), "justify-items" => s.jitems = align_of(v), "justify-self" => s.jself = align_of(v),
        "place-items" | "place-content" | "place-self" => { let p = split(v, b' '); if p.is_empty() { return; } let (x, y) = (align_of(p[0]), align_of(p[p.len().min(2) - 1])); sw!(prop; "place-items" => { s.items = x; s.jitems = y; }, "place-content" => { s.acontent = x; s.justify = y; }, _ => { s.self_ = x; s.jself = y; }); },
        "gap" | "grid-gap" => if let Some((x, y)) = pair() { s.gap_r = x; s.gap_c = y; }, "row-gap" | "grid-row-gap" => len(&mut s.gap_r), "column-gap" | "grid-column-gap" => len(&mut s.gap_c),
        "grid-template-columns" => s.gcols = strs.put(v), "grid-template-rows" => s.grows = strs.put(v), "grid-template-areas" => s.gareas = strs.put(v), "grid-auto-rows" => s.gauto_rows = strs.put(v), "grid-auto-flow" => s.gflow_col = v.starts_with(b"column"),
        "grid-template" | "grid" => { let sl = scan_to(v, 0, b"/"); let r = v.cut(0, sl).trim_ascii(); if r.contains(&b'"') || r.contains(&b'\'') {   // tras cada línea entre comillas puede ir su alto: «"cabecera"auto"cuerpo"1fr»
            s.gareas = strs.put(r); let (mut out, mut i, mut open) = (Vec::new(), 0, false); while i < r.len() { let q = r[i]; if q == b'"' || q == b'\'' { if open { out.extend(b" auto "); } i = r[i + 1..].iter().position(|&c| c == q).map_or(r.len(), |e| i + e + 2); open = true; } else { let e = r[i..].iter().position(|c| matches!(c, b'"' | b'\'')).map_or(r.len(), |e| i + e); let w = r[i..e].trim_ascii(); if !w.is_empty() { out.push(b' '); out.extend(w); if !w.starts_with(b"[") || !w.ends_with(b"]") { open = false; } } i = e; } } if open { out.extend(b" auto"); } s.grows = strs.put(out.trim_ascii());
        } else { s.grows = strs.put(r); } if sl < v.len() { s.gcols = strs.put(v[sl + 1..].trim_ascii()); } },
        "grid-column" => s.gcol = strs.put(v), "grid-row" => s.grow_ = strs.put(v), "grid-area" => s.garea = strs.put(v), "grid-column-start" => half(strs, &mut s.gcol, false), "grid-column-end" => half(strs, &mut s.gcol, true), "grid-row-start" => half(strs, &mut s.grow_, false), "grid-row-end" => half(strs, &mut s.grow_, true), "table-layout" => s.tfixed = v == b"fixed", "appearance" | "-webkit-appearance" => { s.plain = v == b"none"; s.up = s.up & 3 | (v == b"slider-vertical") as u8 * 4; }, "direction" => s.up = s.up & 5 | (v == b"rtl") as u8 * 2, "writing-mode" => s.up = s.up & 6 | v.starts_with(b"vertical") as u8, "color-scheme" => { let on = v.ifind(b"dark", 0).is_some() && (v.ifind(b"light", 0).is_none() || DARK.load(Relaxed)) && !c.paper; if par.i.dark == 2 && on { s.i.color = 0xFFFF_FFFF; } s.i.dark = on as u8; }, "accent-color" => s.i.accent = parse_color(c, v, 0).map_or(ACCENT, |k| if k == CUR { s.i.color } else { k | 0xFF00_0000 }), "text-overflow" => s.ellip = v.has(b"ellipsis"), "-webkit-line-clamp" | "line-clamp" => s.clamp = numd(v, 0.) as u8,
        "content" => {
            s.has_content = v != b"none" && v != b"normal"; let (mut o, mut i) = (vec![], 0);
            while i < v.len() && v[i] != b'/' { if istarts(&v[i..], b"attr(") { let e = scan_to(v, i + 5, b")"); o.push(1); o.extend(v.cut(i + 5, e).split(|&c| ws(c) || c == b',').find(|t| !t.is_empty()).unwrap_or(b"")); o.push(2); i = e + 1; } else if v[i] == b'"' || v[i] == b'\'' { let e = skip_str(v, i); if e > i + 1 { o.extend(unescape(v.cut(i + 1, e - 1), true)); } i = e; } else if v[i] == b'(' { i = scan_to(v, i + 1, b")") + 1; } else { i += 1; } }
            s.content = strs.put(&o);
        },
        "mask" | "-webkit-mask" => { let mut t = Style::INITIAL; t.i.font_px = em; background(c, strs, &mut t, v, true); s.crop = t.back[0].grad; s.mask = if s.crop && !t.back[1].url.is_empty() { BARE } else { t.back[0] }; }, "mask-image" | "-webkit-mask-image" => { let mut t = Style::INITIAL; background(c, strs, &mut t, v, false); s.crop = t.back[0].grad; (s.mask.url, s.mask.grad) = if s.crop && !t.back[1].url.is_empty() { (NIL, false) } else { (t.back[0].url, s.crop) }; },
        "mask-size" | "-webkit-mask-size" => size(&mut s.mask, v), "mask-position" | "-webkit-mask-position" => place(strs, &mut s.mask, v), "mask-repeat" | "-webkit-mask-repeat" => s.mask.repeat = tiled(v),
        "fill" => paint(&mut s.i.fill), "stroke" => paint(&mut s.i.stroke), "stroke-width" => s.i.stroke_w = num(v).filter(|_| v.last().is_some_and(|c| c.is_ascii_digit() || *c == b'.')).or_else(|| Some(parse_len(c, v, em).filter(|l| l.set())?.px / c.s)).unwrap_or(s.i.stroke_w).max(0.),
        "fill-opacity" => s.i.fill_a = parse_num(c, v, 1.).clamp(0., 1.), "stroke-opacity" => s.i.stroke_a = parse_num(c, v, 1.).clamp(0., 1.), "fill-rule" => s.i.pen = s.i.pen & !1 | (v == b"evenodd") as u8,
        "image-rendering" => s.i.pen = s.i.pen & !128 | (matches!(v, b"pixelated" | b"crisp-edges") as u8) << 7, "stroke-linecap" => s.i.pen = s.i.pen & !6 | match v { b"round" => 2, b"square" => 4, _ => 0 }, "stroke-linejoin" => s.i.pen = s.i.pen & !24 | match v { b"round" => 8, b"bevel" => 16, _ => 0 },
        "stop-color" => col(&mut s.bg), "stop-opacity" => s.shrink = parse_num(c, v, 1.).clamp(0., 1.),   // una parada de un degradado no tiene fondo ni encoge: ahí se guardan
        "aspect-ratio" => { let q = v.findc(b'/', 0); let x = numd(v.strip_prefix(b"auto").unwrap_or(v), 0.); let y = q.map_or(1., |q| numd(&v[q + 1..], 1.)); s.aspect = if y > 0. { x / y } else { 0. }; },
        _ => {}
    );
}

// ---------- cascada ----------
/// La letra escrita de una vez (`italic bold 12px/1.5 Arial, serif`). Devuelve las familias.
fn short_font<'a>(c: &Env, s: &mut Style, par: &Style, v: &'a [u8]) -> Option<&'a [u8]> {
    let p = split(v, b' '); let mut i = 0; s.i.weight = 400; s.i.italic = false; s.i.lh_kind = 0;
    while let Some(x) = p.get(i) { if ieq(x, b"italic") || ieq(x, b"oblique") { s.i.italic = true; } else if ieq(x, b"bold") { s.i.weight = 700; } else if x.len() == 3 && x[0].is_ascii_digit() && x[2].is_ascii_digit() { s.i.weight = numd(x, 400.) as u16; } else if !ieq(x, b"normal") && !ieq(x, b"small-caps") { break; } i += 1; }
    let x = p.get(i)?; let sl = scan_to(x, 0, b"/"); font_size(c, s, par, x.cut(0, sl)); if sl < x.len() { line_height(c, s, &x[sl + 1..]); } let f = p.get(i + 1)?; let f = &v[f.as_ptr() as usize - v.as_ptr() as usize..]; s.i.family = font_family(f); Some(f)
}
/// Lo mismo para un lienzo: nada si no se entiende.
pub fn font_of(c: &Env, v: &[u8], par: &Style) -> Option<(Inh, String)> { let mut s = Style::inherit(par); s.i.font_px = -1.; let f = short_font(c, &mut s, par, v.trim_ascii())?.text(); (s.i.font_px >= 0.).then_some((s.i, f)) }
/// Atributos HTML antiguos con efecto visual.
fn hints(c: &Env, d: &Dom, s: &mut Style, n: Id) {
    let px = |at: Atom, o: &mut Len| { let v = d.attr(n, at).trim_ascii(); if let Some(f) = num(v).filter(|&f| f >= 0.) { *o = if v.ends_with(b"%") { Len::pct(f / 100.) } else { Len::px(f * c.s) }; } };
    let col = |at: Atom, o: &mut u32| { let v = d.attr(n, at); if let Some(k) = parse_color(c, v, 0).or_else(|| hex_color(v)) { *o = k; } };
    let boxed = |s: &mut Style, w: f32| { s.bw = [w; 4]; s.bs = [1; 4]; s.bc = [0xFF80_8080; 4]; }; let al = d.attr(n, a!("align")); let tag = d.n[n].tag;
    sw!(tag;
        "canvas" => { if ieq(al, b"left") { s.flt = 1; } if ieq(al, b"right") { s.flt = 2; } },   // sus medidas no son un estilo: son los puntos que tiene
        "img" | "svg" | "video" | "iframe" | "embed" | "object" => { px(a!("width"), &mut s.w); px(a!("height"), &mut s.h); if ieq(al, b"left") { s.flt = 1; } if ieq(al, b"right") { s.flt = 2; } },
        "table" => {
            px(a!("width"), &mut s.w); col(a!("bgcolor"), &mut s.bg); if d.has(n, a!("cellspacing")) { s.i.sp_h = numd(d.attr(n, a!("cellspacing")), 0.) * c.s; s.i.sp_v = s.i.sp_h; }
            let b = numd(d.attr(n, a!("border")), 0.); if b > 0. { boxed(s, b * c.s); } if ieq(al, b"center") { s.m[1] = AUTO; s.m[3] = AUTO; } if ieq(al, b"right") { s.flt = 2; }
        },
        "tr" | "tbody" | "thead" | "body" | "div" | "p" | "h1" | "h2" | "h3" | "caption" | "td" | "th" => {
            if is!(tag, "td" | "th") {
                px(a!("width"), &mut s.w); px(a!("height"), &mut s.h); if d.has(n, a!("nowrap")) { s.i.wsp = Wsp::Nowrap; }
                if let Some(t) = d.up(n).find(|&t| is!(d.n[t].tag, "table")) { if d.has(t, a!("cellpadding")) { s.p = [Len::px(numd(d.attr(t, a!("cellpadding")), 0.) * c.s); 4]; } if numd(d.attr(t, a!("border")), 0.) > 0. { boxed(s, c.s); } }
            }
            col(a!("bgcolor"), &mut s.bg); if is!(tag, "body") { col(a!("text"), &mut s.i.color); }
            if !al.is_empty() { s.i.align = if ieq(al, b"center") { Al::Center } else if ieq(al, b"right") { Al::End } else { Al::Start }; }
            let v = d.attr(n, a!("valign")); if !v.is_empty() { s.valign = if ieq(v, b"top") { Va::Top } else if ieq(v, b"bottom") { Va::Bottom } else { Va::Middle }; }
        },
        "font" => { col(a!("color"), &mut s.i.color); if d.has(n, a!("face")) { s.i.family = font_family(d.attr(n, a!("face"))); } let z = d.attr(n, a!("size")); if !z.is_empty() { let k = numd(z, 0.) as i32 + if matches!(z[0], b'+' | b'-') { 3 } else { 0 }; s.i.font_px = [10., 13., 16., 18., 24., 32., 48.][k.clamp(1, 7) as usize - 1] * c.s; } },
        "select" => if d.listy(n) { s.h = Len::px((numd(d.attr(n, a!("size")), 4.).clamp(1., 1000.) * 18. + 4.) * c.s); },   // límite: filas de la letra de siempre; con otra más grande se ven menos, y se desplaza
        "hr" => px(a!("width"), &mut s.w), "ol" => match d.attr(n, a!("type")) { b"a" => s.i.list = 5, b"A" => s.i.list = 6, b"i" => s.i.list = 7, b"I" => s.i.list = 8, _ => {} }, _ => {});
}

/// Lo que un elemento SVG dice de su aspecto con atributos: manda menos que cualquier regla.
fn svg_attrs(c: &Env, strs: &mut Strs, d: &Dom, s: &mut Style, par: &Style, n: Id, var: impl Fn(u32, &[u8], &mut Vec<u8>) -> bool) {
    for (k, v) in d.attr_list(n) {
        if !is!(k, "fill" | "stroke" | "stroke-width" | "fill-rule" | "stroke-linecap" | "stroke-linejoin" | "fill-opacity" | "stroke-opacity" | "stop-color" | "stop-opacity" | "opacity" | "display" | "visibility" | "color" | "font-size" | "font-family" | "font-weight" | "font-style" | "letter-spacing") { continue; }
        let mut v = v.trim_ascii().to_vec(); if v.has(b"var(") { let mut o = vec![]; if !var(s.i.vars, &v, &mut o) { continue; } v = o; } if v.is_empty() { continue; } if is!(k, "font-size" | "letter-spacing") && v[v.len() - 1].is_ascii_digit() { v.extend(b"px"); } apply(c, strs, s, par, k, &v);
    }
}
/// Estilo de un elemento SVG por sí solo, según sus atributos: para los archivos sueltos y para lo que se copia con `<use>`, que hereda de donde se usa.
// límite: a lo copiado no le llegan las reglas de las hojas; casi todos los juegos de iconos usan atributos
pub fn loose(c: &Env, d: &Dom, n: Id, par: &Style) -> Style {
    let (mut s, mut strs) = (Style::inherit(par), Strs::default()); svg_attrs(c, &mut strs, d, &mut s, par, n, |_, _, _| false); let t = d.attr(n, a!("style"));
    if !t.is_empty() {
        let (mut rs, names, mut lost, mut ds, mut p) = (Rules::default(), Map::default(), Map::default(), vec![], 0); let mut z = SheetParser { rs: &mut rs, c, names: &names, lost: &mut lost, origin: 2, doc: 0, base: "", depth: 0 }; while p < t.len() { let e = scan_to(t, p, b";"); z.decl(t.cut(p, e), &mut ds); p = e + 1; }
        for x in ds.iter().filter(|x| !x.custom && !x.has_var) { apply(c, &mut strs, &mut s, par, x.prop, rs.strs.get(x.val)); }
    } settle(&mut s); s.i.alpha = par.i.alpha * s.op; s
}
/// Lo que queda por decidir cuando ya se sabe todo de un elemento.
pub(crate) fn settle(s: &mut Style) { for i in 0..4 { if s.bs[i] == 0 { s.bw[i] = 0.; } if s.bc[i] == CUR { s.bc[i] = s.i.color; } } if s.bg == CUR { s.bg = s.i.color; } if s.oc == CUR { s.oc = s.i.color; } let col = s.i.color; for q in s.shade.iter_mut().chain(&mut s.i.shade) { if q.c == CUR { q.c = col; } } s.i.lit |= s.btext; }

/// Los estilos de un elemento: el suyo, `::before`, `::after` y, si está por encima de todo, `::backdrop`.
pub type Four = [u32; 4];
/// Estilos calculados de una página. Los iguales se guardan una sola vez.
#[derive(Default)]
pub struct Styles { pub v: Vec<Style>, pub strs: Strs, pub rem: f32, /** lo que más sobresale una sombra */ pub halo: f32, /** hay cajas que cambian lo que tienen debajo */ pub glassy: bool, /** por nodo: propio, ::before, ::after; en un deslizador, propio, carril y tirador */ pub of: Vec<Four>, vars: Vars, /** lo que ocupaba todo recién calculado */ first: usize }
impl Styles {
    /// Las variables solo le interesan a JavaScript.
    pub fn forget_vars(&mut self) { self.vars = Vars::default(); }
    /// Valor de una variable (`--color`) para un estilo.
    pub fn var(&self, rules: &Parsed, st: u32, name: &str) -> String { let Some(s) = self.v.get(st as usize) else { return String::new() }; let rs = &rules.rs; let mut o = vec![]; match self.vars.find(rs, s.vars(), exact(name.as_bytes())) { Some(v) if self.vars.subst(rs, s.vars(), rs.strs.get(v), &mut o, 0) => o.trim_ascii().text(), _ => String::new() } }
    fn weight(&self) -> usize { self.v.len() * size_of::<Style>() + self.vars.names.len() * 16 + self.strs.buf.len() }
    /// ¿Se ha ido llenando de cosas viejas? Entonces conviene calcularlo todo de nuevo.
    pub fn heavy(&self) -> bool { self.weight() > self.first * 2 + (1 << 20) }
    /// El mismo texto, con las variables que ve `s`.
    pub fn fill(&self, rules: &Parsed, s: &Style, v: &[u8]) -> Option<Vec<u8>> { let mut o = vec![]; self.vars.subst(&rules.rs, s.vars(), v, &mut o, 0).then_some(o) }
    pub fn bytes(&self) -> usize { self.vars.names.capacity() * 16 +  self.v.capacity() * size_of::<Style>() + self.strs.buf.capacity() + self.of.capacity() * 12 } }

struct Cascade<'a> { /** el elemento sin nada de lo que dice la web, por si algún `revert` lo pide */ plain: Option<Style>, /** lo que medían los contenedores la última vez */ wide: &'a Map<Id, [f32; 2]>, /** el documento en el que se está, y las hojas que valen ahí */ doc: (Id, &'a [u64]), mv: &'a mut Moves, rs: &'a Rules, d: &'a Dom, hide: &'a [Atom], env: Env, inline: Map<u32, Span>, out: Styles, pool: Map<u64, Vec<u32>>, vars: Vars, /** reglas de cada parte: suya, ::before, ::after, ayuda, carril y tirador */ buf: [Vec<(u64, u32)>; 7], ds: Vec<Decl> }
impl Cascade<'_> {
    fn gather(&mut self, n: Id, bl: &Bloom) {
        let mut buf = std::mem::take(&mut self.buf); for b in &mut buf { b.clear(); } let (rs, d, on) = (self.rs, self.d, self.doc.1); let e = &d.n[n];
        // `rank`: manda más lo de fuera que lo que una sombra dice de su dueño o de lo que enseña (1), y lo que se le dice a un `part` más que lo suyo (3)
        let mut test = |v: &[u32], on: &[u64], n: Id, rank: u64| for &i in v { let r = &rs.rules[i as usize]; if (r.doc == 0 || on.get(r.doc as usize >> 6).is_some_and(|w| w >> (r.doc & 63) & 1 != 0)) && bl.has(&r.sel.need) && rs.matches(d, &r.sel, n) && (r.cond == 0 || self.fits(r.cond, n)) { buf[r.sel.pseudo as usize].push(((if r.origin == 0 { 0 } else { rank }) << 62 | (r.layer as u64) << 52 | (r.sel.spec.min(0x3FFF_FFFF) as u64) << 22 | r.order.min(0x3F_FFFF) as u64, i)); } };
        if e.id != 0 { if let Some(v) = rs.id.get(&e.id) { test(v, on, n, 2); } } for c in d.classes(n) { if let Some(v) = rs.cls.get(c) { test(v, on, n, 2); } } if let Some(v) = rs.tag.get(&d.sort_of(n)) { test(v, on, n, 2); } test(&rs.any, on, n, 2);
        if !d.shadows.is_empty() { if let Some(s) = d.shadow(n) { test(&rs.hosts, rs.on(s), s, 1); } let mut p = d.slot_of(n); while let Some(q) = p { test(&rs.slotted, rs.on(d.tree(q)), n, 1); p = d.slot_of(q); } if d.has(n, a!("part")) { if let Some(h) = d.owner(d.tree(n)) { test(&rs.parts, rs.on(d.tree(h)), n, 3); } } }
        for b in &mut buf { b.sort_unstable_by_key(|k| k.0); } self.buf = buf;
    }
    fn above(&self, n: Id, ok: impl Fn(&Style) -> bool) -> Option<(Id, &Style)> { self.d.way(n).skip(1).filter(|&p| p != DOC).filter_map(|p| Some((p, self.out.v.get(self.out.of[p as usize][0] as usize)?))).find(|p| ok(p.1)) }
    /// ¿Cumple su contenedor lo que pide ese `@container`, y los de fuera? Hasta que no se ha colocado una vez, no se sabe lo que mide, y no.
    fn fits(&self, mut c: u16, n: Id) -> bool {
        while c != 0 {
            let (up, name, q) = self.rs.conts[c as usize - 1]; let size = std::cell::OnceCell::new();
            let ok = condition(self.rs.strs.get(q), &|t, par| if istarts(t, b"style(") {
                let a = fn_args(t); let (k, v) = a.split_at(a.findc(b':', 0).unwrap_or(a.len())); let Some((_, s)) = self.above(n, |s| name == 0 || s.cname == name) else { return false }; let mut o = vec![];
                match self.vars.find(self.rs, s.vars(), exact(k.trim_ascii())) { Some(x) => v.is_empty() || (self.vars.subst(self.rs, s.vars(), self.rs.strs.get(x), &mut o, 0) && o.trim_ascii() == v[1..].trim_ascii()), None => false }
            } else { par && size.get_or_init(|| self.above(n, |s| s.cont > 0 && (name == 0 || s.cname == name)).and_then(|(p, _)| self.wide.get(&p))).is_some_and(|w| media_feature(&Env { vw: w[0], vh: w[1], ..self.env }, t)) }, 0);
            if !ok { return false; } c = up;
        } true
    }
    /// Lo que valen `cqw` y `cqh` dentro de `n`.
    fn room(&self, n: Id, s: &Style) -> [f32; 2] { let mut q = self.env.cq; if s.cont > 0 { if let Some(w) = self.wide.get(&n) { q[0] = w[0]; if s.cont > 1 { q[1] = w[1]; } } } q }
    /// Deja en `ds` las declaraciones de esas reglas y las del atributo style, de menor a mayor prioridad.
    fn order(&mut self, k: usize, from: usize, to: usize, inl: Span) {
        let rs = self.rs; let inl = &rs.decls[inl.o as usize..(inl.o + inl.l) as usize]; self.ds.clear();
        for imp in [false, true] {
            let from = if imp { 0 } else { from };   // lo importante del navegador gana a todo, aunque ya se haya aplicado
            if imp { let l = &mut self.buf[k][from..to]; let flip = if rs.layers.is_empty() { 0 } else { 1023 << 52 } | if l.first().zip(l.last()).is_some_and(|(a, z)| a.0 >> 62 != z.0 >> 62) { 3 << 62 } else { 0 }; if flip != 0 { l.sort_unstable_by_key(|k| k.0 ^ flip); } }   // con !important mandan al revés
            let (mut at, mut lay) = (self.ds.len(), u64::MAX);
            for &(k, i) in &self.buf[k][from..to] { let r = &rs.rules[i as usize]; let was = self.ds.len(); if k >> 52 != lay { (at, lay) = (was, k >> 52); } self.ds.extend(rs.decls[r.d as usize..(r.d + r.n) as usize].iter().filter(|d| d.imp == imp)); if rs.undo { at = undo(rs, &mut self.ds, was, at); } }
            let was = self.ds.len(); self.ds.extend(inl.iter().filter(|d| d.imp == imp)); if rs.undo { undo(rs, &mut self.ds, was, was); }
        }
    }
    /// 1) variables, 2) tamaño de fuente (los em dependen de él), 3) el resto.
    fn run(&mut self, s: &mut Style, par: &Style) {
        let ds = std::mem::take(&mut self.ds);
        if ds.iter().any(|d| d.custom && self.vars.find(self.rs, s.vars(), d.prop) != Some(d.val)) {
            let mut vs: Vec<_> = ds.iter().filter(|d| d.custom).map(|d| (d.prop, d.val)).collect(); vs.sort_by_key(|v| v.0); let o = self.vars.names.len();
            for (i, v) in vs.iter().enumerate() { if vs.get(i + 1).is_none_or(|n| n.0 != v.0) { self.vars.names.push(v.0); self.vars.vals.push(v.1); } }
            self.vars.sets.push((s.i.vars, Span { o: o as u32, l: (self.vars.names.len() - o) as u32 })); (s.i.vars, s.own) = (self.vars.sets.len() as u32 - 1, true);
        }
        let mut tmp = vec![];
        for first in [true, false] { for d in &ds {
            if d.custom || is!(d.prop, "font-size" | "font" | "all" | "color-scheme") != first { continue; } let v = self.rs.strs.get(d.val); if self.rs.undo && v.len() < 13 && v.len() > 5 && ieq(&v[..6], b"revert") { if let Some(u) = &self.plain { apply_wide(&self.env, s, u, d.prop, b"inherit"); } continue; }
            if d.has_var { tmp.clear(); if !self.vars.subst(self.rs, s.vars(), v, &mut tmp, 0) || tmp.trim_ascii().is_empty() { continue; } apply(&self.env, &mut self.out.strs, s, par, d.prop, tmp.trim_ascii()); }
            else { apply(&self.env, &mut self.out.strs, s, par, d.prop, v); }
        } }
        self.ds = ds;
    }
    fn begin(&self, par: &Style) -> Style { Style { bw: [3. * self.env.s; 4], ..Style::inherit(par) } }
    fn share(&mut self, s: &Style) -> u32 {
        let mut h = 0u64; let mut mix = |v: u32| h = (h ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
        for v in [s.i.vars, s.i.color, s.i.font_px.to_bits(), s.i.line_h.to_bits(), s.i.weight as u32 | (s.i.family as u32) << 16, s.display as u32, s.bg, s.back[0].url.o, s.content.o, s.w.px.to_bits(), s.w.pct.to_bits(), s.h.px.to_bits(), s.max_w.px.to_bits(), s.bw[0].to_bits(), s.bw[2].to_bits(), s.bc[0], s.i.fill.c, s.i.stroke.c, s.mask.url.o, s.op.to_bits(), s.tr.o, s.shade[0].c, s.shade[0].blur.to_bits(), s.shade[0].x.to_bits()] { mix(v); }
        for l in s.m.iter().chain(&s.p).chain(&s.inset) { mix(l.px.to_bits()); }
        let v = self.pool.entry(h).or_default(); if let Some(&i) = v.iter().find(|&&i| self.out.v[i as usize] == *s) { return i; }
        self.out.glassy |= !s.glass.is_empty(); self.out.halo = self.out.halo.max(crate::veil::far(&self.env, self.out.strs.get(s.filt), s.i.font_px)).max(shade::far(&s.shade)).max(shade::far(&s.i.shade)).max(if s.rings() { s.ol[0] + s.ol[1] + 1. } else { 0. }); self.out.v.push(*s); v.push(self.out.v.len() as u32 - 1); self.out.v.len() as u32 - 1
    }
    fn pseudo(&mut self, n: Id, par: &Style, k: usize) -> u32 {
        let l = self.buf[k].len(); if l == 0 { return NONE; } self.order(k, 0, l, Span::default()); let mut s = self.begin(par); self.run(&mut s, par); settle(&mut s); self.mv.dress(&self.env, n, k, &mut s);
        if s.has_content && s.display != Display::None { self.share(&s) } else { NONE }
    }
    /// Lo que tapa la página detrás de algo que va por encima de todo.
    fn behind(&mut self, n: Id, par: &Style) -> u32 { let l = self.buf[6].len(); self.order(6, 0, l, Span::default()); let mut s = self.begin(par); self.run(&mut s, par); settle(&mut s); (s.pos, s.z) = (Pos::Fixed, Some(0)); if s.display != Display::None { s.display = Display::Block; } self.mv.dress(&self.env, n, 3, &mut s); self.share(&s) }
    /// Una pieza de un deslizador, si la página dice cómo es. límite: cambian de golpe, y de lo que las transforma solo cuenta lo que las mueve de través
    fn piece(&mut self, par: &Style, k: usize) -> u32 { let l = self.buf[k].len(); if l == 0 { return NONE; } self.order(k, 0, l, Span::default()); let mut s = self.begin(par); self.run(&mut s, par); settle(&mut s);
        let z = |l: Len| if l.set() { l.px } else { 16. * self.env.s }; if !s.tr.is_empty() { if let Some((dx, dy)) = moves::Fx::of(&self.env, &self.out.strs, &s, (z(s.w), z(s.h))).and_then(|f| f.slide()) { if s.pos != Pos::Relative { s.inset = [ZERO; 4]; s.pos = Pos::Relative; } for (i, d) in [(0, dy), (3, dx)] { let l = &mut s.inset[i]; *l = Len::px(d + if l.set() { l.px } else { 0. }); } } }
        (s.tr, s.anim, s.trans) = (NIL, NIL, NIL); self.share(&s)
    }
    /// Pasa a otro documento: el de la página o el que lleva dentro un marco con el estilo `s`.
    // límite: `vw` y `vh` solo son los del marco si mide un tamaño fijo, y las `@media` miran siempre la ventana
    fn enter(&mut self, doc: Id, s: &Style) { let rs = self.rs; self.doc = (doc, rs.on(doc)); if s.w.pct == 0. { self.env.vw = s.w.px; } if s.h.pct == 0. { self.env.vh = s.h.px; } self.env.rem = 16. * self.env.s; }
    /// Lo que lleva dentro un marco: no hereda nada de la página ni le tocan sus reglas.
    fn guest(&mut self, g: Id, s: &Style, depth: u32) {
        let d = self.d; let Some(h) = d.kids(g).find(|&c| is!(d.n[c].tag, "html")) else { return }; let was = (self.doc, self.env); self.enter(g, s);
        let mut r = Style::INITIAL; (r.i.font_px, r.i.family, r.i.visible, r.i.ghost) = (self.env.rem, font_family(b"serif"), s.i.visible, s.i.ghost); self.node(h, &r, &Bloom::default(), depth + 1);
        let at = |z: &Self, n: Id| Some(z.out.of[n as usize][0]).filter(|&i| i != NONE).map(|i| z.out.v[i as usize]); let body = d.kids(h).find(|&c| is!(d.n[c].tag, "body")).and_then(|b| at(self, b)); if let (Some(mut t), Some(b)) = (at(self, h), body) { if t.bg >> 24 == 0 && t.back[0].url == NIL && !t.back[0].grad { (t.bg, t.back) = (b.bg, b.back); self.out.of[h as usize][0] = self.share(&t); } }   // el fondo de <body> llena el marco
        (self.doc, self.env) = was;
    }
    fn node(&mut self, n: Id, par: &Style, bl: &Bloom, depth: u32) {
        let d = self.d; let mut s = self.begin(par); self.gather(n, bl); let (all, ua) = (self.buf[0].len(), self.buf[0].partition_point(|k| k.0 >> 62 == 0));
        let mut from = 0; if self.rs.undo || !d.no_attrs(n) { self.order(0, 0, ua, Span::default()); self.run(&mut s, par); hints(&self.env, d, &mut s, n); if d.n[n].fl & SVG != 0 { svg_attrs(&self.env, &mut self.out.strs, d, &mut s, par, n, |set, v, o| self.vars.subst(self.rs, (set, true), v, o, 0)); } from = ua; if self.rs.undo { self.plain = Some(s); } }   // atributos HTML: por encima del navegador, por debajo de la página
        let inl = self.inline.get(&n).copied().unwrap_or_default(); self.order(0, from, all, inl); self.run(&mut s, par); self.plain = None; settle(&mut s);
        // `width="1em"` de un dibujo va con su letra, que hasta ahora no se sabía
        if is!(d.n[n].tag, "svg") { for (k, o) in [(a!("width"), &mut s.w), (a!("height"), &mut s.h)] { let v = d.attr(n, k).trim_ascii(); if v.last().is_some_and(|c| c.is_ascii_alphabetic()) && num(v).is_some_and(|f| *o == Len::px(f * self.env.s)) { if let Some(l) = len_of(&self.env, v, s.i.font_px) { *o = l; } } } } if (n == d.html || (n == d.body && par.roll == 0)) && s.rolls()[1] { s.clip = false; }
        let guest = d.guest(n); if guest.is_some() { let px = |v: f32| Len::px(v * self.env.s); if s.w.k == 0 { s.w = px(300.); } if s.h.k == 0 { s.h = px(150.); } if s.display == Display::Inline { s.display = Display::InlineBlock; } (s.clip, s.roll) = (true, s.roll & !63 | 3 | 3 << 3); }
        let (inside, top) = (self.doc.0 != DOC, is!(d.n[n].tag, "html")); if inside { if s.pos == Pos::Fixed { s.pos = Pos::Absolute; } if top { if s.pos == Pos::Static { s.pos = Pos::Relative; } if s.min_h.k == 0 { s.min_h = Len::pct(1.); } } }   // límite: lo fijo dentro de un marco se va con él al desplazarlo
        let over = !d.tops.is_empty() && d.lifted(n); if over { if !matches!(s.pos, Pos::Absolute | Pos::Fixed) { s.pos = Pos::Absolute; } (s.flt, s.z) = (0, Some(0)); }
        self.mv.dress(&self.env, n, 0, &mut s); if drawn(d, n) { s.i.alpha = par.i.alpha * s.op; }
        let l = self.buf[3].len(); if l > 0 && !d.attr(n, a!("placeholder")).is_empty() { self.order(3, 0, l, Span::default()); let mut t = self.begin(&s); t.i.color = 0xFF75_7575; self.run(&mut t, &s); s.hint = crate::paint::fade(t.i.color, t.op).max(1); }
        if !self.hide.is_empty() && (d.classes(n).iter().any(|c| self.hide.binary_search(c).is_ok()) || self.hide.binary_search(&id_name(d.n[n].id)).is_ok()) { s.display = Display::None; }
        if depth > 450 { s.display = Display::None; }   // JavaScript puede anidar sin límite; la pila no
        if n == d.html || (inside && top) { self.env.rem = s.i.font_px; }
        let sh = self.share(&s); self.out.of[n as usize][0] = sh; if s.display == Display::None { return; }
        let ps = if crate::dial::is(d, n) { [self.piece(&s, 4), self.piece(&s, 5)] } else { [self.pseudo(n, &s, 1), self.pseudo(n, &s, 2)] }; self.out.of[n as usize] = [sh, ps[0], ps[1], if over { self.behind(n, &s) } else { NONE }];
        let mut b2 = *bl; b2.add(d.sort_of(n)); if d.n[n].id != 0 { b2.add(d.n[n].id); } for &c in d.classes(n) { b2.add(c); }
        let was = (self.env.cq, self.doc.1); self.env.cq = self.room(n, &s); if !d.shadows.is_empty() { let rs = self.rs; if let Some(t) = d.shadow(n).or_else(|| d.slotted(n).first().map(|&c| d.tree(c))) { self.doc.1 = rs.on(t); } } for c in d.flat(n) { if d.n[c].tag != 0 { self.node(c, &s, &b2, depth + 1); } else { self.out.of[c as usize][0] = sh; } } (self.env.cq, self.doc.1) = was; if let Some(g) = guest { self.guest(g, &s, depth); }
    }
}
/// ¿Es una pieza de un dibujo SVG, sin caja propia?
pub fn drawn(d: &Dom, n: Id) -> bool { let p = d.n[n].parent; p != NONE && d.n[p].fl & SVG != 0 }
/// ¿Ocupan lo mismo? Si solo cambia lo que se ve, no hay que recolocar nada.
fn same_place(a: &Style, b: &Style) -> bool {
    let mut t = *b; let (i, j) = (&mut t.i, &a.i); (i.vars, i.color, i.fill, i.stroke, i.stroke_w, i.fill_a, i.stroke_a) = (j.vars, j.color, j.fill, j.stroke, j.stroke_w, j.fill_a, j.stroke_a); (i.accent, i.shade) = (j.accent, j.shade); (i.alpha, i.visible, i.deco, i.cursor, i.ghost, i.nosel, i.lit) = (j.alpha, j.visible, j.deco, j.cursor, j.ghost, j.nosel, j.lit);
    (t.bc, t.radius, t.bg, t.back, t.btext, t.mask, t.shade) = (a.bc, a.radius, a.bg, a.back, a.btext, a.mask, a.shade); (t.snip, t.filt, t.glass, t.blend, t.crop) = (a.snip, a.filt, a.glass, a.blend, a.crop); (t.ol, t.oc, t.os) = (a.ol, a.oc, a.os); (t.op, t.tr, t.orig, t.anim, t.trans) = (a.op, a.tr, a.orig, a.anim, a.trans); t == *a && a.decorated() == b.decorated()
}
/// Vuelve a calcular unos pocos elementos y lo que cuelga de ellos. Devuelve lo que tenía cada uno; nada, si hay que calcularlo todo.
pub fn redo(d: &Dom, hide: &[Atom], base: &str, env: Env, memo: &mut Parsed, webs: &Webs, sty: &mut Styles, mv: &mut Moves, roots: &[Id]) -> Option<Map<Id, Four>> {
    if memo.size == 0 || roots.iter().any(|&r| { let p = d.n[r].parent; r == d.html || p == NONE || (p != DOC && is!(d.n[p].tag, "#document")) }) { return None; } if sty.of.len() < d.n.0.len() { sty.of.resize(d.n.0.len(), [NONE; 4]); } let mut was = Map::default(); let mut l = roots.to_vec(); while let Some(n) = l.pop() { if was.contains_key(&n) { continue; } was.insert(n, std::mem::replace(&mut sty.of[n as usize], [NONE; 4])); l.extend(d.kids(n)); if let Some(g) = d.guest(n) { l.extend(d.kids(g)); } if !d.shadows.is_empty() { if let Some(s) = d.shadow(n) { l.extend(d.kids(s)); } l.extend(d.slotted(n)); } }
    let first = Env { rem: 16. * env.s, ..env }; let nd = memo.rs.decls.len(); let inline = memo.inline(d, was.keys().copied(), &first, base); let mut out = std::mem::take(sty); let vars = std::mem::take(&mut out.vars); memo.rs.seen.set(0); webs.enter(true);
    let page = Env { rem: out.rem, ..env }; let mut cs = Cascade { wide: &memo.wide, doc: (DOC, memo.rs.on(DOC)), mv, rs: &memo.rs, d, hide, env: page, inline, out, pool: Map::default(), vars, buf: Default::default(), ds: vec![], plain: None };
    for &r in roots { let up = d.over(r); if up == NONE || was.contains_key(&up) { continue; }
        (cs.doc, cs.env) = ((DOC, cs.rs.on(DOC)), page); let t = d.top(r); if let Some(h) = d.host(t) { let i = cs.out.of[h as usize][0]; if i == NONE { continue; } let s = cs.out.v[i as usize]; cs.enter(t, &s); if let Some(i) = d.kids(t).find(|&c| is!(d.n[c].tag, "html")).map(|c| cs.out.of[c as usize][0]).filter(|&i| i != NONE) { cs.env.rem = cs.out.v[i as usize].i.font_px; } } cs.doc.1 = cs.rs.on(d.tree(r));
        if d.n[r].tag == 0 { cs.out.of[r as usize] = [cs.out.of[up as usize][0], NONE, NONE, NONE]; continue; } let mut bl = Bloom::default(); let mut deep = 0; for p in d.way(r).skip(1).filter(|&p| p != DOC) { deep += 1; bl.add(d.sort_of(p)); if d.n[p].id != 0 { bl.add(d.n[p].id); } for &c in d.classes(p) { bl.add(c); } } let p = cs.out.of[up as usize][0]; if p == NONE { continue; } let par = cs.out.v[p as usize]; if par.display != Display::None { let l: Vec<Id> = d.way(r).skip(1).filter(|&p| p != DOC).collect(); for p in l.into_iter().rev() { if let Some(s) = cs.out.v.get(cs.out.of[p as usize][0] as usize) { cs.env.cq = cs.room(p, s); } } cs.node(r, &par, &bl, deep); } }
    let mut out = cs.out; out.vars = cs.vars; webs.enter(false); memo.rs.decls.truncate(nd); out.strs.seal(); *sty = out; Some(was)
}
/// ¿Basta con repintar lo que se ha vuelto a calcular?
pub fn same(sty: &Styles, was: &Map<Id, Four>) -> bool { was.iter().all(|(&n, o)| o.iter().zip(&sty.of[n as usize]).all(|(&a, &b)| a == b || (a != NONE && b != NONE && same_place(&sty.v[a as usize], &sty.v[b as usize])))) }
/// Reglas ya analizadas, para no repetirlo cada vez que JavaScript toca la página.
#[derive(Default)]
pub struct Parsed { rs: Rules, names: Map<Atom, ()>, lost: Map<Atom, ()>, pub key: u64, size: usize, /** lo que medían por dentro los contenedores la última vez que se colocó la página */ pub wide: Map<Id, [f32; 2]>, /** alguna regla mira el atributo `style` */ pub styled: bool }
impl Parsed {
    /// ¿Sale un nombre que hasta ahora no tenía la página y que alguna regla descartada nombra? Entonces hay que volver a leer las hojas.
    fn novel(&mut self, d: &Dom, n: Id) -> bool { let l = [d.sort_of(n), d.n[n].id]; let l = || l.iter().chain(d.classes(n)); if l().any(|a| self.lost.contains_key(a) && !self.names.contains_key(a)) { return true; } for &a in l() { self.names.insert(a, ()); } false }
    /// Han entrado o salido esos nodos en `par`, entre `prev` y `next`: apunta a quién le puede cambiar el estilo. Si no se sabe, dice que no.
    pub fn moved(&mut self, d: &Dom, par: Id, l: &[Id], prev: Id, next: Id, o: &mut Vec<Id>) -> bool {
        let t = self.rs.ties; if self.size == 0 || is!(d.n[par].tag, "#document") || par == DOC || t & ODD != 0 { return false; } for &m in l { for n in std::iter::once(m).chain(d.every(m)) { if d.n[n].tag != 0 && self.novel(d, n) { return false; } } } let rs = &self.rs;
        if l.iter().any(|&m| d.n[m].tag != 0) {
            if t & BACK != 0 || (t & LAST_T != 0 && l.len() > 50) { rs.after(d, d.n[par].first, o); } else {
                if t & AHEAD != 0 { rs.after(d, next, o); } let back = |tag: Atom| { let mut p = prev; while p != NONE && (d.n[p].tag == 0 || (tag != 0 && d.n[p].tag != tag)) { p = d.n[p].prev; } p };
                if t & LAST != 0 { let p = back(0); if p != NONE { rs.mark(d, p, o); } } if t & LAST_T != 0 { for &m in l { let p = back(d.n[m].tag); if p != NONE { rs.mark(d, p, o); } } }
            }
        }
        if t & EMPTY != 0 && d.kids(par).take(l.len() + 1).count() <= l.len() { rs.mark(d, par, o); } rs.seen_by(d, par, l, &[], o); true
    }
    /// Ha cambiado un atributo; `names`: su nombre y las clases o identificadores que ha ganado o perdido.
    pub fn changed(&mut self, d: &Dom, n: Id, names: &[Atom], o: &mut Vec<Id>) -> bool {
        let par = d.n[n].parent; if self.size == 0 || par == DOC || par == NONE || is!(d.n[par].tag, "#document") || self.rs.ties & ODD != 0 || self.novel(d, n) { return false; } self.rs.mark(d, n, o); self.rs.seen_by(d, par, &[], names, o); true
    }
    /// Los fotogramas que se llaman así.
    pub fn frames(&self, name: Atom) -> Option<Rc<Frames>> { let mut k = self.rs.keys.borrow_mut(); let (t, f) = k.get_mut(&name)?; Some(f.get_or_insert_with(|| Rc::new(frames(self.rs.strs.get(*t)))).clone()) }
    /// ¿Hay algo que dependa de lo que mide un contenedor?
    pub fn boxed(&self) -> bool { !self.rs.conts.is_empty() || self.rs.cq }
    /// ¿Mira alguna regla ese estado?
    /// ¿Le importa a alguna hoja si los campos están bien rellenados?
    pub fn picky(&self) -> bool { self.rs.simples.iter().any(|s| s.k == K::State && matches!(s.op, b'i' | b'I' | b'v' | b'V')) }
    pub fn minds(&self, op: u8) -> bool { self.rs.simples.iter().any(|s| s.k == K::State && s.op == op) }
    /// ¿Hay algo que cambie con el ratón o con el foco?
    pub fn alive(&self) -> bool { !self.rs.hot.is_empty() }
    /// Lo que hay que volver a mirar cuando el ratón (0), la pulsación (1) o el foco (2) pasa de un elemento a otro.
    pub fn touched(&self, d: &Dom, k: usize, was: Id, now: Id) -> Vec<Id> {
        let hot: Vec<_> = self.rs.hot.values().filter(|h| h.2 >> k & 1 != 0).collect(); if hot.is_empty() { return vec![]; } let way = |n: Id| -> Vec<Id> { if n == NONE { vec![] } else { d.way(n).filter(|&p| p != DOC && d.n[p].tag != 0).collect() } }; let (a, b) = (way(was), way(now)); let mut l: Vec<Id> = vec![];
        for &n in a.iter().filter(|n| !b.contains(n)).chain(b.iter().filter(|n| !a.contains(n))).chain([was, now].iter().filter(|n| k == 2 && (a.contains(n) || b.contains(n)))) { if let Some(far) = hot.iter().filter(|h| self.rs.might(d, &h.0, n)).map(|h| h.1).max() { let r = match far { 0 => n, 1 => { let p = d.n[n].parent; if p == NONE { p } else { d.owner(p).unwrap_or(p) } } _ => d.html }; l.push(if r == DOC || r == NONE { d.html } else { r }); } }
        l.sort_unstable(); l.dedup(); let all = l.clone(); l.retain(|&n| !d.way(n).skip(1).any(|p| all.contains(&p))); l
    }
    /// Las declaraciones de los atributos `style`; quien las pide las quita después.
    fn inline(&mut self, d: &Dom, l: impl Iterator<Item = Id>, env: &Env, base: &str) -> Map<u32, Span> {
        let Parsed { rs, names, lost, .. } = self; let mut o = Map::default(); for n in l { let t = d.attr(n, a!("style")); if t.is_empty() { continue; } let mut sp = SheetParser { rs, c: env, names, lost, origin: 2, doc: 0, base: home(d, n, base), depth: 0 }; let (mut ds, mut p) = (vec![], 0); while p < t.len() { let e = scan_to(t, p, b";"); sp.decl(t.cut(p, e), &mut ds); p = e + 1; } o.insert(n, Span { o: rs.decls.len() as u32, l: ds.len() as u32 }); rs.decls.extend(ds); } o
    }
    pub fn bytes(&self) -> usize { let r = &self.rs; r.strs.buf.capacity() * 2 + r.simples.capacity() * size_of::<Simple>() + r.comps.capacity() * size_of::<Comp>() + r.decls.capacity() * size_of::<Decl>() + r.rules.capacity() * size_of::<Rule>() + (self.names.capacity() + self.lost.capacity()) * 10 }
}
/// Las hojas que cuentan, qué números tiene cada árbol (el de la página, el de un marco o el de una sombra) y una huella de todo lo que decide qué reglas hay.
/// Las que dicen lo mismo en árboles distintos son una sola: cien botones con su sombra leen su hoja una vez.
fn plan(d: &Dom, sheets: &[Sheet], injected: &[u8], env: &Env) -> (Vec<usize>, Map<Id, Vec<u64>>, u64) {
    fn mix(h: &mut u64, v: u64) { *h = (*h ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23); } fn hash(h: &mut u64, t: &[u8]) { mix(h, t.len() as u64); for c in t.chunks(8) { let mut b = [0; 8]; b[..c.len()].copy_from_slice(c); mix(h, u64::from_le_bytes(b)); } }
    let mut key = 0; for v in [env.s, env.vw, env.vh] { mix(&mut key, v.to_bits() as u64); } mix(&mut key, env.paper as u64 | (DARK.load(Relaxed) as u64) << 1); hash(&mut key, injected);
    let (mut l, mut ids, mut seen, mut has): (Vec<usize>, Map<(u64, u32), usize>, Map<(Id, u64), u32>, Map<Id, Vec<u64>>) = Default::default(); let mut put = |t: Id, k: usize| { let v = has.entry(t).or_default(); if v.len() <= k / 64 { v.resize(k / 64 + 1, 0); } v[k / 64] |= 1 << (k % 64); };
    for (i, s) in sheets.iter().enumerate().filter(|s| s.1.ready && media_matches(env, &s.1.media)) {
        let mut h = 0; for t in [&s.media[..], if s.url.is_empty() { home(d, s.node, "") } else { &s.url }.as_bytes(), &s.text] { hash(&mut h, t); } let own = [if (s.node as usize) < d.n.0.len() { d.tree(s.node) } else { DOC }];
        for &t in if s.of.is_empty() { &own[..] } else { &s.of } { let n = seen.entry((t, h)).or_insert(0); *n += 1; if l.len() > 60000 { break; } let k = *ids.entry((h, *n)).or_insert_with(|| { mix(&mut key, h); l.push(i); l.len() }); put(t, k); }
    } put(DOC, l.len() + 1); (l, has, key)
}
/// Desde dónde cuentan las direcciones de lo escrito en el elemento `n`.
fn home<'a>(d: &'a Dom, n: Id, base: &'a str) -> &'a str { if (n as usize) < d.n.0.len() { d.site_of(n).map_or(base, |s| &s.base) } else { base } }
/// `hide`: clases e identificadores que oculta el bloqueador, ordenados.
pub fn compute(d: &Dom, sheets: &[Sheet], injected: &[u8], hide: &[Atom], base: &str, env: Env, memo: &mut Parsed, webs: &mut Webs, mv: &mut Moves) -> Styles {
    let env = Env { rem: 16. * env.s, ..env }; let (l, has, key) = plan(d, sheets, injected, &env); let mut fresh = memo.key != key || memo.size == 0 || memo.rs.strs.buf.len() > memo.size * 2 + 65536; if fresh { *memo = Parsed { key, wide: std::mem::take(&mut memo.wide), ..Default::default() }; }
    for n in d.page() { for &a in [d.sort_of(n), d.n[n].id].iter().chain(d.classes(n)) { if memo.names.insert(a, ()).is_none() && !fresh && memo.lost.contains_key(&a) { fresh = true; memo.rs = Rules::default(); } } }
    if fresh {
        let Parsed { rs, names, lost, size, .. } = memo; lost.clear(); SheetParser { rs, c: &env, names, lost, origin: 0, doc: 0, base: "", depth: 0 }.sheet(include_bytes!("datos/navegador.css"));
        for (k, &i) in l.iter().enumerate() { let sh = &sheets[i]; SheetParser { rs, c: &env, names, lost, origin: 1, doc: k as u16 + 1, base: if sh.url.is_empty() { home(d, sh.node, base) } else { &sh.url }, depth: 0 }.sheet(&sh.text); }
        if !injected.is_empty() { SheetParser { rs, c: &env, names, lost, origin: 1, doc: l.len() as u16 + 1, base, depth: 0 }.sheet(injected); } *size = rs.strs.buf.len().max(1); memo.styled = memo.rs.simples.iter().any(|s| s.k == K::Attr && is!(s.a, "style"));
    }
    memo.rs.scopes = has; if fresh { webs.declare(&memo.rs.faces); } webs.enter(true); memo.rs.seen.set(0); let ndecls = memo.rs.decls.len(); let inline = memo.inline(d, d.page(), &env, base); let rs = &memo.rs;
    let mut root = Style::INITIAL; root.i.font_px = env.rem; root.i.family = font_family(b"serif"); root.i.dark = 2; if DARK.load(Relaxed) && !env.paper && d.all(d.head).any(|n| is!(d.n[n].tag, "meta") && ieq(d.attr(n, a!("name")), b"color-scheme") && d.attr(n, a!("content")).ifind(b"dark", 0).is_some()) { root.i.dark = 1; root.i.color = 0xFFFF_FFFF; }
    let mut cs = Cascade { wide: &memo.wide, doc: (DOC, rs.on(DOC)), mv, rs, d, hide, env, inline, out: Styles { of: vec![[NONE; 4]; d.n.0.len()], ..Default::default() }, pool: Map::default(), vars: Vars::default(), buf: Default::default(), ds: vec![], plain: None };
    cs.node(d.html, &root, &Bloom::default(), 0); let mut out = cs.out; out.vars = cs.vars; out.rem = cs.env.rem; out.strs.seal(); out.v.shrink_to_fit(); out.first = out.weight(); memo.rs.decls.truncate(ndecls); webs.enter(false); out
}
