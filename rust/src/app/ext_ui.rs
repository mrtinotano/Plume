//! Lo que se ve de las extensiones: su botón en la barra y la ventanita que abre.
use super::*;
use super::ext_api::{Addr, BACK, Note};
use super::split::spot_info;
use crate::css;
use crate::ext::{J, json, pattern, quote};
use std::collections::BTreeMap;

/// Número de pestaña de la ventanita cuando no es la página de delante.
pub(super) const POP: usize = BACK * 2;
/// Ventanita abierta: de quién es, su página, dónde está en la vista y el borde derecho al que se arrima.
pub(super) struct Pop { pub host: String, pub tab: Tab, x: i32, y: i32, pub w: i32, pub h: i32, edge: i32, strip: Option<Canvas>, /** lo último que ha dibujado, si vive en otro proceso */ pub pic: Option<Rc<super::split::Pane>> }
/// Lo que las extensiones han cambiado de su botón: (cuál, pestaña o 0, qué) y su valor.
#[derive(Default)] pub(super) struct Looks { m: BTreeMap<(String, u32, String), String>, icons: BTreeMap<String, crate::page::Image>, /** cuántos botones se veían */ shown: usize }
impl Looks {
    pub fn get(&self, host: &str, tab: u32, k: &str) -> Option<&String> { [tab, 0].iter().find_map(|&t| self.m.get(&(host.to_string(), t, k.to_string()))) }
    pub fn set(&mut self, host: &str, tab: u32, k: &str, v: Option<&String>) { let k = (host.to_string(), tab, k.to_string()); match v { Some(v) => { self.m.insert(k, v.clone()); } None => { self.m.remove(&k); } } }
    /// Lo de una pestaña no pasa de una página a otra.
    pub fn leave(&mut self, tab: u32) { if tab > 0 && !self.m.is_empty() { self.m.retain(|k, _| k.1 != tab); } }
    pub fn forget(&mut self, host: &str) { self.m.retain(|k, _| k.0 != host); self.icons.retain(|k, _| !k.starts_with(host)); }
}

/// Qué hace cada línea de un menú: nada, la entrada de una extensión (cuál y su número) o abrir una dirección.
#[derive(Clone)] pub(super) enum Pick { None, Print, /** guardar esa dirección, que estaba en esa página */ Save(String, String), Item(Rc<Extension>, String), Open(String), Copy(String), /** lo mismo que con esa tecla */ Do(Key), /** lo mismo que con Ctrl y esa letra, donde se está escribiendo */ Hand(char), /** una página del propio navegador */ Own(String), /** en esta misma pestaña */ Go(String), /** lo mismo que con Ctrl y esa tecla */ Ctrl(Key), Tab(super::prefs::Tabby) }
/// Menú a la vista: qué hace cada línea, lo que se sabe del sitio donde se ha pulsado y en qué pestaña.
pub(super) struct Shown { l: Vec<Pick>, info: String, tab: u32 }
/// Aviso de una extensión, o pregunta suya a la persona (`ask`: quién espera, su número y qué permisos). `born`: desde cuándo se ve.
#[derive(Default)] pub(super) struct Card { pub host: String, pub id: String, pub title: String, pub text: String, pub icon: String, pub buttons: Vec<String>, pub stay: bool, pub born: Option<Instant>, pub ask: Option<(Addr, u32, Vec<String>)>, /** es de esa descarga, no de una extensión */ pub job: u32, /** pregunta si se guarda esa contraseña: sitio, usuario y cuál */ pub login: Option<(String, String, String)>, /** es de una web */ pub bell: Option<super::bell::Bell>, /** es la de la versión nueva */ pub news: bool }
/// Parte de un aviso en la que se ha pulsado.
#[derive(Clone, Copy, PartialEq, Debug)] pub(super) enum Hit { Body, Close, Button(usize) }
/// Lo que dura un aviso a la vista.
const SHOWN: Duration = Duration::from_secs(7);
/// Parte un texto en líneas que caben en `w`, como mucho `max`.
pub(super) fn wrap(f: &Font, s: &str, w: f32, max: usize) -> Vec<String> { let mut o = vec![String::new()]; for l in s.lines().take(max) { if !o[o.len() - 1].is_empty() { o.push(String::new()); } for x in l.split_whitespace() { let last = o.last_mut().unwrap(); let t = if last.is_empty() { x.to_string() } else { format!("{last} {x}") }; if last.is_empty() || f.width(&t) <= w { *last = t; } else { o.push(x.into()); } } } o.truncate(max); o }
fn line(text: &str, depth: usize) -> Item { Item { text: text.into(), depth, ..Default::default() } }

/// Le da a una página el tamaño que pide su contenido: lo de ancho que necesite y, con eso, lo de alto.
pub(super) fn natural(p: &mut Page, s: f32, (min, mw, mh): (i32, i32, i32)) -> Option<(i32, i32)> {
    let go = |p: &mut Page, w: i32, h: i32| { p.env = Env { s, vw: w as f32, vh: h as f32, rem: 0., paper: false, cq: [0.; 2] }; p.style_dirty = true; p.update(); };
    catch_unwind(AssertUnwindSafe(|| { go(p, mw, 1); let w = (p.natural().ceil() as i32).clamp(min, mw); go(p, w, 1); let h = (p.lay.h.ceil() as i32).clamp(min, mh); go(p, w, h); (w, h) })).ok()
}

impl App {
    // ---------- botones ----------
    /// Extensiones encendidas con botón a la vista en esta pestaña, hasta donde caben.
    pub(super) fn ext_btns(&self) -> Vec<Rc<Extension>> {
        let id = self.tabs.get(self.cur).map_or(0, |t| t.id); let max = ((self.win_w - self.p(420.)) / self.p(32.).max(1)).clamp(0, 8) as usize;
        self.guard.exts.list.iter().filter(|e| e.on && e.button > 0 && (e.button == 1 || self.hub.looks.get(&e.host, id, "on").is_some_and(|v| v == "true"))).take(max).cloned().collect()
    }
    /// Lo que ocupan en la barra.
    pub(super) fn btns_w(&self) -> i32 { self.ext_btns().len() as i32 * self.p(32.) }
    pub(super) fn btn_title(&self, e: &Extension, tab: u32) -> String { self.hub.looks.get(&e.host, tab, "title").unwrap_or(&e.name).clone() }
    /// Botón que hay en esa posición de la barra, y su borde derecho.
    pub(super) fn btn_at(&self, x: i32) -> Option<(Rc<Extension>, i32)> { let l = self.ext_btns(); let w = self.p(32.); let k = x - (self.bar_w() - self.p(94.) - l.len() as i32 * w); if k < 0 { return None; } let k = (k / w) as usize; Some((l.get(k)?.clone(), self.bar_w() - self.p(94.) - (l.len() - k - 1) as i32 * w)) }
    pub(super) fn paint_btns(&mut self, c: &mut Canvas) {
        let l = self.ext_btns(); if l.len() != self.hub.looks.shown { self.hub.looks.shown = l.len(); self.cmd(Cmd::Bar); } let mut looks = std::mem::take(&mut self.hub.looks); let id = self.tabs.get(self.cur).map_or(0, |t| t.id); let p = |v: f32| self.p(v) as f32; let (top, n) = (self.tab_h() as f32 + p(12.), l.len() as f32); let f = font_at(font_family(b"system-ui"), self.p(10.), 700, false);
        for (k, e) in l.iter().enumerate() {
            let x = self.bar_w() as f32 - p(94.) - (n - k as f32) * p(32.) + p(7.); let get = |s: &str| looks.get(&e.host, id, s).cloned(); let (icon, text, off) = (get("icon").unwrap_or(e.icon.clone()), get("text").unwrap_or_default(), e.button == 1 && get("on").is_some_and(|v| v == "false")); let tint = |k: &str, d: u32| looks.get(&e.host, id, k).and_then(|v| css::color(v.as_bytes())).unwrap_or(d); let (bg, ink) = (tint("color", 0xFF0B_57D0), tint("ink", 0xFFFF_FFFF));
            let key = format!("{}/{icon}", e.host); if looks.icons.len() > 32 && !looks.icons.contains_key(&key) { looks.icons.clear(); } let im = looks.icons.entry(key).or_insert_with(|| { let mut i = crate::page::Image::default(); i.open(e.read(&icon).unwrap_or_default()); i });
            if im.failed() || im.at(p(18.) as i32, p(18.) as i32).is_none() { c.rrect(x, top, p(18.), p(18.), &[p(4.); 4], if off { C_OFF } else { C_ON }, None); let s: String = e.name.chars().next().into_iter().flat_map(char::to_uppercase).collect(); c.text(&f, x + (p(18.) - f.width(&s)) / 2., top + (p(18.) - (f.asc + f.desc) as f32) / 2., &s, C_BG, 0.); } else { c.image(im, x, top, p(18.), p(18.), if off { 0.35 } else { 1. }, None); }   // sin icono, su inicial
            if !text.is_empty() { let s: String = text.chars().take(4).collect(); let (w, h) = ((f.width(&s) + p(5.)).max(p(12.)), p(12.)); let l = (x + p(22.) - w).max(x - p(6.)); c.rrect(l, top + p(9.), w, h, &[p(3.); 4], bg | 0xFF00_0000, None); c.text(&f, l + (w - f.width(&s)) / 2., top + p(9.) + (h - (f.asc + f.desc) as f32) / 2., &s, ink | 0xFF00_0000, 0.); }
        }
        self.hub.looks = looks;
    }
    /// La persona pulsa el botón: su ventanita, si tiene, o un aviso.
    pub(super) fn ext_press(&mut self, e: &Rc<Extension>, edge: i32) {
        let t = &self.tabs[self.cur]; let id = t.id; if self.hub.looks.get(&e.host, id, "on").is_some_and(|v| v == "false") { return; } self.acted = Some(Instant::now()); self.ext_lend(e); let page = self.hub.looks.get(&e.host, id, "popup").unwrap_or(&e.popup).clone();
        if page.is_empty() { let a = format!("[{}]", self.tab_json(self.cur, e)); self.send(&e.host, Note::new("action.onClicked", a), |_| true); } else { self.open_pop(e, &page, edge); }
    }

    // ---------- ventanita ----------
    // Mientras se trabaja con ella ocupa el sitio de la pestaña de delante: así vale para ella todo lo que ya hay para las páginas.
    pub(super) fn enter_pop(&mut self) -> bool { if self.under.is_some() { return false; } let Some(p) = &mut self.hub.pop else { return false }; let t = std::mem::take(&mut p.tab); self.under = Some((self.cur, self.vw, self.vh, self.zoom)); (self.vw, self.vh, self.zoom) = (p.w, p.h, 1.); self.cur = self.tabs.len(); self.tabs.push(t); true }
    /// Dice si estaba dentro.
    pub(super) fn leave_pop(&mut self) -> bool { let Some((c, w, h, z)) = self.under.take() else { return false }; let t = self.tabs.pop(); if let (Some(p), Some(t)) = (&mut self.hub.pop, t) { p.tab = t; p.w = self.vw; p.h = self.vh; } (self.cur, self.vw, self.vh, self.zoom) = (c, w, h, z); true }
    pub(super) fn in_pop<T>(&mut self, f: impl FnOnce(&mut App) -> T) -> Option<T> { if self.under.is_some() { return Some(f(self)); } if !self.enter_pop() { return None; } let r = f(self); self.leave_pop(); Some(r) }
    /// ¿Está abierta y lo que se hace ahora es con lo de detrás?
    pub(super) fn behind(&self) -> bool { self.hub.pop.is_some() && self.under.is_none() }
    fn open_pop(&mut self, e: &Extension, page: &str, edge: i32) {
        self.close_pop(); self.end_edit(); let id = self.next_id; self.next_id += 1; let (w, h) = (self.p(200.), self.p(60.)); self.hub.pop = Some(Pop { host: e.host.clone(), tab: Tab { id, ..Default::default() }, x: 0, y: self.p(4.), w, h, edge, strip: None, pic: None }); self.split.kids.over = 0;
        self.set_pop(); self.in_pop(|a| a.navigate(a.cur, &e.url(page), vec![], true)); self.cmd(Cmd::View); self.cmd(Cmd::FocusView);
    }
    pub fn close_pop(&mut self) { if self.hub.pop.is_none() { return; } self.in_pop(App::end_edit); self.leave_pop(); self.hub.pop = None; self.hover.clear(); self.cmd(Cmd::View); }
    pub(super) fn set_pop(&mut self) { let (m, vw) = (self.p(4.), self.vw); if let Some(p) = &mut self.hub.pop { p.x = (p.edge - p.w).min(vw - p.w - m).max(m); } }
    /// El punto, dentro de la ventanita.
    pub(super) fn pop_at(&self, x: i32, y: i32) -> Option<(i32, i32)> { let p = self.hub.pop.as_ref()?; let (x, y) = (x - p.x, y - p.y); (x >= 0 && y >= 0 && x < p.w && y < p.h).then_some((x, y)) }
    pub(super) fn pop_off(&self) -> (i32, i32) { self.hub.pop.as_ref().map_or((0, 0), |p| (p.x, p.y)) }
    /// Si su contenido ha cambiado, le da el tamaño que pide, hasta 800 × 600 como en los demás navegadores.
    // límite: tres maquetaciones por cambio; son páginas pequeñas
    pub(super) fn fit_pop(&mut self) {
        if !self.behind() { return; } let lim = self.pop_max();
        self.in_pop(|a| {
            let s = a.dpi; let Some(p) = a.tabs[a.cur].page.as_mut().filter(|p| p.dirty() || p.env.s != s) else { return }; if let Some(r) = natural(p, s, lim) { (a.vw, a.vh) = r; } a.ensure();
        }); self.set_pop();
    }
    /// Lo menos que puede medir, y lo más de ancho y de alto.
    pub(super) fn pop_max(&self) -> (i32, i32, i32) { let m = self.p(25.); (m, self.p(800.).min(self.vw - self.p(8.)).max(m), self.p(600.).min(self.vh - self.p(8.)).max(m)) }
    /// Pinta su parte de una franja de la vista que empieza en `y`.
    pub(super) fn paint_pop(&mut self, c: &mut Canvas, y: i32, sh: i32) {
        let apart = self.split.on(); let Some(p) = &mut self.hub.pop else { return }; let (x0, y0, w, h) = (p.x, p.y, p.w, p.h); if y + sh < y0 || y > y0 + h || (apart && p.pic.is_none() && p.tab.page.is_none()) { return; } let mut s = p.strip.take().filter(|s| s.w == w && s.h == sh).or_else(|| Canvas::new(w, sh)); c.no_clip(); let f = |v: i32| v as f32; c.fill(f(x0 - 1), f(y0 - 1 - y), f(x0 + w + 1), f(y0 + h + 1 - y), C_OFF); c.fill(f(x0), f(y0 - y), f(x0 + w), f(y0 + h - y), 0xFFFF_FFFF);
        if let Some(i) = &p.pic { let n = w.min(c.w - x0).max(0) as usize; for j in y.max(y0)..(y + sh).min(y0 + h) { let b = ((j - y) * c.w + x0) as usize; i.row(0, j - y0, &mut c.px[b..b + n]); } p.strip = s; return; }
        if let Some(s) = &mut s { let ok = self.in_pop(|a| { let t = &mut a.tabs[a.cur]; let Some(p) = &mut t.page else { return false }; catch_unwind(AssertUnwindSafe(|| paint_page(p, s, t.sx, t.sy, (y - y0) as f32))).is_ok() }) == Some(true);
            if ok { let cw = c.w; for j in y.max(y0)..(y + sh).min(y0 + h) { let (a, b) = (((j - y) * w) as usize, ((j - y) * cw + x0) as usize); let n = w.min(cw - x0).max(0) as usize; c.px[b..b + n].copy_from_slice(&s.px[a..a + n]); } } }
        if let Some(p) = &mut self.hub.pop { p.strip = s; }
    }
    pub(super) fn ext_look(&mut self, e: &Rc<Extension>, op: &str, l: &[String]) -> Result<Option<String>, String> {
        if e.button == 0 { return Err("The extension has no button in its manifest.".into()); } let arg = |k: usize| l.get(k).map_or("", |s| &s[..]); let done = || Ok(Some(String::new())); let id = if arg(1).is_empty() { 0 } else { self.tabs.iter().find(|t| t.id.to_string() == arg(1)).ok_or(format!("No tab with id: {}.", arg(1)))?.id };
        match op {
            "looked" => Ok(Some(self.hub.looks.get(&e.host, id, arg(0)).map_or(String::new(), |s| quote(s)))),
            "look" => { if !matches!(arg(0), "title" | "text" | "color" | "ink" | "popup" | "icon" | "on") || arg(2).len() > 4096 { return Err("Invalid value.".into()); } self.hub.looks.set(&e.host, id, arg(0), l.get(2)); self.cmd(Cmd::Chrome); done() }
            _ => { if self.hidden || self.hub.pop.is_some() { return Err("Could not open the popup.".into()); } let page = self.hub.looks.get(&e.host, self.tabs[self.cur].id, "popup").unwrap_or(&e.popup).clone(); if page.is_empty() { return Err("The extension has no popup.".into()); } let l = self.ext_btns(); let k = l.iter().position(|x| x.host == e.host).unwrap_or(l.len()); let edge = self.bar_w() - self.p(94.) - (l.len() as i32 - k as i32 - 1).max(0) * self.p(32.); self.open_pop(e, &page, edge); done() }
        }
    }

    // ---------- menú contextual ----------
    fn items_of(&mut self, e: &Extension) -> &mut super::ext_api::Area { let disk = !e.back.as_ref().is_some_and(|b| b.always); self.kept("menus", e, disk) }
    /// Las entradas de una extensión que valen para lo que se ha pulsado, en orden y con su sitio en el árbol. `at`: clases de sitio; `to`: dirección del enlace o la imagen.
    fn ext_lines(&mut self, e: &Rc<Extension>, at: &[&str], page: &str, to: &[String]) -> Vec<(Item, Pick)> {
        let fits = |j: &J, l: &[&str]| { let l: Vec<_> = l.iter().filter_map(|u| net::parse(u.as_bytes())).collect(); let v = j.texts(); v.is_empty() || v.iter().any(|p| l.iter().any(|u| pattern(p, u))) }; let to: Vec<&str> = to.iter().map(|s| &s[..]).collect();
        let mut l: Vec<(f64, String, J)> = self.items_of(e).map.iter().filter_map(|(k, v)| { let j = json(v.as_bytes())?; let n = if let J::Num(n) = j.get("n") { *n } else { 0. }; let c = j.get("contexts").texts(); (!j.get("visible").is(false) && at.iter().any(|a| if c.is_empty() { *a == "page" } else { c.iter().any(|c| c == a) }) && fits(j.get("documentUrlPatterns"), &[page]) && fits(j.get("targetUrlPatterns"), &to)).then_some((n, k.clone(), j)) }).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0));
        fn go(l: &[(f64, String, J)], up: &str, depth: usize, e: &Rc<Extension>, o: &mut Vec<(Item, Pick)>) { if depth > 5 { return; } for (_, k, j) in l.iter().filter(|x| x.2.get("up").str() == up) { let kind = j.get("type").str(); o.push((Item { text: j.get("title").str().replace("%s", "").replace('&', ""), depth, sep: kind == "separator", on: matches!(kind, "checkbox" | "radio") && *j.get("checked") == J::Bool(true), off: j.get("enabled").is(false) }, Pick::Item(e.clone(), k.clone()))); go(l, k, depth + 1, e, o); } }
        let mut o = vec![]; go(&l, "", 0, e, &mut o); o
    }
    /// Botón derecho en la página: lo que tengan que decir las extensiones.
    pub(super) fn ext_menu(&mut self, n: Id) {
        if self.under.is_some() { return; } let t = &self.tabs[self.cur]; let Some(p) = &t.page else { return }; let d = &p.dom; let link = d.way(n).find(|&k| is!(d.n[k].tag, "a") && d.has(k, a!("href"))).map(|a| net::resolve(&p.base, d.attr(a, a!("href")))); let img = (n != NONE && is!(d.n[n].tag, "img")).then(|| net::resolve(&p.base, img_src(d, n))); let text = n != NONE && (d.is_text(n) || d.writing(n) != NONE); let sel = p.chosen();
        if let Some(l) = wire::link() { return l.send(t.id, t.page_gen, Out::Right((link, img, text, sel))); } let u = p.url.clone(); self.menu_for(link, img, text, sel, &u);
    }
    /// El menú para un sitio en el que hay ese enlace y esa imagen.
    pub(super) fn menu_for(&mut self, link: Option<String>, img: Option<String>, text: bool, sel: String, url: &str) {
        let mut at = vec!["all"]; if !sel.is_empty() { at.push("selection"); } if link.is_some() { at.push("link"); } if img.is_some() { at.push("image"); } if text { at.push("editable"); } if at.len() == 1 { at.push("page"); } let info = spot_info(&link, &img, text, &sel, url); let mut o: Vec<(Item, Pick)> = vec![]; let bar = |o: &mut Vec<(Item, Pick)>| if !o.is_empty() { o.push((Item { sep: true, ..Default::default() }, Pick::None)); };
        if text { for (s, c) in [("Cortar", 'X'), ("Copiar", 'C'), ("Pegar", 'V'), ("Seleccionar todo", 'A')] { o.push((line(s, 0), Pick::Hand(c))); } } else if !sel.is_empty() { let s: String = sel.split_whitespace().collect::<Vec<_>>().join(" "); o.push((line("Copiar", 0), Pick::Copy(sel))); if s.chars().count() <= 300 { let short: String = if s.chars().count() > 30 { s.chars().take(28).chain("…".chars()).collect() } else { s.clone() }; o.push((line(&format!("Buscar «{short}»"), 0), Pick::Open(self.prefs.search(&s)))); } }
        if let Some(u) = link.as_ref().filter(|u| web(u)) { bar(&mut o); o.push((line("Abrir en otra pestaña", 0), Pick::Open(u.clone()))); o.push((line("Copiar la dirección", 0), Pick::Copy(u.clone()))); o.push((line("Guardar enlace", 0), Pick::Save(u.clone(), url.into()))); }
        if let Some(u) = img.as_ref().filter(|u| web(u) || u.starts_with("data:")) { bar(&mut o); o.push((line("Guardar imagen", 0), Pick::Save(u.clone(), url.into()))); if web(u) { o.push((line("Copiar la dirección de la imagen", 0), Pick::Copy(u.clone()))); } }
        if at.contains(&"page") { let t = &self.tabs[self.cur]; for (s, k, on) in [("Atrás", Key::Left, t.pos > 0), ("Adelante", Key::Right, t.pos + 1 < t.hist.len()), ("Volver a cargar", Key::F5, true)] { o.push((Item { off: !on, ..line(s, 0) }, Pick::Do(k))); } bar(&mut o); o.push((line("Imprimir", 0), Pick::Print)); } let to: Vec<String> = link.into_iter().chain(img).collect();
        let mut own = !o.is_empty(); for e in self.guard.exts.list.clone() { if !e.on || !(e.has("contextMenus") || e.has("menus")) { continue; } let mut l = self.ext_lines(&e, &at, url, &to); if !l.is_empty() && std::mem::take(&mut own) { bar(&mut o); } if l.iter().filter(|x| x.0.depth == 0).count() > 1 { for x in &mut l { x.0.depth += 1; } o.push((line(&e.name, 0), Pick::None)); } o.append(&mut l); }
        let (x, y) = self.hub.spot; self.pop_menu(o, info, x, y);
    }
    pub(super) fn pop_menu(&mut self, o: Vec<(Item, Pick)>, info: String, x: i32, y: i32) { if o.is_empty() { return; } let (items, l): (Vec<Item>, Vec<Pick>) = o.into_iter().unzip(); let items = items.into_iter().map(|i| Item { text: loc(&i.text).into(), ..i }).collect(); self.menu = None; self.hub.menu = Some(Shown { l, info, tab: self.tabs[self.cur].id }); self.cmd(Cmd::Menu { items, x, y }); }
    /// Botón derecho en la barra: el menú del botón de una extensión.
    pub fn chrome_menu(&mut self, x: i32, y: i32) {
        if self.tabs.is_empty() { return; } if y < self.tab_h() { let i = ((x - self.p(6.)) as f32 / self.tab_w()).floor(); if i >= 0. && i < self.tabs.len() as f32 { self.tab_menu(i as usize, x); } return; } let Some((e, _)) = self.btn_at(x) else { return }; self.close_pop(); let t = &self.tabs[self.cur]; let (id, url) = (t.id, t.url.clone()); let title = self.btn_title(&e, id); let bar = || (Item { sep: true, ..Default::default() }, Pick::None);
        let mut o = vec![(Item { off: true, ..line(&title, 0) }, Pick::None), bar()]; let mut l = self.ext_lines(&e, &["all", "action", "browser_action", "page_action"], &url, &[]); if !l.is_empty() { o.append(&mut l); o.push(bar()); } if !e.options.is_empty() { o.push((line("Opciones", 0), Pick::Open(e.url(&e.options)))); } o.push((line("Administrar extensiones", 0), Pick::Open("about:extensiones".into())));
        let y = y - self.chrome_h(); self.pop_menu(o, format!(",\"pageUrl\":{},\"frameId\":0,\"editable\":false", quote(&url)), x, y);
    }
    /// La persona ha elegido una línea.
    pub(super) fn ext_picked(&mut self, m: Shown, k: usize) {
        if self.tabs.get(self.cur).is_none_or(|t| t.id != m.tab) { return; } self.acted = Some(Instant::now());
        match m.l.get(k).cloned() {
            Some(Pick::Open(u)) => self.open(&u, true), Some(Pick::Copy(s)) => self.cmd(Cmd::Copy(s)), Some(Pick::Print) => self.print(), Some(Pick::Hand(c)) => self.cmd(Cmd::Hand(c)), Some(Pick::Own(u)) => self.open_own(&u), Some(Pick::Go(u)) => self.go(&u), Some(Pick::Ctrl(k)) => { self.shortcut(k, Mods { ctrl: true, ..Default::default() }); } Some(Pick::Tab(w)) => self.tabby(w), Some(Pick::Do(k)) => { self.shortcut(k, Mods { alt: k != Key::F5, ..Default::default() }); } Some(Pick::Save(u, page)) => { let public = web(&page) && !net::near_host(&net::host(&page)); self.fetch_save(u, page, public, String::new(), true); }
            Some(Pick::Item(e, key)) => {
                let a = self.items_of(&e); let Some(j) = a.map.get(&key).and_then(|v| json(v.as_bytes())) else { return }; let (kind, was, up) = (j.get("type").str().to_string(), *j.get("checked") == J::Bool(true), j.get("up").str().to_string()); let mut more = String::new();
                if kind == "checkbox" || kind == "radio" {
                    let now = kind == "radio" || !was; let mut set = vec![(key.clone(), now)];
                    if kind == "radio" { let mut l: Vec<(f64, String, bool)> = a.map.iter().filter_map(|(k, v)| { let j = json(v.as_bytes())?; (j.get("up").str() == up).then(|| (if let J::Num(n) = j.get("n") { *n } else { 0. }, k.clone(), j.get("type").str() == "radio")) }).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0)); if let Some(i) = l.iter().position(|x| x.1 == key) { set.extend(l[..i].iter().rev().take_while(|x| x.2).chain(l[i + 1..].iter().take_while(|x| x.2)).map(|x| (x.1.clone(), false))); } }   // de un grupo seguido, solo una
                    for (k, on) in set { if let Some(v) = a.map.get(&k).map(|v| super::ext_api::merge(v, &format!("{{\"checked\":{on}}}"))) { a.put(k, v); } } more = format!(",\"wasChecked\":{was},\"checked\":{now}");
                }
                if !up.is_empty() { more += &format!(",\"parentMenuItemId\":{up}"); } self.ext_lend(&e); let a = format!("[{{\"menuItemId\":{key}{more}{}}},{}]", m.info, self.tab_json(self.cur, &e)); self.send(&e.host, Note::new("contextMenus.onClicked", a), |_| true);
            }
            _ => {}
        }
    }
    pub(super) fn ext_items(&mut self, e: &Rc<Extension>, op: &str, l: &[String]) -> Result<Option<String>, String> {
        if !e.has("contextMenus") && !e.has("menus") { return Err("The 'contextMenus' permission is missing in the manifest.".into()); } let a = self.items_of(e); let key = l.first().cloned().unwrap_or_default(); let no = |k: &str| Err(format!("Cannot find menu item with id {}", k.trim_matches('"')));
        match (op, l) {
            ("menu-del", _) => { let mut gone: Vec<String> = if l.is_empty() { a.map.keys().cloned().collect() } else if a.map.contains_key(&key) { vec![key] } else { return no(&key); }; let mut i = 0; while i < gone.len() { let more: Vec<String> = a.map.iter().filter(|(k, v)| !gone.contains(k) && json(v.as_bytes()).is_some_and(|j| j.get("up").str() == gone[i])).map(|x| x.0.clone()).collect(); gone.extend(more); i += 1; } for k in gone { a.cut(&k); } }
            (_, [_, v]) => {
                let new = op == "menu-new"; if new == a.map.contains_key(&key) { return if new { Err(format!("Cannot create item with duplicate id {}", key.trim_matches('"'))) } else { no(&key) }; } if a.map.len() >= 1000 || v.len() > 1 << 20 { return Err("Too many menu items.".into()); }
                let j = json(v.as_bytes()).unwrap_or(J::Null); let up = j.get("up").str(); if !up.is_empty() && (up == key || !a.map.contains_key(up)) { return no(up); } let old = a.map.get(&key).cloned().unwrap_or_else(|| format!("{{\"n\":{}}}", a.map.values().filter_map(|v| if let J::Num(n) = json(v.as_bytes())?.get("n") { Some(*n) } else { None }).fold(0., f64::max) + 1.)); a.put(key, super::ext_api::merge(&old, v));
            }
            _ => return Err("Invalid menu item.".into()),
        } Ok(Some(String::new()))
    }

    // ---------- avisos ----------
    // límite: se ven dentro de la ventana, así valen para todos los sistemas; los de cada sistema, si se echan de menos con la ventana tapada
    pub(super) fn new_card(&mut self, c: Card) { for c in &mut self.hub.cards { c.born = None; } self.hub.cards.push(c); if self.hub.cards.len() > 5 { let k = self.hub.cards.iter().position(|c| c.ask.is_none()).unwrap_or(0); self.card_end(k, false); } self.cmd(Cmd::View); self.cmd(Cmd::Flash); }
    pub(super) fn card_end(&mut self, k: usize, byme: bool) { let c = self.hub.drop_card(k); match c.ask { Some(a) => self.perm_answer(&c.host, a, false), None if c.job > 0 => self.save_shut(c.job), None if c.login.is_some() || c.news => {} None if c.bell.is_some() => if let Some(b) = c.bell { self.bell_shut(b); } None => { self.send(&c.host, Note::new("notifications.onClosed", format!("[{},{byme}]", quote(&c.id))), |_| true); } } self.cmd(Cmd::View); }
    /// Quita los que ya se han visto bastante. Dice cuánto falta para el siguiente.
    pub(super) fn card_tick(&mut self) -> Option<Duration> { let due = self.saves_tick(); let old = |c: &Card| c.born.filter(|_| !c.stay).map(|t| SHOWN.saturating_sub(t.elapsed())); while let Some(k) = self.hub.cards.iter().position(|c| old(c).is_some_and(|d| d.is_zero())) { self.card_end(k, false); } self.hub.cards.iter().filter_map(old).chain(due).min() }
    /// Dónde va cada aviso (izquierda, arriba, ancho, alto) y sus líneas, de abajo arriba hasta donde quepan.
    fn card_boxes(&self) -> Vec<(usize, [i32; 4], Vec<String>)> {
        if self.hub.cards.is_empty() { return vec![]; } let p = |v: f32| self.p(v); let f = font_at(font_family(b"system-ui"), p(12.), 400, false); let w = p(340.).min(self.vw - p(16.)).max(p(80.)); let mut y = self.vh - p(12.); let mut o = vec![];
        for (k, c) in self.hub.cards.iter().enumerate().rev() { let l = wrap(&f, &c.text, (w - p(68.)) as f32, if c.ask.is_some() { 40 } else { 6 }); let h = p(36.) + l.len() as i32 * p(17.) + if c.buttons.is_empty() { p(8.) } else { p(46.) }; if y - h < 0 && !o.is_empty() { break; } y -= h; o.push((k, [self.vw - w - p(12.), y, w, h], l)); y -= p(8.); } o
    }
    pub(super) fn card_at(&self, x: i32, y: i32) -> Option<(usize, Hit)> { if self.under.is_some() { return None; } if let Some(h) = self.tips_at(x, y) { return Some((super::past::TIPS, h)); } if let Some(h) = self.talk_hit(x, y) { return Some((super::talk::TALK, h)); } if let Some(h) = self.pick_at(x, y) { return Some((super::pick::PICK, h)); } if let Some(h) = self.offer_at(x, y) { return Some((super::keys::KEYS, h)); } if let Some(h) = self.find_at(x, y) { return Some((super::find::FIND, h)); } let p = |v: f32| self.p(v); self.card_boxes().into_iter().find_map(|(k, [l, t, w, h], _)| { if x < l || y < t || x >= l + w || y >= t + h { return None; } let n = self.hub.cards[k].buttons.len() as i32; Some((k, if x >= l + w - p(30.) && y < t + p(30.) { Hit::Close } else if n > 0 && y >= t + h - p(40.) { Hit::Button((((x - l) * n / w) as usize).min(n as usize - 1)) } else { Hit::Body })) }) }
    pub(super) fn card_click(&mut self, k: usize, h: Hit) {
        if k == super::talk::TALK { return self.talk_click(h); } self.acted = Some(Instant::now()); if k == super::pick::PICK { return; } if k == super::find::FIND { return self.find_click(h); } if k == super::past::TIPS { return self.tips_click(h); } if k == super::keys::KEYS { return self.offer_click(h); } if self.hub.cards[k].login.is_some() { return self.login_click(k, h); } if self.hub.cards[k].bell.is_some() { return self.bell_click(k, h); } if self.hub.cards[k].news { return self.news_click(k, h); } if self.hub.cards[k].job > 0 { return self.save_click(k, h); } let c = &self.hub.cards[k]; let (host, id) = (c.host.clone(), quote(&c.id));
        match h { Hit::Close => self.card_end(k, true), _ if self.hub.cards[k].ask.is_some() => if let Hit::Button(b) = h { if b == 0 && self.hub.cards[k].born.is_none_or(|t| t.elapsed() < Duration::from_millis(500)) { return; }   /* acaba de salir o de cambiar de sitio: ese clic no iba para ella */ let c = self.hub.drop_card(k); self.perm_answer(&host, c.ask.unwrap(), b == 0); self.cmd(Cmd::View); }, Hit::Body => { self.send(&host, Note::new("notifications.onClicked", format!("[{id}]")), |_| true); self.card_end(k, true); } Hit::Button(b) => { self.send(&host, Note::new("notifications.onButtonClicked", format!("[{id},{b}]")), |_| true); self.card_end(k, true); } }
    }
    pub(super) fn paint_cards(&mut self, c: &mut Canvas, y: i32, sh: i32) {
        if self.hub.cards.is_empty() { return; } let boxes = self.card_boxes(); let p = |v: f32| (v * self.dpi).round(); let ui = font_family(b"system-ui"); let (f, b, ic) = (font_at(ui, self.p(12.), 400, false), font_at(ui, self.p(13.), 600, false), font_at(font_family(plat::ICONS), self.p(9.), 400, false)); let big = font_at(font_family(plat::ICONS), self.p(14.), 400, false);
        for (k, [l, t, w, h], lines) in boxes {
            let card = &mut self.hub.cards[k]; if !self.hidden { card.born.get_or_insert_with(Instant::now); } if t >= y + sh || t + h <= y { continue; } let (l, t, w, h) = (l as f32, (t - y) as f32, w as f32, h as f32); c.no_clip(); c.rrect(l, t, w, h, &[p(10.); 4], C_TAB, None); c.rrect(l, t, w, h, &[p(10.); 4], C_OFF, Some(&[1.; 4]));
            let e = self.guard.exts.list.iter().find(|e| e.host == card.host); let key = format!("{}/{}", card.host, card.icon); let im = self.hub.looks.icons.entry(key).or_insert_with(|| { let mut i = crate::page::Image::default(); i.open(e.and_then(|e| e.read(&card.icon)).unwrap_or_default()); i });
            if im.failed() || im.at(p(24.) as i32, p(24.) as i32).is_none() { c.rrect(l + p(12.), t + p(12.), p(24.), p(24.), &[p(6.); 4], C_ON, None); if card.job > 0 || card.login.is_some() || card.bell.is_some() || card.news { let s = if card.job > 0 || card.news { "\u{E896}" } else if card.bell.is_some() { "\u{EA8F}" } else { super::keys::KEY }; c.text(&big, l + p(24.) - big.width(s) / 2., t + p(24.) - (big.asc + big.desc) as f32 / 2., s, C_BG, 0.); } let s: String = e.and_then(|e| e.name.chars().next()).into_iter().flat_map(char::to_uppercase).collect(); c.text(&b, l + p(24.) - b.width(&s) / 2., t + p(24.) - (b.asc + b.desc) as f32 / 2., &s, C_BG, 0.); } else { c.image(im, l + p(12.), t + p(12.), p(24.), p(24.), 1., None); }
            let clip = |c: &mut Canvas, r: f32| c.set_clip([l as i32, t as i32, r as i32, (t + h) as i32]); clip(c, l + w - p(32.)); c.text(&b, l + p(46.), t + p(10.), &card.title, C_TXT, 0.); clip(c, l + w - p(10.)); for (i, s) in lines.iter().enumerate() { c.text(&f, l + p(46.), t + p(30.) + i as f32 * p(17.), s, C_DIM, 0.); } c.text(&ic, l + w - p(22.), t + p(13.), "\u{E711}", C_DIM, 0.);
            let n = card.buttons.len() as f32; for (i, s) in card.buttons.iter().enumerate() { let bw = w / n; let x = l + i as f32 * bw + p(8.); c.rrect(x, t + h - p(38.), bw - p(16.), p(28.), &[p(6.); 4], C_BG, None); clip(c, x + bw - p(16.)); c.text(&f, x + ((bw - p(16.) - f.width(s)) / 2.).max(p(4.)), t + h - p(24.) - (f.asc + f.desc) as f32 / 2., s, C_TXT, 0.); clip(c, l + w); }
        } c.no_clip();
    }
    pub(super) fn ext_card(&mut self, e: &Rc<Extension>, op: &str, l: &[String]) -> Result<Option<String>, String> {
        if !e.has("notifications") { return Err("The 'notifications' permission is missing in the manifest.".into()); } let id = l.first().cloned().unwrap_or_default(); let old = self.hub.cards.iter().position(|c| c.host == e.host && c.id == id && c.ask.is_none());
        match op {
            "cards" => Ok(Some(format!("{{{}}}", self.hub.cards.iter().filter(|c| c.host == e.host && c.ask.is_none()).map(|c| format!("{}:true", quote(&c.id))).collect::<Vec<_>>().join(",")))), "card-del" => { if let Some(k) = old { self.card_end(k, false); } Ok(Some(old.is_some().to_string())) }
            _ => {
                if op == "card-set" && old.is_none() { return Ok(Some("false".into())); } let j = l.get(1).and_then(|s| json(s.as_bytes())).unwrap_or(J::Null); let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>(); let has = |k: &str| *j.get(k) != J::Null; let mut c = match old { Some(k) => self.hub.drop_card(k), None => Card { host: e.host.clone(), id, icon: e.icon.clone(), ..Default::default() } }; if op == "card" { c.born = None; }
                if has("title") { c.title = cut(j.get("title").str(), 200); } if has("message") { c.text = cut(j.get("message").str(), 1000); } if has("contextMessage") { c.text += &format!("\n{}", cut(j.get("contextMessage").str(), 200)); } for i in j.get("items").arr().iter().take(5) { c.text += &format!("\n{} {}", cut(i.get("title").str(), 100), cut(i.get("message").str(), 200)); }
                if let Some(u) = j.get("iconUrl").str().strip_prefix(&e.url("")).or(Some(j.get("iconUrl").str()).filter(|u| !u.is_empty() && !u.contains(':'))) { c.icon = u.into(); } if has("buttons") { c.buttons = j.get("buttons").arr().iter().take(2).map(|b| cut(b.get("title").str(), 60)).collect(); } if has("requireInteraction") { c.stay = *j.get("requireInteraction") == J::Bool(true); }
                self.new_card(c); Ok(Some("true".into()))
            }
        }
    }
}
