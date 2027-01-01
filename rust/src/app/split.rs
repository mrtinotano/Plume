//! Cada web en su propio proceso, y la conexión a internet en otro (`net::serve`). La ventana se queda con las cookies, lo que guardan los sitios y las extensiones; el proceso de una web,
//! que no tiene permiso para nada, la lee, la maqueta, ejecuta su JavaScript y la dibuja en una memoria compartida.
//! La ventana no se fía: un mensaje solo vale para las páginas de quien lo manda, su sitio lo sabe ella, y nunca se queda esperando a una web.
use super::*;
use crate::adblock::Adblock;
use crate::cookies;
use crate::ext::quote;
use crate::plat::Sheet;
use crate::wire::{Field, Inbox, Inject, Link, Trip, attend, link, pack};
use super::{ext_api::BACK, ext_ui::POP, kids::{KID, Kids, NOWHERE}};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{Receiver, Sender, SyncSender, sync_channel}};

/// Página que vive en otro proceso, vista desde la ventana.
pub(super) struct Away { pub proc_: u32, pub gen_: u32, pub url: String, pub public: bool, pub filter: bool, pub blocked: usize, pub busy: bool, /** extensiones que tienen una máquina en ella, por orden */ pub exts: Vec<Rc<Extension>>, /** la extensión de la que es la página entera */ pub own: Option<Rc<Extension>>, alive: Arc<AtomicBool> }
impl Away { pub fn new(proc_: u32, gen_: u32, url: &str, public: bool, filter: bool) -> Away { Away { proc_, gen_, url: url.into(), public, filter, blocked: 0, busy: true, exts: vec![], own: None, alive: Arc::new(AtomicBool::new(true)) } } }
impl Drop for Away { fn drop(&mut self) { self.alive.store(false, Ordering::Relaxed); } }
/// Quien crea los procesos y la memoria que comparten con la ventana. Cada web solo recibe la suya.
/// Pedir algo no espera nunca: el tubo se puede usar ya, aunque el proceso tarde en nacer, y la memoria llega después.
pub trait Nest { fn born(&mut self, id: u32) -> Option<wire::Pipe>; /** pide memoria para tantos píxeles, con un número */ fn sheet(&mut self, id: u32, px: usize, no: u32); /** la que ya está: su número y cómo la conocen la ventana y ese proceso */ fn ready(&mut self) -> Option<(u32, u64, u64)>; /** pide el proceso de la tarjeta gráfica de una web (falso: no hay) */ fn card(&mut self, _id: u32) -> bool { false } /** el que ya está: de qué web, y los números con los que ella lo conoce */ fn dealt(&mut self) -> Option<(u32, u64, u64)> { None } fn kill(&mut self, id: u32); /** la llave de lo que se guarda en el disco */ fn key(&mut self) -> Option<[u8; 32]> { None } /** pide un archivo nuevo en Descargas para esa descarga; falso: aquí no se puede */ fn store(&mut self, _id: u32, _name: &str) -> bool { false } /** ya está entero, o ya no hace falta */ /** apuntarse en Windows, o poner los accesos directos; 0: solo decir cómo está */ fn setup(&mut self, _what: u8) {} /** que la persona demuestre a Windows que es la dueña de la cuenta; falso: no se puede preguntar */ fn prove(&mut self) -> bool { false } fn shelve(&mut self, _id: u32, _ok: bool) {} /** lo enseña en su carpeta */ fn show(&mut self, _id: u32) {} /** pregunta a la persona por archivos para esa web (0: la propia ventana): qué admite, si son varios, y para quién */ fn pick(&mut self, _no: u32, _web: u32, _filter: &str, _many: bool, _who: &str) -> bool { false } /** pregunta con qué impresora: para esa web (0: la propia ventana), qué se imprime y de quién es */ fn print(&mut self, _no: u32, _web: u32, _what: &str, _who: &str) -> bool { false } /** lo que ha contestado sobre los archivos */ fn filed(&mut self) -> Option<saves::Filed> { None } /** quien abre el proceso de la red, si lo hay */ fn dial(&mut self) -> Option<net::Dial> { None } /** lo mismo, para lo que está en la red de casa */ fn home(&mut self) -> Option<net::Dial> { None } /** la versión nueva ya está bajada: ¿vale? Y con `true`, que se ponga en cuanto se cierre la ventana; falso: aquí no se puede */ fn renew(&mut self, _leave: bool) -> bool { false } /** y el del sonido */ fn voice(&mut self) -> Option<net::Dial> { None } }
/// El dibujo de una web: `h` filas, desde la `oy`.
pub(super) struct Pane { sheet: Sheet, w: i32, h: i32, no: u32, oy: i32 }
impl Pane { pub fn is(&self, no: u32) -> bool { self.no == no } /** Los puntos de una fila, desde ese; los que no hay se quedan como estén. */ pub fn row(&self, x: i32, y: i32, to: &mut [u32]) { let y = y - self.oy; if x < 0 || x >= self.w || y < 0 || y >= self.h { return; } let n = to.len().min((self.w - x) as usize); self.sheet.get(y as usize * self.w as usize + x as usize, &mut to[..n]); } }
/// `wet`: ha mandado un dibujo que todavía no se ha visto, y no hará otro hasta entonces. `asked`: la memoria pedida para dibujar que aún no ha llegado: número, ancho, alto y desde qué fila.
pub(super) struct Proc { pub id: u32, pub site: String, out: Sender<Vec<u8>>, tabs: Vec<u32>, front: u32, view: Option<(f32, f32, i32, i32, u8)>, pub pane: Option<Rc<Pane>>, asked: Vec<(u32, (i32, i32, i32))>, pub wet: bool, /** el marco que lleva, si es para uno */ kid: u32, /** desde dentro de qué web se le ve: ver `Jar::room` */ top: String, /** lo que pesan los mensajes que aún no ha leído */ pub owed: usize, /** la persona no quiere oírlo */ hush: bool, /** hasta dónde puede crecer, si es una ventanita */ fit: (i32, i32, i32) }
impl Proc { /** Cómo se guarda lo de su sitio: dentro de otra web, cada uno tiene lo suyo aparte. */ fn shelf(&self) -> String { if self.top.is_empty() || net::site(&net::host(&self.site)) == self.top { self.site.clone() } else { format!("{} {}", self.top, self.site) } } pub fn say(&self, tab: u32, gen_: u32, m: In) { let _ = self.out.send(pack(tab, gen_, &m)); } }   // límite: cola sin límite; si una web se cuelga, solo se le acumulan los clics
pub(super) struct Farm { pub(super) nest: Box<dyn Nest>, pub(super) procs: Vec<Proc>, rx: Receiver<Inbox>, tx: SyncSender<Inbox>, last: u32 }
/// Lo que lleva cada lado. En la ventana: los procesos, el dibujo a la vista (y de qué pestaña y página es) y de quién es el cuadro de texto abierto.
/// En una web: dónde dibujar, si hay algo que dibujar, si lo último ya se ha visto, el número del cuadro de texto y lo que hay escrito en él según la ventana, y lo último que ha contado.
#[derive(Default)]
pub struct Split { pub(super) farm: Option<Farm>, pub(super) pic: Option<(u32, u32, Rc<Pane>)>, till: Option<Instant>, pub(super) edit: Option<(u32, u32, u32, u32)>, pane: Option<Pane>, want: bool, seen: bool, /** el dibujo anterior sigue en su sitio: se puede retocar solo un trozo */ pub(super) part: bool, field: u32, heard: String, said: HashMap<u32, (u32, String, bool, usize)>, shape: Option<Cursor>, /** los marcos; en una web, si el ratón está sobre uno, el color de detrás de ella y quién la contiene */ pub(super) kids: Kids, pub(super) within: bool, /** cuántas páginas sin sitio ni archivo ha habido */ loose: u32, base: u32, pub(super) kin: Option<wire::Kin>, /** en el proceso de una extensión: cuál de sus páginas es el guion de fondo, lo que ha contado de cada una, hasta dónde puede crecer la ventanita y lo que ha pedido */ back: u32, rests: HashMap<u32, u8>, fit: Option<(i32, i32, i32)>, sized: (i32, i32) }
impl Split {
    /** El color de detrás de la página, si está dentro de otra; si no, blanco. */ pub(super) fn back(&self) -> u32 { if self.base == 0 { 0xFFFF_FFFF } else { self.base } }
    pub(super) fn on(&self) -> bool { self.farm.is_some() }
    pub(super) fn send(&self, id: u32, tab: u32, gen_: u32, m: In) { if let Some(p) = self.farm.as_ref().and_then(|f| f.procs.iter().find(|p| p.id == id)) { p.say(tab, gen_, m); } }
}
/// Lo que se sigue viendo lo de antes mientras lo nuevo dibuja, si es otra pestaña o si es otra página; y lo que vale una pulsación, que a una web ocupada puede llegarle tarde.
const HOLD: [Duration; 2] = [Duration::from_millis(150), Duration::from_secs(1)]; const LATELY: Duration = Duration::from_secs(5);
const LOG: usize = 1000;
/// Entre sus propias páginas, una extensión va adonde quiera.
fn its(to: &str, a: &Away) -> bool { a.own.is_some() && same_house(to, &a.url) }
/// De un archivo del disco se puede ir a otro, si pulsa la persona. Desde una web, nunca.
fn along(to: &str, from: &str) -> bool { to.starts_with("file:") && from.starts_with("file:") }
pub(super) fn cap(mut s: String, n: usize) -> String { if s.len() > n { let e = (0..=n).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0); s.truncate(e); } s }

impl App {
    // ---------- la ventana ----------
    /// Desde ahora, cada web en su proceso.
    pub fn split_by(&mut self, mut nest: Box<dyn Nest>) { if let Some(k) = nest.key() { let k = crate::kept::Kept::new(self.guard.dir.join("datos"), k); self.log.stars = k.stars(); self.net.vow(k.vows()); if self.bar.private { self.log.only = Some(k); } else { self.jar().fill(k.cookies()); self.kept = Some(k); } } if let Some(d) = nest.dial() { self.net.far(d); } if let Some(d) = nest.home() { self.net.casa(d); } if let Some(d) = nest.voice() { crate::sound::far(d); } let (tx, rx) = sync_channel(16); self.split.farm = Some(Farm { nest, procs: vec![], rx, tx, last: 0 }); }
    /// Proceso que lleva esa página de una pestaña, ya a la vista o cargando.
    pub(super) fn away_at(&self, i: usize, gen_: u32) -> Option<u32> { let t = self.peek(i)?; [&t.away, &t.coming].into_iter().flatten().find(|a| a.gen_ == gen_).map(|a| a.proc_) }
    /// Las páginas que tiene en otros procesos esa pestaña, marco, guion de fondo o ventanita: la que se ve y la que está llegando.
    pub(super) fn aways(&self, id: u32) -> impl Iterator<Item = &Away> { self.seats().filter(move |t| t.id == id).flat_map(|t| [&t.away, &t.coming]).chain(self.split.kids.l.iter().filter(move |k| k.id == id).map(|k| &k.away)).flatten() }
    /// Las pestañas, los guiones de fondo y la ventanita.
    fn seats(&self) -> impl Iterator<Item = &Tab> { self.tabs.iter().chain(self.hub.backs.iter().map(|b| &b.tab)).chain(self.hub.pop.iter().map(|p| &p.tab)) }
    /// La ventana no ha podido entrar en su caja, y nadie ha pedido abrirla fuera: que se sepa.
    pub fn loose(&mut self) { self.new_card(crate::app::ext_ui::Card { title: loc("La ventana ha quedado fuera de su caja").into(), text: loc("Windows no ha dejado crear la protección en la que vive esta ventana. Cada web sigue encerrada en la suya. Si vuelve a pasar, reinicia el equipo.").into(), stay: true, ..Default::default() }); }
    /// Le pasa algo a la web de delante, si vive en su proceso.
    pub(super) fn relay(&mut self, m: In) -> bool { let Some((id, a)) = self.tabs.get(self.cur).and_then(|t| Some((t.id, t.away.as_ref()?))) else { return false }; let mut to = (id, a.gen_); if matches!(m, In::Key(_) | In::Pick(_) | In::Typed(_) | In::Paste(_) | In::Pic(_)) { to = self.aim().unwrap_or(to); } self.tell_page(to, m); true }
    pub(super) fn lately(&self) -> bool { self.acted.is_some_and(|t| t.elapsed() < LATELY) }
    /// Un proceso nuevo, todavía de nadie.
    fn hatch(&mut self) -> Option<u32> {
        let f = self.split.farm.as_mut()?; f.last += 1; let id = f.last; let out = attend(id, f.nest.born(id)?, f.tx.clone())?; f.procs.push(Proc { id, site: String::new(), out, tabs: vec![], front: 0, view: None, pane: None, asked: vec![], wet: false, kid: 0, top: String::new(), owed: 0, hush: false, fit: (0, 0, 0) }); Some(id)
    }
    /// Al pedir una web nueva se prepara ya su proceso: nace mientras contesta el servidor.
    pub(super) fn warm_for(&mut self, url: &str) { let site = net::origin(url); if self.split.farm.as_ref().is_some_and(|f| web(url) && !f.procs.iter().any(|p| p.site.is_empty() || p.site == site)) { self.hatch(); } }
    /// El proceso de una web, de un archivo del disco o de una extensión (el de su guion de fondo y sus páginas; la ventanita va siempre en uno para ella): ninguno comparte el suyo con otro. Si no se puede crear, la página no se abre: jamás se mete en el de la ventana.
    pub(super) fn house(&mut self, url: &str) -> Option<u32> {
        let site = if web(url) || url.starts_with(net::EXT) { net::origin(url) } else if url.starts_with("file:") { format!("{NOWHERE} {}", bare(url).split('?').next().unwrap_or("")) } else { self.split.loose += 1; format!("{NOWHERE} {}", self.split.loose) }; let had = |s: &App, x: &str| s.split.farm.as_ref().and_then(|f| f.procs.iter().find(|p| p.site == x && p.kid == 0)).map(|p| p.id);
        if self.under.is_some() { let id = self.t().id; return self.hire(id, site, ""); } if let Some(id) = had(self, &site) { return Some(id); }
        let id = had(self, "").or_else(|| self.hatch())?; self.house_in(id, site, 0, ""); Some(id)
    }
    /// El proceso de un marco: siempre uno para él.
    pub(super) fn hire(&mut self, kid: u32, site: String, top: &str) -> Option<u32> { let had = self.split.farm.as_ref()?.procs.iter().find(|p| p.site.is_empty()).map(|p| p.id); let id = had.or_else(|| self.hatch())?; self.house_in(id, site, kid, top); Some(id) }
    /// Lo que tiene guardado un sitio, aunque sea de otra vez. Lo de una web dentro de otra, como sus cookies, solo dura lo que el navegador abierto.
    fn store(&mut self, shelf: &str) -> Rc<RefCell<crate::js::dom::Store>> {   // límite: lo de cada sitio visitado se queda en memoria hasta cerrar; si pesa, soltarlo al irse su proceso
        if let Some(s) = self.stores.get(shelf) { return s.clone(); } let mut s = crate::js::dom::Store::default(); if let Some(k) = self.kept.as_ref().filter(|_| lasting(shelf)) { for (a, k, v) in k.site(shelf) { s[a.min(2) as usize].insert(k, v); } } let s = Rc::new(RefCell::new(s)); self.stores.insert(shelf.into(), s.clone()); s
    }
    /// Olvida todas las sesiones y lo que han guardado los sitios. Las webs abiertas se quedan dormidas: lo tienen también en su memoria, y así no lo vuelven a mandar.
    pub(super) fn forget(&mut self) {
        for i in 0..self.tabs.len() { self.cancel(i); let t = &mut self.tabs[i]; if !web(&t.url) { continue; } if let Some(p) = t.page.take() { t.title.clone_from(&p.title); } (t.away, t.next, t.due, t.loading, t.nap) = (None, None, None, false, true); t.gen_ += 1; }
        self.sync(); self.jar().wipe(); self.net.vow(vec![]); self.stores.clear(); if let Some(k) = &self.kept { k.wipe(); } self.cmd(Cmd::Chrome);
    }
    /// Al cerrar: lo que quede por guardar va al disco.
    pub fn bye(&mut self) { self.past_tick(); self.ext_save(); self.keep_jar(); if let Some(k) = self.kept.as_ref().or(self.log.only.as_ref()) { k.now(); } }
    pub(super) fn keep_jar(&mut self) { if let Some(k) = &self.kept { let l = self.jar().changes(); if !l.is_empty() { k.bake(l); } if let Some(l) = self.net.vows() { k.vow(l); } } }
    /// Le dice a un proceso a qué sitio pertenece desde ahora, y le da lo que ese sitio tenía guardado.
    fn house_in(&mut self, id: u32, site: String, kid: u32, top: &str) {
        let Some(p) = self.split.farm.as_mut().and_then(|f| f.procs.iter_mut().find(|p| p.id == id)) else { return }; (p.kid, p.top, p.site) = (kid, top.into(), site.clone()); let shelf = p.shelf(); let kept = self.store(&shelf).borrow().iter().enumerate().flat_map(|(a, m)| m.iter().map(move |(k, v)| (a as u8, k.clone(), v.clone()))).collect(); let (names, complex) = self.guard.adb.general();
        if let Some(p) = self.split.farm.as_ref().and_then(|f| f.procs.iter().find(|p| p.id == id)) { p.say(0, 0, In::Start((site, kept, names, complex, crate::paint::index().to_string()))); }
    }
    /// Manda un documento al proceso de su web.
    pub(super) fn send_off(&mut self, i: usize, id: u32, mut trip: Trip, exts: Vec<(Rc<Extension>, Vec<Inject>)>) {
        let t = &mut self.tabs[i]; let (tab, g) = (t.id, t.gen_); (trip.hist, trip.posted, trip.sy) = (t.hist.len(), t.posted, t.hist.get(t.pos).map_or(0., |h| h.sy)); let (mut l, mut guests) = (vec![], vec![]); for (e, s) in exts { guests.push((e.guest(), s)); l.push(e); } trip.pack.exts = guests; let own = self.guard.exts.owner(&trip.url).cloned(); trip.own = own.as_ref().map(|e| (e.guest(), false)); let t = &mut self.tabs[i];
        t.coming = Some(Away { proc_: id, gen_: g, url: trip.url.clone(), public: trip.public, filter: trip.pack.filter, blocked: 0, busy: true, exts: l, own, alive: Arc::new(AtomicBool::new(true)) }); self.sync(); self.split.send(id, tab, g, In::Load(Box::new(trip)));
    }
    /// Lo que estaba cargando una pestaña ya no hace falta. Si es del mismo proceso que lo que se ve, puede que ya lo haya puesto.
    pub(super) fn cancel(&mut self, i: usize) { let t = &mut self.tabs[i]; let Some(c) = t.coming.take() else { return }; if t.away.as_ref().is_some_and(|a| a.proc_ == c.proc_) { let id = t.id; self.split.send(c.proc_, id, c.gen_, In::Stop(())); self.tabs[i].stale = Some(c); } }
    /// Pone a los procesos al día de cómo están las pestañas y la ventana, y acaba con los que ya no llevan ninguna.
    pub fn sync(&mut self) {
        if self.under.is_some() { return; } self.rezoom(); self.tend(); let Some(mut f) = self.split.farm.take() else { return }; let (w, h) = (self.vw.max(1), self.vh.max(1)); let view = (self.dpi, self.zoom, w, h, self.hidden as u8 | (crate::css::CALM.load(Ordering::Relaxed) as u8) << 1 | (crate::css::DARK.load(Ordering::Relaxed) as u8) << 2 | (hands::touch() as u8) << 3); let cur = self.tabs.get(self.cur).map_or(0, |t| t.id); let busy = self.tabs.iter().any(|t| t.loading) || self.split.kids.l.iter().any(|k| k.waits()); let lim = self.pop_max(); let mut k = 0;
        while k < f.procs.len() {
            let p = &mut f.procs[k]; let kid = self.split.kids.l.iter().find(|k| k.id == p.kid && k.away.as_ref().is_some_and(|a| a.proc_ == p.id)); let pop = self.hub.pop.as_ref().filter(|x| x.tab.id == p.kid && [&x.tab.away, &x.tab.coming].into_iter().flatten().any(|a| a.proc_ == p.id)); let now: Vec<u32> = if p.kid != 0 { kid.iter().map(|k| k.id).chain(pop.iter().map(|x| x.tab.id)).collect() } else { self.tabs.iter().chain(self.hub.backs.iter().map(|b| &b.tab)).filter(|t| [&t.away, &t.coming].into_iter().flatten().any(|a| a.proc_ == p.id)).map(|t| t.id).collect() }; for &t in p.tabs.iter().filter(|t| !now.contains(t)) { p.say(t, 0, In::Drop(())); } p.tabs = now;
            if p.tabs.is_empty() && !(busy && p.site.is_empty()) { let p = f.procs.swap_remove(k); f.nest.kill(p.id); continue; } k += 1; if p.tabs.is_empty() { continue; } let hush = self.hushed(kid.map_or(p.tabs[0], |k| k.tab)); if hush != p.hush { p.hush = hush; crate::sound::say(crate::sound::Say::Mute(p.id, hush)); }
            let front = match kid { Some(k) => if k.near { k.id } else { 0 }, None => if pop.is_some() { p.kid } else if p.tabs.contains(&cur) { cur } else { 0 } }; let (view, size) = match kid { None if let Some(x) = pop => ((view.0, 1., x.w, x.h, view.4), (x.w, (0, x.h))), Some(k) => { let (w, h) = (k.spot.w.clamp(1, 1 << 13), k.spot.h.clamp(1, 1 << 18)); ((view.0, view.1 * self.swell(k), w, h, view.4), (w, k.band(p.pane.as_ref().map(|x| x.oy), h, self.vh))) } None => ((view.0, self.zoom_site(&p.site), view.2, view.3, view.4), (w, (0, h))) }; let size = (size.0, size.1.1, size.1.0); if front == 0 && p.front != 0 { p.pane = None; p.wet = false; p.say(0, 0, In::Sheet((0, 0, 0, 0, 0))); } if p.view != Some(view) { p.view = Some(view); p.say(0, 0, In::View(view)); }
            if front != 0 && p.asked.last().map_or_else(|| p.pane.as_ref().is_none_or(|x| (x.w, x.h, x.oy) != size), |a| a.1 != size) { f.last += 1; p.asked.push((f.last, size)); f.nest.sheet(p.id, size.0 as usize * size.1 as usize, f.last); }
            if front != p.front { p.front = front; p.say(front, 0, In::Front(())); } if pop.is_some() && p.fit != lim { p.fit = lim; p.say(0, 0, In::Fit(lim)); }
        }
        self.split.farm = Some(f);
    }
    /// Lo que se está viendo de la web de delante.
    pub(super) fn picture(&self) -> Option<impl Fn(&mut Canvas, i32) + use<>> {
        self.tabs.get(self.cur)?.away.as_ref()?; let (id, g, p) = self.split.pic.as_ref()?; let p = p.clone(); let mut l = vec![]; self.layers((*id, *g), &mut l);
        Some(move |c: &mut Canvas, y: i32| { c.no_clip(); if p.w < c.w || y + c.h > p.h { c.fill(0., 0., c.w as f32, c.h as f32, 0xFFFF_FFFF); } let (n, cw) = (p.w.min(c.w) as usize, c.w as usize); for r in 0..c.h.min(p.h - y) { p.sheet.get(((y + r) * p.w) as usize, &mut c.px[r as usize * cw..][..n]); } let mut b = vec![]; for x in &l { x.lay(c, y, &mut b); } })
    }
    /// El dibujo ya está en la ventana: que haga el siguiente.
    pub(super) fn painted(&mut self) { let pics: Vec<*const Pane> = self.split.pic.iter().map(|p| Rc::as_ptr(&p.2)).chain(self.hub.pop.iter().filter_map(|p| p.pic.as_ref().map(Rc::as_ptr))).chain(self.split.kids.l.iter().filter_map(|k| k.pic.as_ref().map(Rc::as_ptr))).collect(); for p in self.split.farm.iter_mut().flat_map(|f| &mut f.procs).filter(|p| p.wet && p.pane.as_ref().is_some_and(|x| pics.contains(&Rc::as_ptr(x)))) { p.wet = false; p.say(0, 0, In::Painted(())); } }
    /// El dibujo de otra pestaña no se queda a la vista mucho rato, aunque la de delante no conteste.
    pub(super) fn split_tick(&mut self) -> Option<Duration> {
        let (cur, g) = self.tabs.get(self.cur).map_or((0, 0), |t| (t.id, t.page_gen)); let old = self.split.pic.as_ref().filter(|p| (p.0, p.1) != (cur, g)).map(|p| HOLD[(p.0 == cur) as usize]); let Some(hold) = old else { self.split.till = None; return None }; let d = self.split.till.get_or_insert_with(|| Instant::now() + hold).saturating_duration_since(Instant::now()); if !d.is_zero() { return Some(d); } self.split.pic = None; self.split.till = None; self.cmd(Cmd::View); None
    }
    /// Atiende lo que han mandado las webs. Por tandas: una que no pare de hablar no deja a la ventana sin contestar.
    pub fn split_in(&mut self) {
        self.saves_in();
        while let Some((id, a, b)) = self.split.farm.as_mut().and_then(|f| f.nest.dealt()) { self.split.send(id, 0, 0, In::Is((a != 0).then(|| [a.to_le_bytes(), b.to_le_bytes()].concat()))); }
        while let Some(f) = &mut self.split.farm { let Some((no, ours, its)) = f.nest.ready() else { break }; let p = f.procs.iter_mut().find_map(|p| p.asked.iter().position(|a| a.0 == no).map(|k| (k, p))); let Some((k, p)) = p else { Sheet::open(ours, 1, false); continue }; let (_, (w, h, oy)) = p.asked.drain(..=k).next_back().unwrap();
            p.say(0, 0, In::Sheet((its, w, h, no, oy))); let sheet = Sheet::open(ours, w as usize * h as usize, false); if let Some(sheet) = sheet.filter(|_| p.front != 0 && p.asked.is_empty()) { p.pane = Some(Rc::new(Pane { sheet, w, h, no, oy })); p.wet = false; } else { p.pane = None; p.say(0, 0, In::Sheet((0, 0, 0, 0, 0))); }
        }
        let t = Instant::now(); while t.elapsed() < Duration::from_millis(6) { let Some(Ok((id, m))) = self.split.farm.as_ref().map(|f| f.rx.try_recv()) else { return }; match m { Some((tab, g, m)) => self.heard(id, tab, g, m), None => self.lost(id) } } plat::wake();
    }
    /// Un proceso ha terminado sin que se lo pidieran: ha fallado, o decía cosas sin sentido.
    fn lost(&mut self, id: u32) {
        let Some(f) = &mut self.split.farm else { return }; let Some(k) = f.procs.iter().position(|p| p.id == id) else { return }; f.procs.swap_remove(k); f.nest.kill(id);
        for k in self.split.kids.l.iter_mut().filter(|k| k.away.as_ref().is_some_and(|a| a.proc_ == id)) { (k.away, k.pic) = (None, None); } self.cmd(Cmd::View);   // el hueco se queda vacío
        for b in self.hub.backs.iter_mut().filter(|b| b.tab.away.as_ref().is_some_and(|a| a.proc_ == id)) { b.rest = 3; } if self.hub.pop.as_ref().is_some_and(|p| [&p.tab.away, &p.tab.coming].into_iter().flatten().any(|a| a.proc_ == id)) { self.close_pop(); }
        if self.split.edit.is_some_and(|e| e.0 == id) { self.end_edit(); } const WHY: &str = "Esta página ha fallado. Las demás siguen funcionando: puedes volver a cargarla.";
        for i in 0..self.tabs.len() {
            let t = &mut self.tabs[i]; let is = |a: &Option<Away>| a.as_ref().is_some_and(|a| a.proc_ == id); if is(&t.stale) { t.stale = None; } let (on, soon) = (is(&t.away), is(&t.coming)); if on { t.away = None; }
            if soon { t.coming = None; let u = t.url.clone(); let b = error_page(&u, WHY); self.load(i, u, b, "text/html; charset=utf-8", String::new(), true); } else if on { self.fallen(i, WHY); }
        }
    }
    /// En el sitio de una página que ya no puede seguir, por qué.
    pub(super) fn fallen(&mut self, i: usize, why: &str) { let env = self.env(); let t = &mut self.tabs[i]; t.away = None; t.page = Some(Box::new(Page::new(&t.url, error_page(&t.url, why), env))); if i == self.cur { self.show_title(); self.cmd(Cmd::View); } else { self.cmd(Cmd::Chrome); } }
    /// Algo que dice una web. Lo que es de su sitio se mira con el sitio que le dio la ventana; lo demás, con la página de la que habla.
    fn heard(&mut self, id: u32, tab: u32, gen_: u32, m: Out) {
        let Some(site) = self.split.farm.as_ref().and_then(|f| f.procs.iter().find(|p| p.id == id)).map(|p| (p.site.clone(), p.shelf(), p.top.clone())).filter(|s| !s.0.is_empty()) else { return }; let (site, shelf, top) = site; let own = |u: &str| net::parse(u.as_bytes()).filter(|_| net::origin(u) == site); let is = |s: &App, r: Option<Vec<u8>>| s.split.send(id, 0, 0, In::Is(r));
        match m {
            Out::Keep((a, k, v)) => { if site.starts_with(NOWHERE) { return; } let s = self.store(&shelf); let (mut s, a) = (s.borrow_mut(), a.min(2) as usize); let m = &mut s[a]; let note = |k: Option<&String>, v: Option<&String>| if let Some(d) = self.kept.as_ref().filter(|_| a != 1 && lasting(&shelf)) { d.note(&shelf, (a as u8, k.cloned(), v.cloned())); }; let tell = |k: Option<&String>, v: Option<&String>| for p in self.split.farm.iter().flat_map(|f| &f.procs).filter(|p| a == 0 && p.id != id && p.shelf() == shelf) { p.say(0, 0, In::Keep((k.cloned(), v.cloned()))); }; match (k, v) { (Some(k), Some(v)) => { if m.iter().map(|e| e.0.len() + e.1.len()).sum::<usize>() + k.len() + v.len() <= crate::js::dom::QUOTA[a] { note(Some(&k), Some(&v)); tell(Some(&k), Some(&v)); m.insert(k, v); } } (Some(k), None) => { note(Some(&k), None); tell(Some(&k), None); m.remove(&k); } _ => { note(None, None); tell(None, None); m.clear(); } } return; }
            Out::Bake((u, c)) => { if let Some(u) = own(&u) { self.jar().room(&top, &u).set(&u, &c, false); } return; } Out::Cookie(u) => { let s = own(&u).map(|u| self.jar().room(&top, &u).seen(&u).into_bytes()); return is(self, s); }
            Out::Blocked((filter, l)) => { self.guard.ready(); let h = net::host(&site); let r: Vec<u8> = l.iter().map(|(u, k)| self.guard.blocked(u, &h, filter, *k) as u8).collect(); self.blocked += r.iter().filter(|&&b| b == 1).count(); return is(self, Some(r)); }
            Out::File((h, f)) => { let all = || self.seats().flat_map(|t| [&t.away, &t.coming]).flatten().filter(|a| a.proc_ == id); let its = |e: &&Rc<Extension>| e.host == h && e.on; let b = all().filter_map(|a| a.own.as_ref()).find(its).or_else(|| all().flat_map(|a| &a.exts).find(its).filter(|_| f.starts_with("_locales/"))).and_then(|e| e.read(&f)); return is(self, b); }
            Out::May(()) => { let s = self.bell_may(&site); return is(self, Some(s.into())); }
            Out::Card(()) => { if !self.split.farm.as_mut().is_some_and(|f| f.nest.card(id)) { is(self, None); } return; }
            Out::Word(q) => return self.talk_new(id, (tab, gen_), &site, q),
            Out::Mailed(n) => { if let Some(p) = self.split.farm.as_mut().and_then(|f| f.procs.iter_mut().find(|p| p.id == id)) { p.owed = p.owed.saturating_sub(n); } return; } Out::Fetch(q) => return self.fetch_for(id, tab, gen_, *q), Out::Say((who, n, op, b)) => { if self.aways(tab).any(|a| a.gen_ == gen_ && a.proc_ == id) { self.net.say((tab, gen_, who, n as usize), op, b); } return; }   // solo a lo suyo
            m if tab >= KID || matches!(m, Out::Inner(_) | Out::Spots(_) | Out::Into(_) | Out::Mail(_) | Out::Steer(_)) => {
                if self.has_page(id, tab, gen_) { let me = (tab, gen_); match m { Out::Inner((n, x)) => self.inner(me, n, x), Out::Spots(l) => self.spots(me, l), Out::Into((n, k, x, y)) => self.into(me, n, k, x, y), Out::Mail((to, n, want, s)) => self.mail(me, to, n, &want, s), Out::Steer((to, n, u, post)) => self.drive(me, to, n, &u, post), m => self.kid_heard(id, tab, gen_, m) } } return;
            }
            _ => {}
        }
        let mine = |a: &Option<Away>| a.as_ref().is_some_and(|a| a.proc_ == id && a.gen_ == gen_); let Some(i) = self.find(tab) else { return }; if i >= BACK { let ok = self.peek(i).is_some_and(|t| mine(&t.away)); return self.ext_heard(i, ok, id, tab, gen_, m); } let t = &mut self.tabs[i]; let front = i == self.cur;
        if let Out::Commit(title) = m {
            let new = mine(&t.coming); let Some(a) = (if new { t.coming.take() } else if mine(&t.stale) { t.stale.take() } else { None }) else { return }; if front { self.end_edit(); } let t = &mut self.tabs[i]; if t.away.as_ref().is_none_or(|o| net::host(&o.url) != net::host(&a.url)) { t.icon = None; } (t.page, t.next, t.stale, t.keep, t.sx, t.page_gen, t.title) = (None, None, None, None, 0., gen_, cap(title, LOG)); t.away = Some(a);
            if new { t.loading = false; t.due = None; if let Some(h) = t.hist.get_mut(t.pos) { h.doc = gen_; h.token = 0; t.sy = h.sy; } } if front { self.hover.clear(); self.show_url(); self.show_title(); } self.cmd(Cmd::Chrome); return;
        }
        if !mine(&t.away) { return; } let a = t.away.as_mut().unwrap(); let typing = self.split.edit.is_some_and(|e| (e.0, e.1, e.2) == (id, tab, gen_));
        match m {
            Out::Icon(b) => if b.len() == bar::ICON_LEN { t.icon = Some(b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()); self.cmd(Cmd::Chrome); },
            Out::State((s, busy, n)) => { (a.busy, a.blocked) = (busy, n); let s = cap(s, LOG); if s != t.title { t.title = s; if front { self.show_title(); } } self.cmd(Cmd::Chrome); }
            Out::Nap(s) => { t.title = cap(s, LOG); t.away = None; if front { let u = t.url.clone(); self.navigate(i, &u, vec![], false); } else { t.nap = true; self.cmd(Cmd::Chrome); } }
            Out::Nav((u, post, push)) => if web(&u) || its(&u, a) || along(&u, &a.url) && front && self.lately() { self.asks(i); self.navigate(i, &u, post, push); }, Out::Open((u, fore)) => if (web(&u) || its(&u, a) || along(&u, &a.url)) && front && self.lately() { self.asks(i); self.open(&u, fore); if fore { self.acted = None; } }, Out::Files((n, s, many)) => if front { let u = a.url.clone(); self.page_picks((id, tab, gen_), n, &s, many, &u); } Out::Save(s) => if front { let (page, public) = (a.url.clone(), a.public); self.page_saves(s, page, public); },
            Out::Travel(n) => if n != 0 { self.asks(i); self.travel(i, n); self.asker = Default::default(); }
            Out::Push((u, token, over, sy)) => if net::twin(&u, &a.url) { a.url.clone_from(&u); t.sy = sy.max(0.); if !t.loading { self.pushed(i, u, token, over); } }
            Out::Hop((u, push, sy)) => if bare(&u) == bare(&a.url) { a.url.clone_from(&u); t.sy = sy.max(0.); if !t.loading { let from = std::mem::replace(&mut t.url, u.clone()); if let Some(h) = t.hist.get_mut(t.pos) { h.sy = t.sy; if !push { h.url.clone_from(&u); } } if push && from != u { t.record(Entry { url: u, sy: 0., doc: gen_, token: 0 }); } if front { self.show_url(); } self.cmd(Cmd::Chrome); } }
            Out::Frame((no, a, b)) => if front { if let Some(p) = self.split.farm.as_mut().and_then(|f| f.procs.iter_mut().find(|p| p.id == id && p.pane.as_ref().is_some_and(|x| x.no == no))) { p.wet = true; let new = p.pane.clone().map(|x| (tab, gen_, x)); let on = |p: &Option<(u32, u32, Rc<Pane>)>| p.as_ref().map(|p| (p.0, p.1, Rc::as_ptr(&p.2))); let kept = on(&new) == on(&self.split.pic); self.split.pic = new; self.split.till = None; let a = a.clamp(0, (self.vh - 1).max(0)); self.cmd(if kept { Cmd::Rows(a, b.clamp(a + 1, a.max(self.vh) + 1)) } else { Cmd::View }); } }
            Out::Scroll((h, page, y)) => { t.sy = y.max(0.); let c = Cmd::Scroll(h, page, t.sy as i32); if front { self.cmd(c); } }
            Out::Shape(c) => if front { self.split.kids.plain = Some(c); if self.cursor != c && self.split.kids.over == 0 { self.cursor = c; self.cmd(Cmd::Shape(c)); } }
            Out::Caret(c) => if front && self.aim() == Some((tab, gen_)) { self.caret_by = Some((tab, gen_)); self.caret_to(c); }
            Out::Edit((no, Some(e))) => if front { let (role, at) = (e.login, [e.x, e.y, e.w, e.h]); self.write_in((id, tab, gen_, no), *e); self.offer(&site, role, at); } Out::Login((u, k)) => if front { self.login((id, tab), &site, u, k); }
            Out::Edit((_, None)) => if typing { self.split.edit = None; self.offer_shut(); self.cmd(Cmd::Edit(None)); self.cmd(Cmd::FocusView); } Out::Place((x, y)) => if typing { self.offer_to(x, y); self.cmd(Cmd::Place(x, y)); } Out::Retype((was, s, at)) => if typing && was == self.typed { self.typed.clone_from(&s); self.cmd(Cmd::Retype(s, at)); }   // si ya se ha escrito algo más, la web contestará también a eso
            Out::Menu((mut items, x, y)) => if front && self.lately() { items.truncate(LOG); self.menu = None; self.hub.menu = None; self.cmd(Cmd::Menu { items, x, y }); }
            Out::Right((link, img, text, sel)) => { let u = a.url.clone(); if front && self.lately() { self.menu_for(link, img, text, sel, &u); } } Out::Full(on) => { let ok = front && self.lately(); self.full_ask((tab, gen_), on, ok); } Out::Tie(on) => { let ok = front && self.lately(); self.tie_ask((tab, gen_), on, ok); } Out::Note(q) => { let ok = front && self.lately(); self.bell((tab, gen_), &site, q, ok); } Out::Copy(s) => if front { self.page_copies(s); } Out::Print(n) => if front { let (u, s) = (a.url.clone(), self.tabs[i].title.clone()); self.page_prints((id, tab, gen_), n, &s, &u); } Out::Found(n) => if front { self.find_told(n); }
            Out::Ext((who, req, op, l)) => self.ext_ask(i, who, req, &op, &l), Out::Done((who, n, how, s)) => self.ext_done(i, who, n, if how == "ok" { "ok" } else { "err" }, &s),
            Out::Log(mut l) => if front && self.peek.take().is_some_and(|t| t.elapsed() < Duration::from_secs(30)) { l.truncate(LOG * 2); l.extend(self.ext_log()); self.console = l; self.open_own("about:consola"); }
            _ => {}
        }
    }
    /// Algo que dice una extensión desde su guion de fondo o su ventanita. `mine`: es de la página que hay.
    fn ext_heard(&mut self, i: usize, mine: bool, id: u32, tab: u32, gen_: u32, m: Out) {
        match m {
            Out::Ext((who, req, op, l)) => if mine { self.ext_ask(i, who, req, &op, &l); }, Out::Done((who, n, how, s)) => if mine { self.ext_done(i, who, n, if how == "ok" { "ok" } else { "err" }, &s); },
            m if i != POP => if let Some(b) = self.hub.backs.get_mut(i - BACK).filter(|_| mine) { match m { Out::Rest(n) => b.rest = n.min(3), Out::Log(l) => b.note(l), _ => {} } }
            Out::Fit((w, h)) => { let (min, mw, mh) = self.pop_max(); if let Some(p) = self.hub.pop.as_mut().filter(|_| mine) { (p.w, p.h) = (w.clamp(min, mw), h.clamp(min, mh)); self.set_pop(); self.cmd(Cmd::View); } }
            Out::Frame((no, a, b)) => { let y = self.pop_off().1; if let (Some(x), Some(p)) = (self.hub.pop.as_mut().filter(|_| mine), self.split.farm.as_mut().and_then(|f| f.procs.iter_mut().find(|p| p.id == id && p.pane.as_ref().is_some_and(|x| x.no == no)))) { p.wet = true; let same = x.pic.as_ref().is_some_and(|o| o.no == no); x.pic.clone_from(&p.pane); let (a, b) = (a.clamp(0, x.h) + y, b.clamp(0, x.h) + y); self.cmd(if same && a < b { Cmd::Rows(a, b) } else { Cmd::View }); } }
            Out::Right(_) | Out::Full(_) | Out::Tie(_) | Out::Note(_) | Out::Login(_) | Out::Print(_) | Out::Caret(_) | Out::Found(_) | Out::Icon(_) | Out::Nap(_) | Out::Log(_) | Out::Rest(_) => {}   // en la ventanita no hay nada de eso
            m => { self.in_pop(|a| a.heard(id, tab, gen_, m)); }
        }
    }
    /// Abre el cuadro de texto que pide una web, en ese sitio de la ventana.
    pub(super) fn write_in(&mut self, who: (u32, u32, u32, u32), e: Field) { self.offer_shut(); if self.find_typing() || self.talk_typing() { return; } self.split.edit = Some(who); self.keys.field = e.password; self.typed.clone_from(&e.text); let (name, px, weight, italic) = e.font; let font = font_at(font_family(name.as_bytes()), px, weight, italic); self.cmd(Cmd::Edit(Some(Box::new(EditBox { x: e.x, y: e.y, w: e.w, h: e.h, text: e.text, multi: e.multi, password: e.password, max: e.max, lock: e.lock, cue: e.cue, font, fg: e.fg, bg: e.bg, login: 0 })))); }
    pub(super) fn jar(&self) -> std::sync::MutexGuard<'_, cookies::Jar> { self.net.jar.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Una petición de una web. Para quién es, desde qué página sale, si puede entrar en la red de casa y qué archivos de extensiones puede leer lo dice la ventana.
    fn fetch_for(&mut self, id: u32, tab: u32, gen_: u32, q: Request) {
        if !matches!(q.kind, Kind::Css | Kind::Img | Kind::Script | Kind::Xhr | Kind::Font | Kind::Media) { return; } let kid = self.split.kids.l.iter().find(|k| k.id == tab); let Some(a) = self.aways(tab).find(|a| a.gen_ == gen_ && a.proc_ == id) else { return }; let ext = match q.who { 0 => a.own.clone(), crate::page::CREW.. => None, n => match a.exts.get(n as usize - 1) { Some(e) => Some(e.clone()), None => return } };
        let url = upgrade(&a.url, q.url); let alien = q.kind == Kind::Script && ext.as_ref().is_some_and(|e| net::origin(&url) != net::origin(&e.url(""))); let free = q.who == 0 && web(&url) && ext.is_some_and(|e| e.may(&url));   // una página de extensión lee las webs que declara sin el permiso de ellas, también las de casa
        let csp = if (1..crate::page::CREW).contains(&q.who) { Default::default() } else { Arc::new(q.csp.at(&a.url)) };
        let req = Request { file: self.guard.exts.lend(&url, &a.url), free, num: 0, page: kid.map_or_else(|| a.url.clone(), |k| k.page()), top: kid.map_or(String::new(), |k| k.top.clone()), public: a.public && !free, csp, tab, page_gen: gen_, alive: Some(a.alive.clone()), url, ..q };
        if alien || self.guard.blocked(&req.url, &net::host(&a.url), a.filter, req.kind) { self.blocked += 1; self.split.send(id, tab, gen_, In::Got(Box::new(Response { url: req.url.clone(), error: net::STOPPED.into(), req, ..Default::default() }))); } else { self.net.fetch(req); }
    }

    // ---------- la web ----------
    /// Lleva una web en este proceso hasta que la ventana cierre. La pestaña 0 no existe: es la de delante cuando no lo está ninguna suya.
    pub fn live(mut self) {
        let Some(l) = link() else { return }; l.send(0, 0, Out::Shape(Cursor::Arrow)); self.tabs.push(Tab::default());   // saluda antes de recibir nada: si luego falla, será por la página y no porque aquí no se puedan crear procesos
        self.split.seen = true; let mut wait = Some(Duration::ZERO);
        while !l.shut.get() {
            let mut m = l.next(wait);
            while let Some((tab, g, x)) = m { let mut after = l.next(Some(Duration::ZERO)); if !skips((tab, &x), &mut after) { let _ = catch_unwind(AssertUnwindSafe(|| self.hear(&l, tab, g, x))); self.flush(&l); } m = after; }
            wait = catch_unwind(AssertUnwindSafe(|| self.run())).unwrap_or(None); self.report(&l); self.flush(&l); self.wishes(&l); self.grow(&l); self.draw(&l); self.flush(&l);
        }
    }
    fn slot(&mut self, id: u32) -> usize { if id == 0 { return 0; } self.tabs.iter().position(|t| t.id == id).unwrap_or_else(|| { self.tabs.push(Tab { id, ..Default::default() }); self.tabs.len() - 1 }) }
    fn hear(&mut self, l: &Link, tab: u32, g: u32, m: In) {
        let at = self.tabs.iter().position(|t| t.id == tab && t.page_gen == g && tab != 0); let front = at == Some(self.cur);
        match m {
            In::Start((site, kept, names, complex, fonts)) => { crate::paint::set_index(fonts); self.guard.asked = true; let mut s = crate::js::dom::Store::default(); for (a, k, v) in kept { s[a.min(2) as usize].insert(k, v); } self.stores.insert(site, Rc::new(s.into())); self.guard.adb = Adblock::of(names, complex); }
            In::View((dpi, zoom, w, h, how)) => { let hidden = how & 1 != 0; crate::css::CALM.store(how & 2 != 0, Ordering::Relaxed); self.paint_it(how & 4 != 0); if how & 8 != 0 { hands::set_touch(); } self.dpi = dpi; self.resize(w, w, h); self.cmd(Cmd::View); if zoom != self.zoom { self.set_zoom(zoom); } if hidden != self.hidden { self.show(!hidden); } }
            In::Sheet((code, w, h, no, oy)) => { self.split.pane = None; self.split.pane = Sheet::open(code, w as usize * h as usize, true).map(|sheet| Pane { sheet, w, h, no, oy }); self.split.seen = true; self.split.part = true; self.cmd(Cmd::View); }
            In::Front(()) => { let i = self.slot(tab); self.split.shape = None; self.caret = None; self.select(i); } In::Painted(()) => self.split.seen = true,
            In::Base(c) => { self.split.base = c; if let Some(p) = &mut self.t().page { p.back = c; } self.cmd(Cmd::View); }
            In::Mail((from, n, origin, s)) => { l.send(0, 0, Out::Mailed(s.len() + 1000)); if let Some(i) = at { self.js_do(i, |v| web::tell(v, "mail", Some(n), &[&origin, &s], &[from as f64])); } }
            In::Loaded(n) => if let Some(i) = at.filter(|&i| self.tabs[i].page.as_ref().is_some_and(|p| p.nest.contains_key(&n))) { self.js_do(i, |v| v.fire_at(n, "load")); }
            In::Spill((d, m)) => if front { let was = std::mem::replace(&mut self.held, true); self.wheel(d, m); self.held = was; }   // con el botón apretado nada es de un marco: así no vuelve al que lo ha mandado
            In::Keep((k, v)) => for s in self.stores.values() { let m = &mut s.borrow_mut()[0]; match (&k, &v) { (Some(k), Some(v)) => { m.insert(k.clone(), v.clone()); } (Some(k), None) => { m.remove(k); } _ => m.clear() } }
            In::Fit(l) => { self.split.fit = Some(l); if let Some(p) = &mut self.t().page { p.style_dirty = true; } self.cmd(Cmd::View); }
            In::Load(t) => {
                let mut t = *t; if let Some((g, back)) = t.own.take() { self.guard.exts.list = vec![Rc::new(Extension::of(g))]; if back { self.split.back = tab; } } self.split.kin = t.kin.take(); if self.split.kin.is_some() { self.nap = Duration::from_secs(1 << 30); } let i = self.slot(tab); let k = &mut self.tabs[i]; (k.gen_, k.near, k.posted, k.next, k.nap) = (g, !t.public, t.posted, None, false); k.url.clone_from(&t.url); k.hist = (0..t.hist.max(1)).map(|_| Entry::default()).collect(); k.pos = k.hist.len() - 1; k.hist[k.pos] = Entry { url: t.url.clone(), sy: t.sy, ..Default::default() };
                self.guard.known.take(); self.tidy = Some(Instant::now() + Duration::from_secs(2)); let mut p = t.pack; let exts = std::mem::take(&mut p.exts).into_iter().map(|(e, l)| (Rc::new(Extension::of(e)), l)).collect(); self.build(i, t.url, t.body, &t.ctype, t.csp, false, p, exts);
            }
            In::Got(r) => { self.net.inflight = self.net.inflight.saturating_sub((r.part < 2) as usize); let mut r = *r; (r.req.tab, r.req.page_gen) = (tab, g); self.on_response(r); }
            In::Stop(()) => if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab && t.next.is_some() && t.next_gen == g) { t.next = None; t.due = None; t.css = 0; t.gen_ = t.page_gen; }
            In::Drop(()) => if let Some(i) = self.tabs.iter().position(|t| t.id == tab).filter(|&i| i > 0) { self.split.said.remove(&tab); self.tabs.remove(i); if i == self.cur { self.cur = 0; self.edit = None; } else if i < self.cur { self.cur -= 1; } plat::trim(); }
            In::Moved((u, token, from, sy)) => if let Some(i) = at { let t = &mut self.tabs[i]; t.url = u; t.sy = sy; t.keep = None; self.moved(i, token, from); if front { self.js(i, 30); self.sync_scroll(); self.cmd(Cmd::View); } } In::Hop((u, push)) => if let Some(i) = at { self.hop(i, &u, push); }
            In::Press((x, y, b, m)) => if front { self.press(x, y, b, m); } In::Click((x, y, b, m)) => if front { self.click(x, y, b, m); } In::Move((x, y)) => if front { let c = self.mouse_move(x, y); self.cmd(Cmd::Shape(c)); }
            In::Leave(()) => if front { self.mouse_leave(); } In::Wheel((d, m)) => if front { self.wheel(d, m); } In::Finger((b, x, y, d, m)) => if front && !d.is_nan() { self.finger(b & 15, b as i32 >> 4, x, y, d, m); } In::Key((k, m, how)) => if front { self.stroke(k, m, how); } In::ScrollTo(y) => if front { self.scroll_to(y); } In::Pick(k) => if front { self.menu_pick(k); } In::Typed(s) => if front { self.typed(s, false); } In::Paste(s) => if front { self.typed(s, true); } In::Pic(b) => if front { self.pasted_pic(b); } In::Find((s, how)) => if front { self.find_in(&s, how); }
            In::Files((n, l)) => self.files_in(at, n, l), In::Paper((h, l, n)) => self.paper_in(at, h, l, n),
            In::Text((n, s, at)) => if front && n == self.split.field { self.split.heard.clone_from(&s); self.edit_put(s, at); } In::Nib((n, at)) => if front && n == self.split.field { self.edit_sel(at); } In::Enter(n) => if front && n == self.split.field { self.edit_enter(); } In::End(n) => if n == self.split.field { self.end_edit(); }
            In::Fill((u, k)) => if front { self.fill_in(u, k); }
            In::Log(()) => if front { let mut o = self.t().page.as_ref().map_or(vec![], |p| p.js.as_ref().map_or(&p.log, |v| &v.log).clone()); o.extend(self.ext_log()); l.send(tab, g, Out::Log(o)); }
            In::Tell((who, hook, strs, nums)) => if let Some(i) = at { let s: Vec<&str> = strs.iter().map(|s| &s[..]).collect(); Page::vm(&mut self.tabs[i].page, who, |v| v.native_top(|v| web::tell(v, &hook, None, &s, &nums))); }
            In::Exec((e, who, id, code)) => if let Some(i) = at { let e = Rc::new(Extension::of(e)); match self.seat_in(i, &e, who == 0) { Ok(w) if w == who => { Page::vm(&mut self.tabs[i].page, who, |v| v.native_top(|v| web::exec(v, id, code))); } _ => l.send(tab, g, Out::Done((who, id, "err".into(), "JavaScript has been turned off in this page.".into()))) } }
            In::Css((add, s)) => if let Some(i) = at { let _ = self.css_in(i, add, s); } In::Unplug(l) => if let Some(p) = at.and_then(|i| self.tabs[i].page.as_mut()) { for w in p.worlds.iter_mut().filter(|w| l.contains(&w.ext.host)) { w.js = None; } }
            In::Full((n, on)) => if let Some(i) = at { self.full_in(i, n, on); } In::Tied(on) => if let Some(i) = at { if self.js_do(i, |v| web::tell(v, "tied", None, &[], &[on as u8 as f64])) { self.js(i, 30); } } In::Shove((x, y)) => if let Some(i) = at { if self.js_do(i, |v| web::tell(v, "shove", None, &[], &[x as f64, y as f64])) { self.js(i, 30); } } In::Noted((n, s)) => if let Some(i) = at { if self.js_do(i, |v| web::tell(v, "noted", None, &[&s], &[n as f64])) { self.js(i, 30); } } In::Is(_) | In::Heard(_) => {}
        }
    }
    /// Las órdenes para la ventana. Lo que es de la barra lo sabe ya ella.
    fn flush(&mut self, l: &Link) {
        let t = &self.tabs[self.cur]; let (id, g, sy) = (t.id, t.page_gen, t.sy);
        for c in std::mem::take(&mut self.cmds) {
            let m = match c {
                Cmd::View | Cmd::ViewNow => { self.split.want = true; continue; } Cmd::Scroll(h, page, _) => Out::Scroll((h, page, sy)), Cmd::Place(x, y) => Out::Place((x, y)), Cmd::Caret(c) => Out::Caret(c), Cmd::Shape(c) => { if self.split.shape.replace(c) == Some(c) { continue; } Out::Shape(c) } Cmd::Retype(s, at) => { let was = std::mem::replace(&mut self.split.heard, s.clone()); Out::Retype((was, s, at)) } Cmd::Menu { items, x, y } => Out::Menu((items, x, y)),
                Cmd::Edit(e) => { if let Some(e) = &e { self.split.field += 1; self.split.heard.clone_from(&e.text); } Out::Edit((self.split.field, e.map(|e| { let (fam, px, weight, italic) = e.font.spec; Box::new(Field { x: e.x, y: e.y, w: e.w, h: e.h, text: e.text, multi: e.multi, password: e.password, max: e.max, lock: e.lock, cue: e.cue, login: e.login, fg: e.fg, bg: e.bg, font: (crate::paint::family_name(fam), px, weight, italic) }) }))) } _ => continue,
            }; l.send(id, g, m);
        }
    }
    /// Cuenta lo que ha cambiado de sus páginas: el título, si aún cargan, cuánto se ha bloqueado, o que se han soltado.
    fn report(&mut self, l: &Link) {
        let mut i = 1; while i < self.tabs.len() {
            self.signs(i, false); if !App::busy_tab(&self.tabs[i]) { self.icon_tick(i); }
            let t = &mut self.tabs[i]; if t.nap { l.send(t.id, t.page_gen, Out::Nap(std::mem::take(&mut t.title))); self.split.said.remove(&t.id); self.tabs.remove(i); if i < self.cur { self.cur -= 1; } continue; } i += 1; let Some(p) = &mut t.page else { continue };
            if p.ext.is_some() { let r = p.js.as_ref().map_or(3, |v| if v.d.phase < 3 { 0 } else if v.d.asking() { 1 } else { 2 }); if self.split.rests.insert(t.id, r) != Some(r) { l.send(t.id, t.page_gen, Out::Rest(r)); } if t.id == self.split.back { let o = p.js.as_mut().map_or_else(|| std::mem::take(&mut p.log), |v| std::mem::take(&mut v.log)); if !o.is_empty() { l.send(t.id, t.page_gen, Out::Log(o)); } } } let Some(p) = &t.page else { continue };
            let s = (t.page_gen, cap(p.title.clone(), LOG), App::busy_tab(t), p.blocked); if self.split.said.get(&t.id) != Some(&s) { l.send(t.id, t.page_gen, Out::State((s.1.clone(), s.2, s.3))); self.split.said.insert(t.id, s); }
        }
    }
    /// La ventanita de una extensión mide lo que pida su contenido. Hasta que la ventana se lo dé, no dibuja nada.
    fn grow(&mut self, l: &Link) {
        let Some(lim) = self.split.fit else { return }; let s = self.dpi; let t = &mut self.tabs[self.cur]; let Some(p) = t.page.as_mut().filter(|p| p.dirty() || p.env.s != s) else { return }; let Some(r) = super::ext_ui::natural(p, s, lim) else { return };
        if r != self.split.sized { self.split.sized = r; l.send(t.id, t.page_gen, Out::Fit(r)); }
    }
    fn draw(&mut self, l: &Link) {
        if self.split.fit.is_some() && self.split.sized != (self.vw, self.vh) { return; } if !self.split.want || !self.split.seen || self.tabs[self.cur].page.is_none() { return; } let Some(p) = self.split.pane.take() else { return }; let w = self.vw;
        if p.w == w && (p.h == self.vh || p.h < self.vh && p.oy + p.h <= self.vh && self.split.kin.is_some()) { self.split.want = false; self.split.seen = false; let mut on = (self.vh, 0); self.point_out(l); self.paint_rows([p.oy, p.oy + p.h], &mut |c, y, h| { on = (on.0.min(y), on.1.max(y + h)); p.sheet.put((y - p.oy) as usize * w as usize, &c.px[..(w * h) as usize]); }); if let Some(q) = &mut self.t().page { q.fresh = false; } let t = &self.tabs[self.cur]; l.send(t.id, t.page_gen, Out::Frame((p.no, on.0, on.1))); } self.split.pane = Some(p);
    }
}
/// ¿Lo de este estante se guarda de una vez para otra?
fn lasting(shelf: &str) -> bool { web(shelf) && !shelf.contains(' ') }
/// Lo que hay debajo del botón derecho, como lo cuentan las extensiones. El texto de la web va siempre entre comillas.
pub(super) fn spot_info(link: &Option<String>, img: &Option<String>, text: bool, sel: &str, url: &str) -> String { let mut o = String::new(); if !sel.is_empty() { o += &format!(",\"selectionText\":{}", quote(sel)); } if let Some(u) = link { o += &format!(",\"linkUrl\":{}", quote(u)); } if let Some(u) = img { o += &format!(",\"mediaType\":\"image\",\"srcUrl\":{}", quote(u)); } o + &format!(",\"pageUrl\":{},\"frameId\":0,\"editable\":{text}", quote(url)) }
/// Del ratón y de los dedos, a una página que va con retraso solo se le dice dónde están ahora: si le llegaran todos los pasos juntos, creería que van rapidísimo. Lo que movía el que se salta pasa al siguiente.
fn skips((tab, x): (u32, &In), after: &mut Option<(u32, u32, In)>) -> bool {
    match (x, after) { (In::Move(_), Some((_, _, In::Move(_)))) => true, (In::Finger((b, _, _, d, m)), Some((t, _, In::Finger((b2, _, _, d2, m2))))) if tab == *t && b == b2 && b & 15 == hands::MOVE && (m.shift == m2.shift || *d == 0.) => { *d2 += d; true } _ => false }
}
#[cfg(test)] #[test] fn dedos_con_retraso() {
    let side = Mods { shift: true, ..Default::default() }; let f = |how: u8, id: u8, d: f32, m: Mods| In::Finger((how | id << 4, 1, 2, d, m)); let none = Mods::default();
    let go = |x: In, y: In| { let mut a = Some((7, 1, y)); let s = skips((7, &x), &mut a); (s, match a { Some((_, _, In::Finger((_, _, _, d, _)))) => d, _ => 0. }) };
    assert_eq!(go(f(hands::MOVE, 0, 3., none), f(hands::MOVE, 0, 4., none)), (true, 7.)); assert_eq!(go(f(hands::MOVE, 0, 0., none), f(hands::MOVE, 0, 4., side)), (true, 4.)); assert!(go(In::Move((1, 1)), In::Move((2, 2))).0);
    for (x, y) in [(f(hands::MOVE, 0, 3., none), f(hands::MOVE, 1, 4., none)), (f(hands::MOVE, 0, 3., none), f(hands::MOVE, 0, 4., side)), (f(hands::DOWN, 0, 0., none), f(hands::DOWN, 0, 0., none)), (f(hands::MOVE, 0, 3., none), f(hands::LIFT, 0, 0., none)), (f(hands::COAST, 0, 3., none), f(hands::COAST, 0, 3., none))] { assert!(!go(x, y).0); } assert!(!skips((1, &f(hands::MOVE, 0, 3., none)), &mut Some((2, 1, f(hands::MOVE, 0, 3., none)))) && !skips((1, &In::Move((1, 1))), &mut None));
}
