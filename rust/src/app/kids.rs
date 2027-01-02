//! Las páginas que van dentro de otras (`<iframe>` con dirección propia): vídeos, mapas, formularios de pago. Cada una vive en su propio proceso y su propia caja, como una pestaña más, y solo se ve por el hueco que le deja la de fuera.
//! La página de fuera dice qué quiere dentro y dónde está el hueco. La ventana pide la de dentro, junta los dos dibujos y reparte el ratón, el teclado y los mensajes: ninguna de las dos recibe de la otra más que lo que se quieran decir.
use super::split::{Away, Pane};
use super::*;
use crate::csp::Csp;
use crate::layout::{Bx, Eye, Frag, Go, Lay, Walk};
use crate::moves::Fx;
use crate::paint::{Rect, inter};
use crate::html::Site;
use crate::wire::{Inner, Kin, Spot};
use std::sync::{Arc, atomic::AtomicBool};

/// Los números de los marcos empiezan aquí, para no confundirlos con los de las pestañas. Cuántos puede haber unos dentro de otros, y en una pestaña.
pub(super) const KID: u32 = 1 << 30; const DEEP: u8 = 4; const MANY: usize = 24; /** y los que no gastan proceso */ const CROWD: usize = 2000;
/// Lo que deja hacer `sandbox`; sin él, todo.
const RUN: u8 = 1; const SELF: u8 = 2; const FORMS: u8 = 4; const POPUPS: u8 = 8; const TOP: u8 = 16; const PRESSED: u8 = 32; const SAVES: u8 = 64;
fn allowed(s: &Option<String>) -> u8 { s.as_ref().map_or(255, |s| s.to_ascii_lowercase().split_ascii_whitespace().map(|w| match w { "allow-scripts" => RUN, "allow-same-origin" => SELF, "allow-forms" => FORMS, "allow-popups" => POPUPS, "allow-downloads" => SAVES, "allow-top-navigation" => TOP, "allow-top-navigation-by-user-activation" => PRESSED, _ => 0 }).fold(0, |a, b| a | b)) }
/// La dirección que se da por la de una página que no es de ningún sitio.
pub(super) const NOWHERE: &str = "about:de-nadie";

pub(super) struct Kid {
    pub id: u32, /** la página que lo contiene: de qué pestaña o marco, y cuál de las suyas */ pub up: (u32, u32), pub tab: u32, pub node: Id, deep: u8, pub(super) what: Inner, allow: u8, gen_: u32, /** se ha pedido */ asked: bool, /** se pide aunque no se vea: la página espera por él */ eager: bool, /** lo que lleva está en la página que lo contiene, no en un proceso suyo */ pub(super) home: bool, /** ya se ha avisado de que ha cargado */ told: bool, pub away: Option<Away>, alive: Arc<AtomicBool>,
    /** desde qué web se le ve: la de la pestaña, y con «^» si por el medio hay otra */ pub top: String, pub spot: Spot, /** cuántos se pintan antes */ rank: usize, /** está cerca de lo que se ve */ pub near: bool, pub pic: Option<Rc<Pane>>, shape: Cursor,
}
impl Kid {
    /** ¿Le deja llenar la pantalla la página que lo contiene? */ pub fn fills(&self) -> bool { self.what.full }
    /** aún no ha llegado lo que se ha pedido */ pub fn waits(&self) -> bool { self.asked && self.away.is_none() && !self.told }
    /** la dirección desde la que pide cosas */ pub fn page(&self) -> String { if self.allow & SELF == 0 { NOWHERE.into() } else { self.away.as_ref().map_or(String::new(), |a| a.url.clone()) } }
    /** Qué filas se dibujan: todas, o las que hay cerca de lo que se ve si es muy alto. `was`: desde cuál se dibuja ahora. */
    pub fn band(&self, was: Option<i32>, h: i32, vh: i32) -> (i32, i32) { let n = vh.max(1) * 3; if h <= n { return (0, h); } let top = self.spot.clip.1.saturating_sub(self.spot.y).clamp(0, h); let ok = |o: i32| (o == 0 || o + vh / 4 <= top) && (o + n >= h || top + vh + vh / 4 <= o + n) && o + n <= h; (was.filter(|&o| ok(o)).unwrap_or((top - vh).clamp(0, h - n)), n) }
}
impl Drop for Kid { fn drop(&mut self) { self.alive.store(false, std::sync::atomic::Ordering::Relaxed); } }
/// La página que contiene un marco, sea una pestaña u otro marco.
struct Up { url: String, public: bool, filter: bool, allow: u8, deep: u8, tab: u32, top: String }
/// Algo que ha hecho la persona y que aún puede ser cosa de un marco: para qué página, qué, dónde, y lo demás.
pub(super) type Act = (u32, u8, i32, i32, u8, Mods, f32);
/// Lo de los marcos que lleva la ventana.
#[derive(Default)]
pub(super) struct Kids { pub l: Vec<Kid>, last: u32, acts: std::collections::VecDeque<Act>, /** encima de cuál está el ratón, cuál lo tiene cogido hasta que se suelte el botón, y a cuál van las teclas (0: a ninguno) */ pub over: u32, grab: u32, pub focus: u32, /** lo que mide el cuadro de texto abierto */ size: (i32, i32), /** la forma del puntero fuera de ellos */ pub plain: Option<Cursor> }
impl Kids { pub fn get(&mut self, id: u32) -> Option<&mut Kid> { self.l.iter_mut().find(|k| k.id == id) } }

/// Un dibujo que se ve por los huecos de otro.
pub(super) struct Layer { pane: Option<Rc<Pane>>, at: (i32, i32), clip: Rect, bg: u32, /** no lleva huecos dentro */ flat: bool }
impl Layer {
    /// En cada punto, los ocho bits de arriba dicen cuánto se ve por él. `y0`: qué fila de la ventana es la primera del lienzo.
    pub fn lay(&self, c: &mut Canvas, y0: i32, buf: &mut Vec<u32>) {
        let [l, t, r, b] = [self.clip[0].max(0), self.clip[1].max(y0), self.clip[2].min(c.w), self.clip[3].min(y0 + c.h)]; if r <= l { return; }
        for y in t..b {
            buf.clear(); buf.resize((r - l) as usize, self.bg & 0xFF_FFFF); if let Some(p) = &self.pane { p.row(l - self.at.0, y - self.at.1, buf); }
            for (d, &s) in c.row(y - y0, l, r).iter_mut().zip(&*buf) { let t = *d >> 24; if t == 0 { continue; } let s = if self.flat { s & 0xFF_FFFF } else { s }; *d = if t == 255 { s } else { let k = |m: u32| ((s & m) as u64 * t as u64 / 255) as u32 & m; (k(0xFF_0000) | k(0xFF00) | k(0xFF)) + (*d & 0xFF_FFFF) | (t * (s >> 24) / 255) << 24 }; }
        }
    }
}

impl App {
    // ---------- la ventana ----------
    fn up_of(&self, (id, g): (u32, u32)) -> Option<Up> {
        if id < KID { let a = self.tabs.iter().find(|t| t.id == id)?.away.as_ref().filter(|a| a.gen_ == g)?; return Some(Up { url: a.url.clone(), public: a.public, filter: a.filter, allow: 255, deep: 0, tab: id, top: net::site(&net::host(&a.url)).into() }); }
        let k = self.split.kids.l.iter().find(|k| k.id == id)?; let a = k.away.as_ref().filter(|a| a.gen_ == g)?; let host = net::host(&a.url); let home = net::site(&host); let top = if home == k.top { home.into() } else { format!("{}^", k.top.trim_end_matches('^')) };
        Some(Up { url: a.url.clone(), public: a.public, filter: a.filter, allow: k.allow, deep: k.deep, tab: k.tab, top })
    }
    /// Direcciones de las páginas que contienen a un marco, de dentro afuera; vacía, la de una que no es de ningún sitio.
    fn chain(&self, id: u32) -> Vec<String> { let at = |id: u32| self.split.kids.l.iter().find(|k| k.id == id); let (mut l, mut k) = (vec![], at(id)); while let Some((x, u)) = k.and_then(|k| Some((k, self.up_of(k.up)?))) { l.extend(x.what.under.iter().cloned()); l.push(if u.allow & SELF == 0 { String::new() } else { u.url }); k = at(x.up.0); } l }
    /// ¿Es de ese proceso la página que se ve en esa pestaña o marco?
    pub(super) fn has_page(&self, id: u32, tab: u32, g: u32) -> bool { let is = |a: &Option<Away>| a.as_ref().is_some_and(|a| a.proc_ == id && a.gen_ == g); if tab < KID { self.tabs.iter().any(|t| t.id == tab && is(&t.away)) } else { self.split.kids.l.iter().any(|k| k.id == tab && is(&k.away)) } }
    /// Una página quiere algo en uno de sus marcos, o ya no.
    pub(super) fn inner(&mut self, up: (u32, u32), node: Id, what: Option<Box<Inner>>) {
        let at = self.split.kids.l.iter().position(|k| k.up == up && k.node == node); let Some(what) = what else { if let Some(k) = at { self.split.kids.l.remove(k); self.cmd(Cmd::View); } return }; let Some(u) = self.up_of(up) else { return }; let allow = u.allow & allowed(&what.sand); let eager = what.home && allow == 255 && net::origin(&upgrade(&u.url, what.url.clone())) == net::origin(&u.url);
        if let Some(k) = at { let k = &mut self.split.kids.l[k]; (k.what, k.allow, k.asked, k.told, k.eager) = (*what, allow, false, false, eager); return; } let full = |home: bool, most: usize| self.split.kids.l.iter().filter(|k| k.tab == u.tab && (k.eager || k.home) == home).count() >= most; if u.deep as usize + what.under.len() >= DEEP as usize + 4 || u.deep >= DEEP || full(eager, if eager { CROWD } else { MANY }) { return self.tell_page(up, In::Loaded(node)); } let ks = &mut self.split.kids; ks.last += 1;
        ks.l.push(Kid { id: KID + ks.last, up, tab: u.tab, node, deep: u.deep + 1, what: *what, allow, gen_: 0, asked: false, eager, home: false, told: false, away: None, alive: Arc::default(), top: u.top, spot: Spot::default(), rank: 0, near: false, pic: None, shape: Cursor::Arrow });
    }
    /// Dónde están ahora los marcos de una página.
    pub(super) fn spots(&mut self, up: (u32, u32), l: Vec<Spot>) { let on = self.split.edit.map(|e| e.1).filter(|&t| t >= KID); let at = |a: &App| on.and_then(|t| a.split.kids.l.iter().find(|k| k.id == t)).map(|k| a.place(k).0); let was = at(self); for k in self.split.kids.l.iter_mut().filter(|k| k.up == up) { match l.iter().position(|s| s.node == k.node) { Some(i) => (k.spot, k.rank) = (l[i].clone(), i), None => k.spot = Spot::default() } } if on.is_some() && (was.is_none() || at(self) != was) { self.end_edit(); } }   // si el marco no se mueve, se sigue escribiendo
    /// Cuánto se agranda o se encoge un marco, contando con los que lo contienen.
    pub(super) fn swell(&self, k: &Kid) -> f32 { let z = k.spot.zoom; let z = if z > 0. { z.clamp(0.05, 8.) } else { 1. }; self.split.kids.l.iter().find(|p| p.id == k.up.0).map_or(z, |p| (z * self.swell(p)).clamp(0.05, 8.)) }
    /// Dónde cae un marco en la ventana, y qué parte se ve.
    fn place(&self, k: &Kid) -> ((i32, i32), Rect) {
        let c = k.spot.clip; let (o, clip) = match self.split.kids.l.iter().find(|p| p.id == k.up.0) { Some(p) => self.place(p), None => ((0, 0), [0, 0, self.vw, self.vh]) }; let cut = |a: i32, o: i32| a.saturating_add(o); ((cut(k.spot.x, o.0), cut(k.spot.y, o.1)), [cut(c.0, o.0).max(clip[0]), cut(c.1, o.1).max(clip[1]), cut(c.2, o.0).min(clip[2]), cut(c.3, o.1).min(clip[3])])
    }
    /// Quita los marcos cuya página ya no está y pide los que toca: los que se ven o casi, y los que no ocupan sitio, que suelen estar para hacer algo.
    pub(super) fn tend(&mut self) {
        if self.split.kids.l.is_empty() { return; } let mut on: Vec<(u32, u32)> = self.tabs.iter().filter_map(|t| Some((t.id, t.away.as_ref()?.gen_))).collect(); self.split.kids.l.retain(|k| { let ok = on.contains(&k.up); if let Some(a) = k.away.as_ref().filter(|_| ok) { on.push((k.id, a.gen_)); } ok });
        let ks = &mut self.split.kids; for q in [&mut ks.over, &mut ks.grab, &mut ks.focus] { if *q != 0 && !ks.l.iter().any(|k| k.id == *q) { *q = 0; } } let (cur, vh) = (self.tabs.get(self.cur).map_or(0, |t| t.id), self.vh); let mut go = vec![];
        for i in 0..self.split.kids.l.len() { let k = &self.split.kids.l[i]; let s = &k.spot; let y = self.place(k).0.1; let seen = |by: i32| k.tab == cur && s.w > 0 && s.h > 0 && y < vh + by && y.saturating_add(s.h) > -by; let (near, ask) = (seen(vh / 2) && !k.home, k.eager || seen(vh) || (k.tab == cur && s.node == k.node && (s.w <= 0 || s.h <= 0))); let k = &mut self.split.kids.l[i]; if k.near && !near { k.pic = None; } k.near = near; if ask && !k.asked { k.asked = true; go.push(k.id); } }
        for id in go { let k = self.split.kids.get(id).unwrap(); let (up, what) = (k.up, k.what.clone()); let Some(u) = self.up_of(up) else { continue }; match what.doc { Some(b) => { self.renew(id); self.dress(id, u.url, b.into_bytes(), "text/html; charset=utf-8", what.csp, u.public, false); } None if what.url.is_empty() => {} None => self.steer(id, &what.url, vec![], up) } }
    }
    /// Lo que estuviera pidiendo ya no vale.
    fn renew(&mut self, id: u32) -> Option<(u32, Arc<AtomicBool>)> { let k = self.split.kids.get(id)?; k.alive.store(false, std::sync::atomic::Ordering::Relaxed); k.alive = Arc::new(AtomicBool::new(true)); k.gen_ += 1; k.told = false; Some((k.gen_, k.alive.clone())) }
    /// Lleva un marco a una dirección. `by`: la página que lo pide.
    fn steer(&mut self, id: u32, url: &str, post: Vec<u8>, by: (u32, u32)) {
        let Some(k) = self.split.kids.get(id) else { return }; k.asked = true; let inner = k.what.under.iter().find(|u| web(u)).cloned(); let (up, top, own) = (k.up, k.top.clone(), k.away.as_ref().map(|a| (a.proc_, a.gen_, a.url.clone()))); let (Some(u), Some(from)) = (self.up_of(up), self.up_of(by)) else { return }; let url = upgrade(&u.url, url.into()); if !web(&url) { return self.loaded(id); }
        if let Some((p, g, _)) = own.filter(|o| url.contains('#') && bare(&o.2) == bare(&url) && post.is_empty()) { return self.split.send(p, id, g, In::Hop((url, true))); }   // solo cambia lo de detrás de la almohadilla
        if self.chain(id).iter().any(|a| bare(a) == bare(&url)) { return self.loaded(id); } self.guard.ready(); if self.guard.blocked(&url, &net::host(&u.url), u.filter, Kind::Frame) { self.blocked += 1; return self.loaded(id); }   // una página dentro de sí misma no acabaría nunca
        let page = if from.allow & SELF == 0 { NOWHERE.into() } else { inner.filter(|_| by == up).unwrap_or(from.url) }; let Some((g, alive)) = self.renew(id) else { return }; self.warm_for(&url); self.net.fetch(Request { url, post, page, public: u.public, top, kind: Kind::Frame, tab: id, page_gen: g, alive: Some(alive), ..Default::default() });
    }
    /// Ha llegado lo que se pidió para un marco. Si es una página, puede haber dicho que no quiere estar dentro de otra.
    pub(super) fn kid_got(&mut self, mut r: Response) {
        let Some(k) = self.split.kids.get(r.req.tab).filter(|k| k.gen_ == r.req.page_gen) else { return }; let (id, near, given) = (k.id, r.near, crate::csp::handed(&k.what.csp)); if r.status == 204 { return self.loaded(id); } if r.error.is_empty() && (r.flow.is_some() || crate::save::keeps(&r)) { if k.allow & SAVES != 0 { let ok = self.lately(); if ok { self.acted = None; } self.keep_it(r, ok); } return self.loaded(id); }
        if r.ctype.is_empty() && r.head("x-content-type-options").trim().eq_ignore_ascii_case("nosniff") { r.ctype = "text/plain".into(); } let mut csp = crate::csp::heads(&r.heads); if r.error.is_empty() && !welcome(&r, &csp, &self.chain(id)) { r.error = "Esta web no deja que otras la enseñen dentro de sus páginas.".into(); }
        let lent = |s: &str| s.split(',').any(|d| d == "solo-prestado"); if r.error.is_empty() && lent(&given) && !lent(&csp) { r.error = "La página de fuera solo admite dentro webs que se protejan igual que ella (COEP).".into(); } if !given.is_empty() { csp += ","; csp += &given; }
        crate::save::label(&mut r); if r.error.is_empty() { self.dress(id, r.url, r.body, &r.ctype, csp, !near, false); } else { let b = error_page(&r.url, &r.error); self.dress(id, r.url, b, "text/html; charset=utf-8", String::new(), true, true); }
    }
    /// Pone un documento en un marco, en el proceso de su web: uno para él solo.
    #[allow(clippy::too_many_arguments)]
    fn dress(&mut self, id: u32, url: String, body: Vec<u8>, ctype: &str, mut csp: String, public: bool, bad: bool) {
        let Some(k) = self.split.kids.get(id) else { return }; let (up, tab, g, allow, top, name) = (k.up, k.tab, k.gen_, k.allow, k.top.clone(), k.what.name.clone()); let Some(u) = self.up_of(up) else { return };
        let Some(k) = self.split.kids.get(id) else { return }; let n = k.node; if k.what.home {   // lo del mismo sitio que la página se queda en ella, si no se le prohíbe nada: ya podía leerlo
            k.home = !bad && allow == 255 && public == u.public && legible(ctype) && net::origin(&url) == net::origin(&u.url); let old = k.away.take(); if k.home { k.told = true; k.pic = None; drop(old); self.sync(); return self.tell_page(up, In::Guest((n, Some(Box::new(Trip { url, body, ctype: ctype.into(), csp, public, posted: false, hist: 1, sy: 0., pack: Pack::default(), kin: None, own: None }))))); }
            k.away = old; self.tell_page(up, In::Guest((n, None))); if self.split.kids.l.iter().filter(|k| k.tab == tab && k.away.is_some()).count() >= MANY { return self.loaded(id); }
        } let (mut pack, _) = self.extras(&url, bad); if !u.filter { (pack.filter, pack.hide) = Default::default(); }   // límite: los guiones de las extensiones no entran en los marcos
        for (k, s) in [(RUN, "sandbox"), (FORMS, "form-action 'none'")] { if allow & k == 0 || bad { csp += ","; csp += s; } } if allow & RUN == 0 || bad { pack.main.clear(); } let opaque = allow & SELF == 0 || bad; let site = if opaque { format!("{NOWHERE} {id}") } else { net::origin(&url) };
        let old = self.split.kids.get(id).and_then(|k| k.away.take()); let kept = old.as_ref().map(|a| a.proc_).filter(|&p| self.split.farm.as_ref().is_some_and(|f| f.procs.iter().any(|q| q.id == p && q.site == site))); let Some(p) = kept.or_else(|| self.hire(id, site, &top)) else { return };
        let from = if u.allow & SELF == 0 { String::new() } else { net::origin(&u.url) + "/" }; let full = self.split.kids.get(id).is_some_and(|k| k.fills()); let kin = Kin { up: up.0, top: tab, name, from, opaque, full }; let Some(k) = self.split.kids.get(id) else { return }; let base = k.spot.bg; k.away = Some(Away::new(p, g, &url, public, pack.filter)); drop(old); self.sync();
        self.split.send(p, id, g, In::Base(base)); self.split.send(p, id, g, In::Load(Box::new(Trip { url, body, ctype: ctype.into(), csp, public, posted: false, hist: 1, sy: 0., pack, kin: Some(kin), own: None })));
    }
    /// Avisa a la página de fuera de que lo de dentro ha cargado, o no va a cargar.
    fn loaded(&mut self, id: u32) { let Some(k) = self.split.kids.get(id).filter(|k| !k.told) else { return }; k.told = true; let (up, n) = (k.up, k.node); self.tell_page(up, In::Loaded(n)); }
    pub(super) fn tell_page(&self, (id, g): (u32, u32), m: In) { let a = self.aways(id).find(|a| a.gen_ == g); if let Some(a) = a { self.split.send(a.proc_, id, g, m); } }
    /// La página que se ve en una pestaña o marco: cuál es, y de qué sitio.
    fn face(&self, id: u32) -> Option<((u32, u32), String)> { if id < KID { let a = self.tabs.iter().find(|t| t.id == id)?.away.as_ref()?; return Some(((id, a.gen_), net::origin(&a.url))); } let k = self.split.kids.l.iter().find(|k| k.id == id)?; let a = k.away.as_ref()?; Some(((id, a.gen_), if k.allow & SELF == 0 { "null".into() } else { net::origin(&a.url) })) }
    /// A qué pestaña o marco se refiere una página: a uno de los suyos, o a otro de la misma pestaña.
    fn whom(&self, me: (u32, u32), to: u32, node: Id) -> Option<u32> { let l = &self.split.kids.l; if node != NONE { return l.iter().find(|k| k.up == me && k.node == node).map(|k| k.id); } let tab = |id: u32| if id < KID { Some(id) } else { l.iter().find(|k| k.id == id).map(|k| k.tab) }; (tab(to)? == tab(me.0)?).then_some(to) }
    /// Un mensaje de una página a otra. De quién es lo dice la ventana, y solo llega si la otra es del sitio que esperaba quien lo manda.
    pub(super) fn mail(&mut self, me: (u32, u32), to: u32, node: Id, want: &str, s: String) {
        let (Some(to), Some((_, from))) = (self.whom(me, to, node), self.face(me.0)) else { return }; let Some((page, is)) = self.face(to) else { return }; if want != "*" && (want != is || is == "null") { return; } let n = self.split.kids.l.iter().find(|k| k.id == me.0 && k.up == page).map_or(NONE, |k| k.node);
        let Some(p) = self.owner(page) else { return }; let cost = s.len() + 1000; if p.owed + cost > 32 << 20 { return; } p.owed += cost; p.say(page.0, page.1, In::Mail((me.0, n, from, s)));   // si no los lee, no se le guardan sin fin
    }
    fn owner(&mut self, (id, g): (u32, u32)) -> Option<&mut super::split::Proc> { let p = if id < KID { self.tabs.iter().find(|t| t.id == id)?.away.as_ref() } else { self.split.kids.l.iter().find(|k| k.id == id)?.away.as_ref() }.filter(|a| a.gen_ == g)?.proc_; self.split.farm.as_mut()?.procs.iter_mut().find(|q| q.id == p) }
    /// Una página lleva a otra a otro sitio: a uno de sus marcos cuando quiera; a la de la pestaña, solo si la persona acaba de tocar algo y no se lo han prohibido.
    pub(super) fn drive(&mut self, me: (u32, u32), to: u32, node: Id, url: &str, post: Vec<u8>) {
        let (Some(to), Some(u)) = (self.whom(me, to, node), self.up_of(me)) else { return }; if to >= KID { if to == me.0 || self.split.kids.l.iter().any(|k| k.id == to && k.up == me) { self.steer(to, url, post, me); } return; } let Some(i) = self.tabs.iter().position(|t| t.id == to) else { return };
        if web(url) && (me.0 == to || (u.allow & (TOP | PRESSED) != 0 && i == self.cur && self.lately())) { self.asker = (u.url, u.public); self.navigate(i, url, post, true); if me.0 != to { self.acted = None; } }
    }
    /// Algo que dice la página de un marco, que ya se sabe que es suya.
    pub(super) fn kid_heard(&mut self, id: u32, tab: u32, g: u32, m: Out) {
        let front = self.tabs.get(self.cur).map(|t| t.id); let typing = self.split.edit.is_some_and(|e| (e.0, e.1, e.2) == (id, tab, g)); let Some(k) = self.split.kids.l.iter().find(|k| k.id == tab) else { return }; let (o, clip) = self.place(k); let front = front == Some(k.tab); let over = self.split.kids.over == tab; let pressed = self.split.kids.focus == tab && self.lately(); let pane = self.split.farm.as_ref().and_then(|f| f.procs.iter().find(|p| p.id == id)?.pane.clone()); let Some(k) = self.split.kids.get(tab) else { return };
        match m {
            Out::State((_, false, _)) => self.loaded(tab), Out::Nap(_) => { k.away = None; k.asked = false; } Out::Nav((u, post, _)) => self.steer(tab, &u, post, (tab, g)),
            Out::Push((u, _, _, _)) => if let Some(a) = k.away.as_mut().filter(|a| net::twin(&u, &a.url)) { a.url = u; } Out::Hop((u, _, _)) => if let Some(a) = k.away.as_mut().filter(|a| bare(&u) == bare(&a.url)) { a.url = u; }
            Out::Open((u, fore)) => if web(&u) && front && pressed && k.allow & POPUPS != 0 { let from = k.away.as_ref().map_or(Default::default(), |a| (a.url.clone(), a.public)); self.asker = from; self.open(&u, fore); if fore { self.acted = None; } }, Out::Files((n, s, many)) => if front && pressed { let u = k.away.as_ref().map_or(String::new(), |a| a.url.clone()); self.page_picks((id, tab, g), n, &s, many, &u); } Out::Save(s) => if front && k.allow & SAVES != 0 { if let Some((page, public)) = k.away.as_ref().map(|a| (a.url.clone(), a.public)) { if !pressed { self.acted = None; } self.page_saves(s, page, public); } },
            Out::Frame((no, a, b)) => if front && k.near && pane.as_ref().is_some_and(|p| p.is(no)) { k.pic = pane; if let Some(p) = self.split.farm.as_mut().and_then(|f| f.procs.iter_mut().find(|p| p.id == id)) { p.wet = true; } let (a, b) = (a.saturating_add(o.1).max(clip[1]), b.saturating_add(o.1).min(clip[3])); if a < b && clip[0] < clip[2] { self.cmd(Cmd::Rows(a, b)); } }
            Out::Caret(c) => if front && self.aim() == Some((tab, g)) { let c = c.map(|(x, y, h)| (x.saturating_add(o.0), y.saturating_add(o.1), h.clamp(1, 1 << 12))).filter(|c| trim(clip, c.0, c.1, 1, c.2).is_some()); self.caret_by = Some((tab, g)); self.caret_to(c); }
            Out::Shape(c) => { k.shape = c; if over && self.cursor != c { self.cursor = c; self.cmd(Cmd::Shape(c)); } } Out::Spare((d, m)) if m.ctrl => if front && !d.is_nan() { self.zoom_to(if d > 0. { self.zoom * 1.1 } else { self.zoom / 1.1 }); }, Out::Spare((d, m)) => { let up = k.up; self.tell_page(up, In::Spill((d, m))); }
            Out::Edit((no, Some(mut e))) => if front && pressed { if let Some(r) = trim(clip, e.x.saturating_add(o.0), e.y.saturating_add(o.1), e.w, e.h) { [e.x, e.y, e.w, e.h] = r; self.split.kids.size = (e.w, e.h); self.write_in((id, tab, g, no), *e); } } Out::Edit((_, None)) => if typing { self.split.edit = None; self.cmd(Cmd::Edit(None)); self.cmd(Cmd::FocusView); } Out::Place((x, y)) => if typing { let (x, y, (w, h)) = (x.saturating_add(o.0), y.saturating_add(o.1), self.split.kids.size); if trim(clip, x, y, w, h) == Some([x, y, w, h]) { self.cmd(Cmd::Place(x, y)); } else { self.end_edit(); } }
            Out::Retype((was, s, at)) => if typing && was == self.typed { self.typed.clone_from(&s); self.cmd(Cmd::Retype(s, at)); }
            Out::Menu((mut items, x, y)) => if front && pressed && trim(clip, x.saturating_add(o.0), y.saturating_add(o.1), 1, 1).is_some() { items.truncate(1000); self.menu = None; self.hub.menu = None; self.cmd(Cmd::Menu { items, x: x.saturating_add(o.0), y: y.saturating_add(o.1) }); }
            Out::Right((link, img, text, sel)) => if front && pressed { let u = k.away.as_ref().map_or(String::new(), |a| a.url.clone()); self.menu_for(link, img, text, sel, &u); } Out::Full(on) => self.full_ask((tab, g), on, front && pressed), Out::Tie(on) => self.tie_ask((tab, g), on, front && pressed), Out::Copy(s) => if front && pressed { self.page_copies(s); } Out::Print(n) => if front && pressed { let u = k.away.as_ref().map_or(String::new(), |a| a.url.clone()); self.page_prints((id, tab, g), n, "", &u); }
            _ => {}
        }
    }
    /// Los marcos que se ven, en el orden en que se ponen: primero el de más arriba, y cada uno antes que los que lleva dentro.
    pub(super) fn layers(&self, up: (u32, u32), o: &mut Vec<Layer>) {
        let mut l: Vec<&Kid> = self.split.kids.l.iter().filter(|k| k.up == up && k.near).collect(); l.sort_by_key(|k| std::cmp::Reverse(k.rank));
        for k in l { let (at, clip) = self.place(k); let flat = !self.split.kids.l.iter().any(|c| c.up.0 == k.id); o.push(Layer { pane: k.pic.clone(), at, clip, bg: k.spot.bg, flat }); if let Some(a) = &k.away { self.layers((k.id, a.gen_), o); } }
    }
    /// Lo que hace la persona va a la página de la pestaña, que sabe qué tiene en cada punto; si es un marco, lo dice (`into`) y se le pasa a él. Mientras no suelte el botón, todo es del marco en el que lo apretó.
    pub(super) fn act(&mut self, kind: u8, x: i32, y: i32, b: u8, m: Mods, d: f32) -> bool {
        let Some(id) = self.tabs.get(self.cur).filter(|t| t.away.is_some()).map(|t| t.id) else { return false }; let ks = &mut self.split.kids; let how = b & 15; if kind == 1 { ks.focus = 0; ks.grab = 0; } if kind == 4 && matches!(how, hands::DOWN | hands::TAP) { if how == hands::DOWN && b < 16 { ks.grab = 0; } ks.focus = ks.grab; } let grab = ks.grab; if grab != 0 && kind != 3 { if kind == 2 || kind == 4 && b < 16 && matches!(how, hands::TAP | hands::LOST | hands::LIFT) { ks.grab = 0; } if let Some(k) = self.split.kids.l.iter().find(|k| k.id == grab) { let o = self.place(k).0; self.poke(grab, kind, x - o.0, y - o.1, b, m, d); return true; } } self.poke(id, kind, x, y, b, m, d); true
    }
    fn poke(&mut self, id: u32, kind: u8, x: i32, y: i32, b: u8, m: Mods, d: f32) {
        let Some((page, _)) = self.face(id) else { return }; if kind != 0 && self.split.kids.l.iter().any(|k| k.up == page) { let l = &mut self.split.kids.acts; if l.len() > 60 { l.pop_front(); } l.push_back((id, kind, x, y, b, m, d)); }
        self.tell_page(page, match kind { 0 => In::Move((x, y)), 1 => In::Press((x, y, b, m)), 2 => In::Click((x, y, b, m)), 4 => In::Finger((b, x, y, d, m)), _ => In::Wheel((d, m)) });
    }
    /// Una página dice que algo de lo que se le ha contado es cosa de uno de sus marcos. Solo vale para lo que ha hecho la persona de verdad, y una vez.
    pub(super) fn into(&mut self, me: (u32, u32), node: Id, kind: u8, x: i32, y: i32) {
        let to = self.split.kids.l.iter().find(|k| k.up == me && k.node == node).map(|k| (k.id, k.spot.x, k.spot.y, k.shape));
        if kind == 0 { let new = to.map_or(if me.0 < KID { 0 } else { me.0 }, |t| t.0); let old = std::mem::replace(&mut self.split.kids.over, new); if old != new { if old != 0 && old != me.0 { if let Some((p, _)) = self.face(old) { self.tell_page(p, In::Leave(())); } } let c = to.map(|t| t.3).or(self.split.kids.get(new).map(|k| k.shape)).or(self.split.kids.plain).unwrap_or(Cursor::Arrow); if c != self.cursor { self.cursor = c; self.cmd(Cmd::Shape(c)); } } }
        let Some((id, ox, oy, _)) = to else { return }; let (x2, y2) = (x.saturating_sub(ox), y.saturating_sub(oy)); if kind == 0 { return self.poke(id, 0, x2, y2, 0, Mods::default(), 0.); }
        let l = &mut self.split.kids.acts; let Some(i) = l.iter().position(|a| a.0 == me.0 && a.1 == kind && (kind == 3 || (a.2, a.3) == (x, y))) else { return }; let Some(a) = l.remove(i) else { return }; if kind == 1 { self.split.kids.focus = id; if a.4 == 0 { self.split.kids.grab = id; } } if kind == 2 { self.split.kids.grab = 0; } if kind == 4 { let how = a.4 & 15; if how == hands::DOWN { self.split.kids.grab = id; } if how == hands::TAP { self.split.kids.focus = id; } } self.poke(id, kind, x2, y2, a.4, a.5, a.6);
    }
    /// A quién van las teclas: al último marco en el que se ha pulsado o, si no, a la página de la pestaña.
    pub(super) fn aim(&self) -> Option<(u32, u32)> { let t = self.tabs.get(self.cur)?; let k = self.split.kids.l.iter().find(|k| k.id == self.split.kids.focus && k.tab == t.id).and_then(|k| Some((k.id, k.away.as_ref()?.gen_))); k.or(Some((t.id, t.away.as_ref()?.gen_))) }

    // ---------- la web ----------
    /// Le cuenta a la ventana qué quiere la página en sus marcos, si ha cambiado.
    pub(super) fn wishes(&mut self, l: &crate::wire::Link, i: usize) {
        let t = &mut self.tabs[i]; let (id, g) = (t.id, t.page_gen); let Some(p) = t.page.as_mut().filter(|p| p.nest_ver != p.dom.ver) else { return }; p.nest_ver = p.dom.ver; let on: Vec<Id> = p.dom.page().filter(|&n| is!(p.dom.n[n].tag, "iframe") && (!p.dom.blank(n) || p.led.contains(&n)) && !p.gone.contains(&n)).take(CROWD).collect(); if on.is_empty() && p.nest.is_empty() { return; } let (mut any, mut here, mut lost) = (false, vec![], vec![]);
        p.nest.retain(|n, x| { let ok = on.contains(n); if !ok { any = true; if *x != Inner::default() { l.send(id, g, Out::Inner((*n, None))); } } ok });
        for n in on {
            let d = &p.dom; let at = d.doc_of(n); let (me, csp) = (p.url_of(at), p.csp_of(at)); let mut under = vec![]; let mut o = at; while o != DOC { under.push(p.url_of(o).to_string()); o = d.host(o).map_or(DOC, |f| d.doc_of(f)); } let sand = d.attr_opt(n, a!("sandbox")).map(|s| s.text()); let doc = d.attr_opt(n, a!("srcdoc")).map(|s| s.text()); let led = p.led.contains(&n) && (doc.is_some() || d.blank(n)); let doc = doc.filter(|_| !led); let mut x = Inner { home: p.houses(n), under, url: if doc.is_some() || led { String::new() } else { p.link_of(n, d.attr(n, a!("src"))) }, csp: String::new(), name: d.attr(n, a!("name")).text(), doc, sand, full: d.has(n, a!("allowfullscreen")) || d.has(n, a!("webkitallowfullscreen")) || d.attr(n, a!("allow")).has(b"fullscreen") }; x.csp = if x.doc.is_some() { csp.text() } else { csp.hand(me, &x.url, &d.attr(n, a!("allow")).text()) }; x.full &= csp.may("fullscreen", me) && (x.doc.is_some() || csp.may("fullscreen", &x.url));
            let bad = !led && x.doc.is_none() && (!web(&x.url) || !csp.url("frame", &upgrade(&p.url, x.url.clone()), false)); let url = std::mem::take(&mut x.url); if bad { x = Inner::default(); } else { x.url = url.clone(); } let was = p.nest.get(&n); if was == Some(&x) { continue; } if x.home && let Some(s) = &x.doc { if was.is_some_and(|w| w.doc.is_none() && *w != Inner::default()) { l.send(id, g, Out::Inner((n, None))); } here.push((n, s.clone())); } else if bad { lost.push(n); if web(&url) { p.note(format!("Marco bloqueado: la propia web lo prohíbe (CSP). {url}")); } } else { l.send(id, g, Out::Inner((n, Some(Box::new(x.clone()))))); } p.nest.insert(n, x); any = true;
        }
        if any { p.holes.clear(); p.spots.clear(); self.cmd(Cmd::View); } for n in lost { self.at_last(i, n); }
        for (n, s) in here { let Some(p) = &self.tabs[i].page else { return }; let d = p.dom.doc_of(n); let c = Site { url: "about:srcdoc".into(), base: p.base_of(d).into(), cs: UTF8, mime: String::new(), csp: p.csp_of(d).clone() }; self.lodge(i, n, Some((c, s.into_bytes()))); }
    }
    /// Lo que iba a ir en un marco ya ha cargado, o no va a cargar: la página deja de esperarlo.
    pub(super) fn at_last(&mut self, i: usize, n: Id) { if self.tabs[i].page.as_mut().is_some_and(|p| { p.due.remove(&n); p.nest.contains_key(&n) }) { self.js_do(i, |v| v.fire_at(n, "load")); } }
    /// Ha llegado a un marco un documento que se queda en la página, o uno que no: entonces el que hubiera se quita.
    pub(super) fn guest_in(&mut self, i: usize, n: Id, t: Option<Box<Trip>>) {
        let Some(p) = &self.tabs[i].page else { return }; let got = t.map(|t| { let (b, cs, mime) = plain(t.body, &t.ctype, Some(p.cs_of(p.dom.doc_of(n)))); let mut c = Csp::new(&t.url); c.add(&t.csp, false); (Site { base: t.url.clone(), url: t.url, cs, mime, csp: c.into() }, b) }); self.lodge(i, n, got);
    }
    fn lodge(&mut self, i: usize, n: Id, got: Option<(Site, Vec<u8>)>) {
        if self.tabs[i].page.as_ref().is_none_or(|p| !p.nest.contains_key(&n) || !p.dom.attached(n)) { return; } Page::lodge(&mut self.tabs[i].page, n, got); self.cmd(Cmd::View);
        let Some(p) = &mut self.tabs[i].page else { return }; if p.has_js() { return self.js(i, 8); } p.sync_sheets(); let l = p.dom.guest(n).map_or(vec![], |g| p.dom.all(g).filter(|&n| is!(p.dom.n[n].tag, "img" | "iframe")).collect()); self.want_css(i, false); self.screen(i, l);
    }
    /// Lleva un marco de la página a otra dirección, aunque hasta ahora no hubiera nada en él.
    pub(super) fn herd(&mut self, i: usize, n: Id, url: &str, post: &[u8]) {
        let Some(p) = self.tabs.get_mut(i).and_then(|t| t.page.as_mut()) else { return }; if !is!(p.dom.n[n].tag, "iframe") || !p.dom.attached(n) { return; }
        if let Some(g) = p.dom.guest(n).filter(|_| post.is_empty() && url.contains('#')) && let Some(s) = p.dom.sites.get_mut(&g).filter(|s| bare(&s.url) == bare(url)) { let from = std::mem::replace(&mut s.url, url.into()); if from != url { self.js_do(i, |v| web::hopped(v, g, &from)); } return; }   // solo cambia lo de detrás de la almohadilla
        if !p.csp_of(p.dom.doc_of(n)).url("frame", &upgrade(&p.url, url.into()), false) { p.note(format!("Marco bloqueado: la propia web lo prohíbe (CSP). {url}")); return; } let Some(l) = link() else { return };
        if p.nest.get(&n).is_none_or(|x| *x == Inner::default() || (x.home && x.doc.is_some())) { p.led.insert(n); p.nest_ver = !p.dom.ver; } if p.houses(n) { p.due.insert(n); } self.wishes(&l, i); self.tell_out(i, Out::Steer((0, n, url.into(), post.into())));
    }
    /// Y dónde está cada uno. Va siempre justo delante del dibujo en el que se han dejado los huecos.
    pub(super) fn point_out(&mut self, l: &crate::wire::Link) {
        if self.t().page.as_ref().is_none_or(|p| p.nest.is_empty()) || !self.ensure() { return; } let (vw, vh) = (self.vw, self.vh); let t = self.t(); let (id, g, sx, sy) = (t.id, t.page_gen, t.sx, t.sy); let Some(p) = &mut t.page else { return };
        let mut f = Finder { l: &p.lay, st: &p.sty.v, dom: &p.dom, on: vec![], z: 1., o: (0., 0.) }; if !p.lay.b.0.is_empty() { Walk::new(&p.lay, &p.sty.v, [0, 0, vw, vh], [0.; 2], p.env.vh).go(&mut f, -sx, -sy); } let seen = f.on; p.holes = seen.iter().filter(|s| p.dom.guest(s.0).is_none() && p.nest.get(&s.0).is_some_and(|x| *x != Inner::default())).map(|s| s.0).collect(); let mut o = vec![];
        for &n in p.nest.keys().filter(|n| !p.holes.contains(n)) { let [x, y, w, h] = p.lay.pos(n).unwrap_or([sx, sy, 0., 0.]); o.push(Spot { node: n, x: (x - sx) as i32, y: (y - sy) as i32, w: w as i32, h: h as i32, ..Default::default() }); } o.sort_by_key(|s| s.node);
        for (n, [x, y, w, h], c, zoom) in seen { if !p.holes.contains(&n) { continue; } let bg = p.dom.way(n).skip(1).find_map(|k| { let s = p.sty.of.get(k as usize)?[0]; let c = p.sty.v.get(s as usize)?.bg; (c >> 24 == 255).then_some(c) }).unwrap_or(p.back); o.push(Spot { node: n, x: round(x), y: round(y), w: round(x + w) - round(x), h: round(y + h) - round(y), clip: (c[0], c[1], c[2], c[3]), bg, zoom }); }
        if o != p.spots { l.send(id, g, Out::Spots(o.clone())); p.spots = o; }
    }
    /// Deja los huecos: la franja se pinta otra vez con ellos en blanco en lugar de en negro, y lo que cambia es lo que se ve por ellos. Así da igual lo que la página ponga encima, por transparente o redondeado que sea.
    pub(super) fn carve(p: &mut Page, c: &mut Canvas, sx: f32, sy: f32, y: i32) {
        for q in &mut c.px { *q &= 0xFF_FFFF; } let l: Vec<Rect> = p.spots.iter().filter(|s| p.holes.contains(&s.node)).map(|s| { let k = s.clip; [k.0.max(0), (k.1 - y).max(0), k.2.min(c.w), (k.3 - y).min(c.h)] }).filter(|r| r[2] > r[0] && r[3] > r[1]).collect(); let Some(&u) = l.first() else { return }; let u = l.iter().fold(u, |u, r| [u[0].min(r[0]), u[1].min(r[1]), u[2].max(r[2]), u[3].max(r[3])]);
        let Some(mut z) = Canvas::new(u[2] - u[0], u[3] - u[1]) else { return }; p.hole = 0xFFFF_FFFF; paint_page(p, &mut z, sx + u[0] as f32, sy, (y + u[1]) as f32); p.hole = 0xFF00_0000;
        for r in l { for j in r[1]..r[3] { let b = z.row(j - u[1], r[0] - u[0], r[2] - u[0]); for (d, w) in c.row(j, r[0], r[2]).iter_mut().zip(b) { *d = *d & 0xFF_FFFF | (*w >> 8 & 255).saturating_sub(*d >> 8 & 255) << 24; } } }
    }
    /// Si lo que hay en ese punto es un marco, se lo dice a la ventana: es cosa suya.
    pub(super) fn inside(&mut self, n: Id, kind: u8, x: i32, y: i32) -> bool {
        let Some(l) = link() else { return false }; let t = &self.tabs[self.cur]; let Some(p) = &t.page else { return false }; let hit = !self.held && n != NONE && p.holes.contains(&n); if hit { l.send(t.id, t.page_gen, Out::Into((n, kind, x, y))); } else if kind == 0 && self.split.within { l.send(t.id, t.page_gen, Out::Into((NONE, 0, x, y))); } if kind == 0 { self.split.within = hit; } hit
    }
    pub(super) fn tell_out(&self, i: usize, m: Out) { if let (Some(l), Some(t)) = (link(), self.tabs.get(i)) { l.send(t.id, t.page_gen, m); } }
    /// Un enlace o un formulario de donde está el nodo `from` para otra página: el marco en el que está, la que contiene a esta, la primera de todas, o uno de sus marcos. Dice si lo ha llevado.
    pub(super) fn aimed(&mut self, i: usize, from: Id, name: &str, url: &str, post: &[u8]) -> bool {
        if link().is_none() { return false; } let Some(p) = self.tabs.get(i).and_then(|t| t.page.as_ref()) else { return false }; let (kin, mine) = (p.kin.as_ref(), p.dom.frame_of(from)); let mut out = |to: Option<u32>| to.map(|to| self.tell_out(i, Out::Steer((to, NONE, url.into(), post.into())))).is_some();
        let n = match &name.to_ascii_lowercase()[..] { "_blank" => return false, "" | "_self" => mine, "_top" => return out(kin.map(|k| k.top)), "_parent" => match mine { Some(f) => p.dom.frame_of(f), None => return out(kin.map(|k| k.up)) }, _ => p.dom.page().find(|&n| is!(p.dom.n[n].tag, "iframe") && p.dom.attr(n, a!("name")) == name.as_bytes()) };
        n.map(|n| self.herd(i, n, url, post)).is_some()
    }
    /// El tamaño de las páginas es cosa de la ventana: se le pide, si no es este su proceso.
    pub(super) fn tell_zoom(&self, d: f32) -> bool { let (Some(l), Some(t)) = (link(), self.tabs.get(self.cur)) else { return false }; l.send(t.id, t.page_gen, Out::Spare((d, Mods { ctrl: true, ..Default::default() }))); true }
    /// Rueda o tecla que no ha movido nada: que mueva la página de fuera.
    pub(super) fn spare(&mut self, was: f32, d: f32, m: Mods) { let Some(l) = link() else { return }; let t = &self.tabs[self.cur]; if t.page.as_ref().is_some_and(|p| p.kin.is_some()) && t.sy == was && d != 0. { l.send(t.id, t.page_gen, Out::Spare((d, m))); } }
}
/// Pone una página en un marco como si acabara de llegar de internet.
#[cfg(test)] impl App { pub(super) fn test_kid(&mut self, id: u32, url: &str, heads: &[(&str, &str)], body: &str) { let (g, _) = self.renew(id).unwrap(); let k = self.split.kids.get(id).unwrap(); k.asked = true; let req = Request { url: url.into(), tab: id, page_gen: g, kind: Kind::Frame, top: k.top.clone(), ..Default::default() }; self.test_response(Response { req, url: url.into(), ctype: "text/html".into(), body: body.into(), status: 200, heads: heads.iter().map(|h| (h.0.into(), h.1.into())).collect(), ..Default::default() }); self.sync(); } }
/// El trozo de una caja (esquina y medidas) que cae en el hueco de un marco: fuera de él no puede abrir nada, que podría pasar por algo de la página de fuera.
fn trim(c: Rect, x: i32, y: i32, w: i32, h: i32) -> Option<[i32; 4]> { let (a, b) = (x.max(c[0]), y.max(c[1])); let (w, h) = (x.saturating_add(w).min(c[2]).saturating_sub(a), y.saturating_add(h).min(c[3]).saturating_sub(b)); (w > 0 && h > 0).then_some([a, b, w, h]) }
/// ¿Quiere una página que la metan dentro de esas otras? Lo dice con `frame-ancestors` o, si no, con la cabecera de antes.
fn welcome(r: &Response, csp: &str, up: &[String]) -> bool {
    let mut c = Csp::new(&r.url); c.add(csp, false); if c.names("frame-ancestors") { return up.iter().all(|u| c.url("frame-ancestors", u, false)); }
    let l: Vec<String> = r.heads.iter().filter(|h| h.0 == "x-frame-options").flat_map(|h| h.1.split(',')).map(|s| s.trim().to_ascii_lowercase()).collect(); !l.iter().any(|s| s == "deny") && (!l.iter().any(|s| s == "sameorigin") || up.iter().all(|u| net::origin(u) == net::origin(&r.url)))
}
/// Busca los marcos que se ven, en el orden en que se pintan.
// límite: los que están girados o deformados con `transform` no se ven; los que solo están agrandados o encogidos, sí
struct Finder<'a> { l: &'a Lay, st: &'a [crate::css::Style], dom: &'a crate::html::Dom, on: Vec<(Id, [f32; 4], Rect, f32)>, /** dentro de una caja cambiada de tamaño: cuánto, y dónde cae el punto 0, 0 */ z: f32, o: (f32, f32) }
pub(super) fn hollow(k: &Bx, x: f32, y: f32) -> [f32; 4] { [x + k.bd[3] + k.p[3], y + k.bd[0] + k.p[0], k.w - k.bd[1] - k.bd[3] - k.p[1] - k.p[3], k.h - k.bd[0] - k.bd[2] - k.p[0] - k.p[2]] }
impl Eye for Finder<'_> {
    fn own(&mut self, b: Id, x: f32, y: f32, clip: Rect) { let k = &self.l.b[b]; if k.anon || k.ty != Ty::Img || !is!(self.dom.n[k.node].tag, "iframe") || !self.st[k.st as usize].i.visible { return; } let r = hollow(k, x, y); let c = inter(clip, r[0], r[1], r[2], r[3]); if c[2] > c[0] && c[3] > c[1] { let (z, (x, y)) = (self.z, self.o); let f = |v: i32, o: f32| round(o + v as f32 * z); self.on.push((k.node, [x + r[0] * z, y + r[1] * z, r[2] * z, r[3] * z], if z == 1. { c } else { [f(c[0], x), f(c[1], y), f(c[2], x), f(c[3], y)] }, z)); } }
    fn frag(&mut self, _: &Frag, _: f32, _: f32, _: Rect) {}
    fn group(&mut self, w: &Walk, _: Id, f: &Fx, (x, y): (f32, f32), clip: Rect, go: Go<Self>) {
        if f.op <= 0. { return; } if let Some(d) = f.slide() { return go(self, w, d, clip); } let m = f.m; let s = m[0]; if !(0.05..=8.).contains(&s) || (m[3] - s).abs() > 1e-3 * s || m[1].abs() + m[2].abs() > 1e-4 { return; }
        let (a, b) = (x * (1. - s) + m[4], y * (1. - s) + m[5]); let was = (self.z, self.o); (self.z, self.o) = (was.0 * s, (was.1.0 + was.0 * a, was.1.1 + was.0 * b));
        let c = [(clip[0] as f32 - a) / s, (clip[1] as f32 - b) / s, (clip[2] as f32 - a) / s, (clip[3] as f32 - b) / s]; let c = [c[0].floor() as i32, c[1].floor() as i32, c[2].ceil() as i32, c[3].ceil() as i32]; go(self, &w.within(c, w.at), (0., 0.), c); (self.z, self.o) = was;
    }
}
