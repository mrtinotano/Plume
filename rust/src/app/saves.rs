//! Las descargas, vistas desde la ventana: una tarjeta con lo que lleva cada una, y `about:descargas`. Lo que trae la red va a trozos derecho al archivo que presta el lanzador, sin pasar por ninguna web.
use super::*;
use super::ext_ui::{Card, Hit};
use crate::net::Flow;
use crate::save;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Lo que contesta el lanzador: un archivo en el que escribir (nada: no ha podido) y cómo se llama; o cómo ha quedado uno que ya está entero.
pub enum Filed { Open(u32, Option<File>, String), Kept(u32, Option<String>), /** los que ha elegido la persona: solo los puede leer la web que los pidió */ Picked(u32, Vec<crate::wire::Chosen>), /** por dónde mandar lo que se imprime (0: ha dicho que no) y cómo son las hojas */ Paper(u32, u64, Vec<u32>), /** cómo está puesto el navegador en Windows */ Set(String), /** si la persona ha demostrado a Windows que es la dueña de la cuenta */ Sure(bool), /** qué hay de la versión nueva (ver `renew::ask`) */ New(u64) }
/// De dónde sale el contenido.
enum Src { Flow(Flow), Body(Vec<u8>) }
enum State { /** falta que la persona diga que sí */ Ask(Src), /** falta el archivo */ Wait(Src), Run, Done, Failed(String) }
struct Save { id: u32, name: String, from: String, total: u64, got: Arc<AtomicU64>, stop: Arc<AtomicBool>, state: State, /** para la velocidad: cuándo se miró, cuánto llevaba, y a cuánto iba */ pace: (Instant, u64, f64) }
type End = (u32, Result<(), String>);
#[derive(Default)] pub struct Saves { l: Vec<Save>, pub(super) last: u32, ends: Option<(Sender<End>, Receiver<End>)>, /** cuándo se avisó de que cerrar las corta */ warned: Option<Instant>, /** la persona está eligiendo archivos: qué pregunta es, para qué página (proceso, pestaña y carga) y qué campo */ pick: Option<(u32, (u32, u32, u32), Id)>, /** y lo mismo si está eligiendo impresora */ pub(super) print: Option<(u32, (u32, u32, u32), Id)>, /** cuánto había hecho la persona cuando una página quiso imprimir sin que ella tocara nada */ pub(super) nagged: Option<u64> }
/// Un tamaño para leerlo: `3,4 MB`.
fn size(n: u64) -> String { let f = n as f64; let (v, u) = if n < 1000 { return format!("{n} B") } else if n < 1_000_000 { (f / 1e3, "kB") } else if n < 1_000_000_000 { (f / 1e6, "MB") } else { (f / 1e9, "GB") }; if v < 10. { crate::say::num(format!("{v:.1} {u}")) } else { format!("{v:.0} {u}") } }
/// Lleva el contenido al archivo.
fn pour(src: Src, mut f: File, total: u64, got: &AtomicU64, stop: &AtomicBool) -> Result<(), String> {
    let mut put = |b: &[u8]| { f.write_all(b).map_err(|e| if e.kind() == std::io::ErrorKind::StorageFull { "No queda sitio en el disco." } else { "No se ha podido escribir el archivo." }.to_string())?; got.fetch_add(b.len() as u64, Ordering::Relaxed); Ok::<(), String>(()) };
    match src { Src::Body(b) => put(&b), Src::Flow(f) => { while let Some(b) = f.next(stop)? { if stop.load(Ordering::Relaxed) { return Err(String::new()); } put(&b)?; } if got.load(Ordering::Relaxed) < total { return Err("Ha llegado incompleto: la conexión se cortó.".into()); } Ok(()) } }
}
impl App {
    /// Guarda algo que ha llegado. `ok`: lo ha pedido la persona; si no, antes se le pregunta.
    pub(super) fn keep_it(&mut self, mut r: Response, ok: bool) {
        let hint = r.req.save.take().map_or(String::new(), |s| s.0); let name = save::name(&r, &hint); let from = net::host(if r.req.page.is_empty() { &r.url } else { &r.req.page }); let l = &mut self.saves; if !ok && l.l.iter().filter(|s| matches!(s.state, State::Ask(_))).count() > 2 { return; } l.last += 1; let id = l.last;
        let bad = if !r.error.is_empty() { std::mem::take(&mut r.error) } else if !(200..300).contains(&r.status) { format!("El sitio ha contestado con un error ({}).", r.status) } else { String::new() }; let total = if r.flow.is_some() { r.head("content-length").trim().parse().unwrap_or(0) } else { r.body.len() as u64 }; let src = match r.flow.take() { Some(f) => Src::Flow(f), None => Src::Body(std::mem::take(&mut r.body)) };
        let state = if !bad.is_empty() { State::Failed(bad) } else if ok { State::Wait(src) } else { State::Ask(src) }; let go = matches!(state, State::Wait(_)); l.l.push(Save { id, name: name.clone(), from, total, got: Default::default(), stop: Default::default(), state, pace: (Instant::now(), 0, 0.) }); if go { self.save_go(id); } self.save_card(id, true); self.saves_page();
    }
    /// Pide el archivo al lanzador.
    fn save_go(&mut self, id: u32) { let Some(s) = self.saves.l.iter_mut().find(|s| s.id == id) else { return }; if let State::Ask(_) = s.state { let State::Ask(x) = std::mem::replace(&mut s.state, State::Run) else { return }; s.state = State::Wait(x); } let n = s.name.clone(); if !self.split.farm.as_mut().is_some_and(|f| f.nest.store(id, &n)) { self.save_end(id, State::Failed("Aquí no se pueden guardar archivos.".into())); } }
    fn save_end(&mut self, id: u32, state: State) { if let Some(s) = self.saves.l.iter_mut().find(|s| s.id == id) { s.state = state; } self.save_card(id, true); self.saves_page(); }
    fn save_drop(&mut self, id: u32) { self.saves.l.retain(|s| s.id != id); if let Some(k) = self.hub.cards.iter().position(|c| c.job == id) { self.hub.drop_card(k); self.cmd(Cmd::View); } self.saves_page(); }
    /// Lo que han contestado el lanzador y los hilos que escriben.
    pub(super) fn saves_in(&mut self) {
        while let Some(m) = self.split.farm.as_mut().and_then(|f| f.nest.filed()) {
            match m {
                Filed::Open(id, f, name) => {
                    let Some(s) = self.saves.l.iter_mut().find(|s| s.id == id && !s.stop.load(Ordering::Relaxed)) else { drop(f); self.shelve(id, false); self.save_drop(id); continue }; let Some(f) = f else { if name == "-" { self.save_drop(id); continue; } self.save_end(id, State::Failed("No se ha podido crear el archivo en Descargas.".into())); continue }; let State::Wait(src) = std::mem::replace(&mut s.state, State::Run) else { continue }; s.name = name; s.pace.0 = Instant::now();
                    let (tx, got, stop, total) = (self.saves.ends.get_or_insert_with(channel).0.clone(), s.got.clone(), s.stop.clone(), s.total); let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || { let r = pour(src, f, total, &got, &stop); let _ = tx.send((id, r)); plat::wake(); }); self.save_card(id, false);
                }
                Filed::Picked(no, l) => if let Some((_, (to, tab, g), n)) = self.saves.pick.take_if(|p| p.0 == no) { if to == 0 && g == super::bring::OWN { self.brought(n, l); } else if to == 0 { let i = self.tabs.iter().position(|t| t.id == tab && t.page_gen == g); self.files_in(i, n, l); } else { self.split.send(to, tab, g, In::Files((n, l))); } }
                Filed::Paper(no, h, l) => if let Some((_, (to, tab, g), n)) = self.saves.print.take_if(|p| p.0 == no) { if to == 0 { let i = self.tabs.iter().position(|t| t.id == tab && t.page_gen == g); self.paper_in(i, h, l, n); } else { self.split.send(to, tab, g, In::Paper((h, l, n))); } }
                Filed::Set(s) => self.was_setup(s), Filed::Sure(ok) => self.proved(ok), Filed::New(n) => self.news_said(n),
                Filed::Kept(id, n) => if let Some(s) = self.saves.l.iter_mut().find(|s| s.id == id) { let state = match n { Some(n) => { s.name = n; State::Done } None => State::Failed("No se ha podido guardar el archivo en Descargas.".into()) }; self.save_end(id, state); }
            }
        }
        while let Some((id, r)) = self.saves.ends.as_ref().and_then(|e| e.1.try_recv().ok()) { self.shelve(id, r.is_ok()); match r { Ok(()) => {} Err(e) if e.is_empty() => self.save_drop(id), Err(e) => self.save_end(id, State::Failed(e)) } }
    }
    fn shelve(&mut self, id: u32, ok: bool) { if let Some(f) = self.split.farm.as_mut() { f.nest.shelve(id, ok); } }
    /// Las que están en marcha cuentan cuánto llevan, cuatro veces por segundo.
    pub(super) fn saves_tick(&mut self) -> Option<Duration> {
        const EACH: Duration = Duration::from_millis(250); let mut due = None; let mut l = vec![];
        for s in self.saves.l.iter_mut().filter(|s| matches!(s.state, State::Run)) { let d = s.pace.0.elapsed(); if d < EACH { due = Some(due.map_or(EACH - d, |x: Duration| x.min(EACH - d))); continue; } let got = s.got.load(Ordering::Relaxed); let v = (got - s.pace.1) as f64 / d.as_secs_f64(); s.pace = (Instant::now(), got, if s.pace.1 == 0 { v } else { s.pace.2 * 0.8 + v * 0.2 }); l.push(s.id); due = Some(due.map_or(EACH, |x| x.min(EACH))); }
        for id in l { self.save_card(id, false); } due
    }
    fn told(s: &Save) -> String { loc(&App::told_es(s)).into() }
    fn told_es(s: &Save) -> String {
        let got = s.got.load(Ordering::Relaxed); match &s.state {
            State::Ask(_) => format!("{} quiere guardar este archivo en Descargas{}.", s.from, if s.total > 0 { format!(" ({})", size(s.total)) } else { String::new() }), State::Wait(_) => "Empezando…".into(), State::Done => format!("Guardado en Descargas ({}).", size(got)), State::Failed(e) => e.clone(),
            State::Run => format!("{}{}{}", size(got), if s.total > 0 { format!(" / {}", size(s.total)) } else { String::new() }, if s.pace.2 > 0. { format!(" · {}/s", size(s.pace.2 as u64)) } else { String::new() }) }
    }
    /// Pone al día su tarjeta. `show`: aunque la persona la hubiera quitado.
    fn save_card(&mut self, id: u32, show: bool) {
        let Some(s) = self.saves.l.iter().find(|s| s.id == id) else { return }; let text = App::told(s); let buttons: Vec<String> = match s.state { State::Ask(_) => &["Guardar", "No"][..], State::Wait(_) | State::Run => &["Cancelar"], State::Done => &["Ver en la carpeta"], State::Failed(_) => &[] }.iter().map(|b| loc(b).into()).collect(); let stay = !matches!(s.state, State::Done | State::Failed(_)); let title = s.name.clone();
        match self.hub.cards.iter_mut().find(|c| c.job == id) { Some(c) => { if c.buttons != buttons { c.born = None; } if (&c.text, &c.buttons, &c.title) == (&text, &buttons, &title) { return; } (c.title, c.text, c.buttons, c.stay) = (title, text, buttons, stay); self.cmd(Cmd::View); } None if show => self.new_card(Card { job: id, title, text, buttons, stay, ..Default::default() }), None => {} }
    }
    /// La tarjeta se quita: si era una pregunta, es que no.
    pub(super) fn save_shut(&mut self, id: u32) { if self.saves.l.iter().any(|s| s.id == id && matches!(s.state, State::Ask(_))) { self.saves.l.retain(|s| s.id != id); } self.cmd(Cmd::View); }
    pub(super) fn save_click(&mut self, k: usize, h: Hit) {
        let c = &self.hub.cards[k]; let (id, fresh) = (c.job, c.born.is_none_or(|t| t.elapsed() < Duration::from_millis(500))); let Some(s) = self.saves.l.iter().find(|s| s.id == id) else { self.hub.drop_card(k); return self.cmd(Cmd::View) };
        match (&s.state, h) {
            (State::Ask(_), Hit::Button(0)) => if !fresh { self.save_go(id); self.save_card(id, true); }   /* acaba de salir o de cambiar de sitio: ese clic no iba para ella */ (State::Ask(_), Hit::Button(_)) => self.save_drop(id),
            (State::Wait(_) | State::Run, Hit::Button(_)) => self.save_stop(id), (State::Ask(_) | State::Wait(_) | State::Run, Hit::Body) => {} (State::Done, Hit::Button(_)) => { self.save_show(id); self.hub.drop_card(k); self.cmd(Cmd::View); } _ => { self.hub.drop_card(k); self.save_shut(id); }
        }
    }
    fn save_stop(&mut self, id: u32) { if let Some(s) = self.saves.l.iter().find(|s| s.id == id) { s.stop.store(true, Ordering::Relaxed); if let Some(k) = self.hub.cards.iter().position(|c| c.job == id) { self.hub.drop_card(k); } self.cmd(Cmd::View); } }
    fn save_show(&mut self, id: u32) { if let Some(f) = self.split.farm.as_mut() { f.nest.show(id); } }
    /// Cerrar corta lo que se esté descargando: la primera vez se avisa y no se cierra.
    pub fn stay(&mut self) -> bool { if !self.saves.l.iter().any(|s| matches!(s.state, State::Wait(_) | State::Run)) || self.saves.warned.is_some_and(|t| t.elapsed() < Duration::from_secs(8)) { return false; } self.saves.warned = Some(Instant::now()); self.new_card(Card { job: u32::MAX, title: loc("Hay descargas en marcha").into(), text: loc("Si cierras el navegador ahora, se cortan. Para cerrarlo igualmente, vuelve a pulsar.").into(), ..Default::default() }); true }
    // ---------- about:descargas ----------
    pub(super) fn saves_doc(&self) -> Vec<u8> {
        let mut h = String::from("<h1>Descargas</h1>"); if self.saves.l.is_empty() { h += "<p>No has descargado nada desde que abriste el navegador.</p>"; }
        for s in self.saves.l.iter().rev() { let go = match s.state { State::Done => format!("<a href=\"about:descargas?ver={}\">Ver en la carpeta</a>", s.id), State::Wait(_) | State::Run => format!("<a href=\"about:descargas?parar={}\">Cancelar</a>", s.id), _ => String::new() }; h += &format!("<div class=e><div><b>{}</b><br><span class=g>{}</span></div>{go}</div>", escape_html(&s.name), escape_html(&App::told(s))); } doc("Descargas", &h)
    }
    pub(super) fn saves_go(&mut self, arg: &str) { let id = |k: &str| arg.strip_prefix(k).and_then(|n| n.parse::<u32>().ok()); if let Some(i) = id("ver=") { self.save_show(i); } if let Some(i) = id("parar=") { self.save_stop(i); } }
    fn saves_page(&mut self) { for i in 0..self.tabs.len() { if self.tabs[i].url == "about:descargas" { self.navigate(i, "about:descargas", vec![], false); } } }
    /// Una página pide archivos. Si acaba de pulsarla la persona, sale el cuadro de Windows; a la página solo le llega lo que elija en él. Uno cada vez.
    pub(super) fn page_picks(&mut self, to: (u32, u32, u32), n: Id, accept: &str, many: bool, url: &str) {
        if !self.lately() || self.saves.pick.is_some() { return; } self.acted = None; self.saves.last += 1; let no = self.saves.last; if self.split.farm.as_mut().is_some_and(|f| f.nest.pick(no, to.0, &save::filter(accept), many, &net::host(url))) { self.saves.pick = Some((no, to, n)); }
    }
    /// Una página quiere guardar algo: una dirección suya (o `data:`), o unos datos que ha hecho ella.
    pub(super) fn page_saves(&mut self, (name, url, made): (String, String, Option<(String, Vec<u8>)>), page: String, public: bool) {
        let ok = self.lately(); if ok { self.acted = None; } if let Some((ctype, body)) = made { return self.keep_it(Response { req: Request { page, save: Some((name, ok)), ..Default::default() }, url, ctype, body, status: 200, ..Default::default() }, ok); }
        if url.starts_with("data:") || (web(&url) && net::origin(&url) == net::origin(&page)) { self.fetch_save(url, page, public, name, ok); }
    }
    pub(super) fn fetch_save(&mut self, url: String, page: String, public: bool, name: String, ok: bool) { self.net.fetch(Request { url, page, public, save: Some((name, ok)), ..Default::default() }); }
}
