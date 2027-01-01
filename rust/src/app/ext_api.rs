//! Lo que pueden pedir los scripts de las extensiones: mensajes, guardado y pestañas; y sus guiones de fondo.
//! Quién pide se sabe por su máquina de JavaScript, nunca por lo que diga: por eso una página no puede hacerse pasar por una extensión.
use super::*;
use super::ext_net::Sentry;
use super::{ext_ui::{Card, Looks, POP, Pop, Shown}, split::Away};
use crate::cookies::Cookie;
use crate::ext::{J, entries, json, pattern, quote, within};
use std::collections::{BTreeMap, HashMap};

/// A partir de aquí, los números de pestaña son guiones de fondo.
pub const BACK: usize = 1 << 20;
/// Lo más que puede guardar una extensión, y pestañas a partir de las que ya no puede abrir otra.
const QUOTA: usize = 10 << 20; const MANY: usize = 100; const CSS_MAX: usize = 4 << 20;
pub(super) const NOBODY: &str = "Could not establish connection. Receiving end does not exist."; const GONE: &str = "The message port closed before a response was received.";
/// Dónde vive un JavaScript: pestaña, página dentro de ella y máquina dentro de la página.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub(super) struct Addr { pub tab: u32, pub gen_: u32, pub who: u32 }
/// Algo que contar a una extensión: un aviso (`name` y sus datos) o un mensaje que espera respuesta (texto, quién lo manda y número).
#[derive(Clone)] pub(super) struct Note { name: String, a: String, from: String, id: Option<u32> }
impl Note { pub fn new(name: &str, a: String) -> Note { Note { name: name.into(), a, from: String::new(), id: None } } }
/// Mensaje sin contestar: quién lo mandó, el número que le puso y quién puede contestar aún.
struct Talk { id: u32, from: Addr, req: u32, to: Vec<Addr>, heard: bool }
/// Alarma: cuándo toca, en milisegundos desde 1970, y cada cuántos minutos (0: una vez).
struct Alarm { host: String, name: String, at: f64, every: f64 }
impl Alarm { fn json(&self) -> String { format!("{{\"name\":{},\"scheduledTime\":{:.0}{}}}", quote(&self.name), self.at, if self.every > 0. { format!(",\"periodInMinutes\":{}", self.every) } else { String::new() }) } }
/// Conexión abierta entre dos partes de una extensión: quién la abrió, el número que le puso y quién hay al otro lado.
pub(super) struct Port { id: u32, a: Addr, key: String, b: Vec<Addr>, /** al arrancar, el otro lado no atendía conexiones */ deaf: bool }
/// Listas que una extensión deja apuntadas y siguen al abrir otra vez el navegador, hasta que cambia de versión.
const KEPT: [&str; 3] = ["alarmas", "menus", "guiones"];
pub(super) fn now_ms() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64() * 1000.) }
/// Un objeto en JSON con las claves de otro puestas encima.
pub(super) fn merge(old: &str, new: &str) -> String { let mut m = entries(old.as_bytes()).unwrap_or_default(); for (k, v) in entries(new.as_bytes()).unwrap_or_default() { match m.iter_mut().find(|e| e.0 == k) { Some(e) => e.1 = v, None => m.push((k, v)) } } Area::json(m.iter().map(|e| (&e.0, &e.1))) }
/// Guion de fondo. `tab` solo tiene página mientras está en marcha; `mail` espera a que acabe de arrancar.
pub(super) struct Back { ext: Rc<Extension>, pub(super) tab: Tab, /** lo que escuchaba, para despertarlo solo si le interesa */ wants: Vec<String>, known: bool, fails: u8, used: Instant, mail: Vec<Note>, log: Vec<String>, /** cómo está, si vive en otro proceso (ver `Out::Rest`) */ pub(super) rest: u8 }
impl Back { /** vigila la red */ pub(super) fn guards(&self) -> bool { self.ext.has("webRequest") } /** ha fallado, pero aún se confía en él */ pub(super) fn shaky(&self) -> bool { self.fails > 0 && self.fails < 3 } pub(super) fn on(&self) -> bool { self.tab.page.as_ref().is_some_and(|p| p.js.is_some()) || (self.tab.away.is_some() && self.rest < 3) } pub(super) fn loaded(&self) -> bool { self.tab.page.as_ref().and_then(|p| p.js.as_ref()).is_some_and(|v| v.d.phase > 2) || (self.tab.away.is_some() && matches!(self.rest, 1 | 2)) }
    /** espera algo de la red */ fn asking(&self) -> bool { self.tab.page.as_ref().and_then(|p| p.js.as_ref()).is_some_and(|v| v.d.asking()) || (self.tab.away.is_some() && self.rest == 1) } pub(super) fn note(&mut self, l: Vec<String>) { self.log.extend(l); let n = self.log.len().saturating_sub(100); self.log.drain(..n); } }
#[derive(Default)] pub(super) struct Area { pub(super) map: BTreeMap<String, String>, size: usize, file: Option<PathBuf>, dirty: Option<Instant> }
impl Area {
    fn open(file: Option<PathBuf>) -> Area {
        let mut a = Area { file, ..Default::default() }; let Some(f) = &a.file else { return a }; let Ok(b) = std::fs::read(f) else { return a };
        match entries(&b) { Some(l) => { a.size = l.iter().map(|e| e.0.len() + e.1.len()).sum(); a.map = l.into_iter().collect(); } None => { crate::kept::write(&f.with_extension("roto"), Some(&b)); } } a
    }
    fn json<'a>(l: impl Iterator<Item = (&'a String, &'a String)>) -> String { let mut s = String::from("{"); for (k, v) in l { if s.len() > 1 { s.push(','); } s += &quote(k); s.push(':'); s += v; } s.push('}'); s }
    pub(super) fn put(&mut self, k: String, v: String) -> Option<String> { self.size += k.len() + v.len(); let n = k.len(); let old = self.map.insert(k, v); if let Some(o) = &old { self.size -= n + o.len(); } self.dirty.get_or_insert_with(Instant::now); old }
    pub(super) fn cut(&mut self, k: &str) -> Option<String> { let o = self.map.remove(k)?; self.size -= k.len() + o.len(); self.dirty.get_or_insert_with(Instant::now); Some(o) }
    fn save(&mut self) { if self.dirty.take().is_some() && let Some(f) = &self.file { crate::kept::write(f, Some(Area::json(self.map.iter()).as_bytes())); } }
}
/// Todo lo de las extensiones que está en marcha.
pub struct Hub { pub(super) backs: Vec<Back>, areas: HashMap<String, Area>, /** quién escucha qué */ ears: Vec<(Addr, String, String)>, talks: Vec<Talk>, last: u32, /** cómo estaban las pestañas la última vez que se contó, si alguien lo pregunta */ was: Option<(u32, Vec<(u32, String, String, bool)>)>, pub(super) started: bool, alarms: Vec<Alarm>, pub(super) ports: Vec<Port>, pub(super) nets: Sentry, /** avisos y preguntas a la vista */ pub(super) cards: Vec<Card>, /** ventanita abierta y aspecto de los botones */ pub(super) pop: Option<Pop>, pub(super) looks: Looks, /** menú contextual a la vista, y dónde ha pulsado la persona */ pub(super) menu: Option<Shown>, pub(super) spot: (i32, i32), /** lo que aguanta sin hacer nada un guion de fondo, y lo menos que puede tardar una alarma */ pub linger: Duration, pub least: Duration }
impl Hub { /** Quita una tarjeta. Las demás cambian de sitio, así que vuelven a contar desde que se vean: un doble clic no puede caer en otra. */ pub(super) fn drop_card(&mut self, k: usize) -> super::ext_ui::Card { let c = self.cards.remove(k); for c in &mut self.cards { c.born = None; } c } }
impl Default for Hub { fn default() -> Hub { Hub { backs: vec![], areas: HashMap::new(), ears: vec![], talks: vec![], last: 0, was: None, started: false, alarms: vec![], ports: vec![], nets: Sentry::default(), cards: vec![], pop: None, looks: Looks::default(), menu: None, spot: (0, 0), linger: Duration::from_secs(30), least: Duration::from_secs(30) } } }

impl Hub { fn back(&mut self, i: usize) -> Option<&mut Back> { self.backs.get_mut(i.checked_sub(BACK)?) } pub(super) fn tab(&mut self, i: usize) -> &mut Tab { &mut self.backs[i - BACK].tab } }

impl App {
    pub(super) fn at(&mut self, i: usize) -> Option<&mut Tab> { if i == POP { if self.behind() { self.hub.pop.as_mut().map(|p| &mut p.tab) } else { None } } else if i >= BACK { self.hub.back(i).map(|b| &mut b.tab) } else { self.tabs.get_mut(i) } }
    pub(super) fn peek(&self, i: usize) -> Option<&Tab> { if i == POP { self.hub.pop.as_ref().filter(|_| self.behind()).map(|p| &p.tab) } else if i >= BACK { self.hub.backs.get(i - BACK).map(|b| &b.tab) } else { self.tabs.get(i) } }
    /// Pestaña o guion de fondo con ese número.
    pub(super) fn find(&self, id: u32) -> Option<usize> { self.tabs.iter().position(|t| t.id == id).or_else(|| self.hub.backs.iter().position(|b| b.tab.id == id).map(|k| k + BACK)).or_else(|| self.hub.pop.as_ref().is_some_and(|p| self.behind() && p.tab.id == id).then_some(POP)) }
    pub(super) fn backs(&self) -> std::ops::Range<usize> { BACK..BACK + self.hub.backs.len() }
    pub(super) fn alive(&self, a: Addr) -> bool { let Some(t) = self.find(a.tab).and_then(|i| self.peek(i)) else { return false }; t.page_gen == a.gen_ && (t.page.as_ref().is_some_and(|p| p.vms().any(|x| x.0 == a.who)) || t.away.as_ref().is_some_and(|w| a.who as usize <= w.exts.len())) }
    fn runs(&self, host: &str) -> bool { self.guard.exts.list.iter().any(|e| e.on && e.host == host) }

    // ---------- guiones de fondo ----------
    /// Pone al día los guiones de fondo con las extensiones encendidas, y apaga lo que quede de las demás.
    pub(super) fn ext_sync(&mut self) {
        for e in self.guard.exts.list.clone() { if e.on && !e.optional.is_empty() { let l = self.kept("permisos", &e, true).map.keys().filter(|p| e.optional.iter().any(|o| within(p, o))).cloned().collect(); *e.extra.borrow_mut() = l; } }
        let mut old = std::mem::take(&mut self.hub.backs); for e in self.guard.exts.list.clone() { if !e.on || e.back.is_none() { continue; } match old.iter().position(|b| b.ext.host == e.host) { Some(k) => self.hub.backs.push(old.swap_remove(k)), None => { let id = self.next_id; self.next_id += 1; self.hub.backs.push(Back { ext: e, tab: Tab { id, ..Default::default() }, wants: vec![], known: false, fails: 0, used: Instant::now(), mail: vec![], log: vec![], rest: 0 }); if self.hub.started { self.first_run(self.hub.backs.len() - 1); } } } }
        for i in 0..self.tabs.len() { if let Some(a) = &self.tabs[i].away { let l: Vec<String> = a.exts.iter().filter(|e| !self.runs(&e.host)).map(|e| e.host.clone()).collect(); if !l.is_empty() { self.split.send(a.proc_, self.tabs[i].id, a.gen_, In::Unplug(l)); } if [&self.tabs[i].away, &self.tabs[i].coming].into_iter().flatten().any(|a| a.own.as_ref().is_some_and(|e| !self.runs(&e.host))) { self.cancel(i); self.tabs[i].loading = false; self.fallen(i, "La extensión de esta página está apagada."); } } let Some(p) = &self.tabs[i].page else { continue }; let off: Vec<usize> = (0..p.worlds.len()).filter(|&k| !self.runs(&p.worlds[k].ext.host)).collect(); let mine = p.ext.as_ref().is_some_and(|e| !self.runs(&e.host)); let p = self.tabs[i].page.as_mut().unwrap(); for k in off { p.worlds[k].js = None; } if mine { p.js = None; } } if self.hub.pop.as_ref().is_some_and(|p| !self.runs(&p.host)) { self.close_pop(); } for e in self.guard.exts.list.clone() { if !e.on { self.hub.looks.forget(&e.host); self.hub.cards.retain(|c| c.host != e.host); } } self.cmd(Cmd::Chrome); if self.hub.started { self.ext_arm(); }
    }
    /// Recupera las alarmas de las extensiones que se acaban de encender, y olvida las de las apagadas.
    fn ext_arm(&mut self) {
        let l = self.guard.exts.list.clone(); self.hub.alarms.retain(|a| l.iter().any(|e| e.on && e.host == a.host)); for e in l { if !e.on || !e.has("alarms") || self.hub.alarms.iter().any(|a| a.host == e.host) { continue; } let new: Vec<Alarm> = self.kept("alarmas", &e, true).map.iter().filter_map(|(k, v)| { let j = json(v.as_bytes())?; let n = |k| if let J::Num(n) = j.get(k) { *n } else { 0. }; Some(Alarm { host: e.host.clone(), name: k.clone(), at: n("scheduledTime"), every: n("periodInMinutes") }) }).collect(); self.hub.alarms.extend(new); }
    }
    /// Una de las listas de `KEPT`; `disk`: dura entre sesiones.
    pub(super) fn kept(&mut self, what: &str, e: &Extension, disk: bool) -> &mut Area { let f = disk.then(|| self.guard.dir.join("datos/extensiones").join(format!("{}.{what}.json", e.id))); self.hub.areas.entry(format!("{what}{}/{}", if disk { "" } else { "-" }, e.id)).or_insert_with(|| Area::open(f)) }
    /// Las extensiones arrancan cuando la ventana ya se ve.
    pub(super) fn ext_start(&mut self) { if self.hub.started { return; } self.ext_sync(); self.hub.started = true; for k in 0..self.hub.backs.len() { self.first_run(k); } self.ext_arm(); }
    /// Primera vez en esta sesión: se le dice si es nueva, si ha cambiado de versión o si solo se ha abierto el navegador.
    fn first_run(&mut self, k: usize) {
        let e = self.hub.backs[k].ext.clone(); let f = self.guard.dir.join("datos/extensiones").join(format!("{}.version", e.id)); let was = std::fs::read_to_string(&f).ok();
        let (name, a) = match was { Some(v) if v == e.version => ("runtime.onStartup", "[]".into()), Some(v) => ("runtime.onInstalled", format!("[{{\"reason\":\"update\",\"previousVersion\":{}}}]", quote(&v))), None => ("runtime.onInstalled", "[{\"reason\":\"install\"}]".into()) };
        if name != "runtime.onStartup" { for w in KEPT { crate::kept::write(&f.with_file_name(format!("{}.{w}.json", e.id)), None); self.hub.areas.remove(&format!("{w}/{}", e.id)); } crate::kept::write(&f, Some(e.version.as_bytes())); } self.wake_back(k, Some(Note { name: name.into(), a, from: String::new(), id: None }));
    }
    /// Arranca un guion de fondo si está parado y le deja algo que atender. Falso: no puede.
    pub(super) fn wake_back(&mut self, k: usize, n: Option<Note>) -> bool {
        let (env, apart) = (self.env(), self.split.on()); let b = &mut self.hub.backs[k]; b.used = Instant::now(); if b.fails > 2 { return false; }
        if !b.on() {
            let Some(w) = &b.ext.back else { return false }; let (path, src) = if w.page.is_empty() { ("_fondo.html", w.files.iter().map(|f| format!("<script src=\"/{}\"{}></script>", escape_html(f.trim_start_matches('/')), if w.module { " type=module" } else { "" })).collect::<String>().into_bytes()) } else { (&w.page[..], b.ext.read(&w.page).unwrap_or_default()) };
            if apart {
                let (e, url) = (b.ext.clone(), b.ext.url(path)); let t = &mut b.tab; t.gen_ += 1; t.page_gen = t.gen_; let (tab, g) = (t.id, t.gen_); let Some(id) = self.house(&url) else { self.hub.backs[k].fails += 1; return false }; let mut a = Away::new(id, g, &url, true, false); a.own = Some(e.clone()); let b = &mut self.hub.backs[k]; b.tab.away = Some(a); b.rest = 0; if let Some(n) = n { b.mail.push(n); } self.sync();
                self.split.send(id, tab, g, In::Load(Box::new(wire::Trip { url, body: src, ctype: "text/html".into(), csp: String::new(), public: true, posted: false, hist: 1, sy: 0., pack: Default::default(), kin: None, own: Some((e.guest(), true)) }))); return true;
            }
            let mut p = Page::new(&b.ext.url(path), src, env); p.ext = Some(b.ext.clone()); p.store = self.stores.entry(net::origin(&p.url)).or_default().clone(); let t = &mut b.tab; t.gen_ += 1; t.page_gen = t.gen_; p.tag = (t.id, t.gen_); t.page = Some(Box::new(p)); Page::boot(&mut t.page, vec![]); Page::js(&mut t.page, |v| v.d.live = true); self.gets(BACK + k, false);
        }
        let b = &mut self.hub.backs[k]; if let Some(n) = n { b.mail.push(n); } b.on()
    }
    fn stop_back(&mut self, k: usize) { let b = &mut self.hub.backs[k]; b.tab.away = None; if let Some(mut p) = b.tab.page.take() { let l = p.js.as_mut().map_or_else(|| std::mem::take(&mut p.log), |v| std::mem::take(&mut v.log)); b.note(l); } }
    /// Reparte lo que esperaba a que arrancaran, para los que llevan un rato sin nada que hacer, guarda lo cambiado y cuenta lo de las pestañas. Dice cuánto falta para volver a mirar.
    pub(super) fn ext_tick(&mut self) -> Option<Duration> {
        let mut next = self.ext_net(); let mut soon = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));
        for k in 0..self.hub.backs.len() {
            let b = &mut self.hub.backs[k]; if b.tab.page.is_none() && b.tab.away.is_none() { continue; } let a = Addr { tab: b.tab.id, gen_: b.tab.page_gen, who: 0 };
            if !b.on() { b.fails += 1; b.mail.clear(); b.log.push("El guion de fondo se ha detenido.".into()); self.stop_back(k); continue; }   // ha fallado o se ha pasado de memoria o de tiempo
            if b.loaded() { b.known = true; for n in std::mem::take(&mut b.mail) { let hears = n.name.starts_with('#') || self.hub.ears.iter().any(|e| e.0 == a && e.2 == n.name); if hears { self.give(a, &n); } else if n.name == "runtime.onConnect" { for p in &mut self.hub.ports { if n.a.starts_with(&format!("[\"{}\"", p.id)) { p.b.retain(|&b| b != a); p.deaf = p.b.is_empty(); } } } else if let Some(id) = n.id { self.answered(a, id, "absent", ""); } } }
            let b = &self.hub.backs[k]; if b.ext.back.as_ref().is_some_and(|w| w.always) { continue; } let idle = b.used.elapsed();
            let held = !b.loaded() || b.asking() || self.hub.talks.iter().any(|t| t.to.contains(&a)) || self.hub.nets.l.iter().any(|w| w.a == a); if idle >= self.hub.linger && (!held || (idle >= self.hub.linger * 10 && !b.guards())) { self.stop_back(k); plat::trim(); } else { soon(self.hub.linger.saturating_sub(idle).max(Duration::from_millis(if idle >= self.hub.linger { 1000 } else { 1 }))); }
        }
        // Alarmas que ya tocan. Las que se pasaron con el navegador cerrado suenan una vez.
        let now = now_ms(); while let Some(k) = self.hub.alarms.iter().position(|a| a.at <= now) {
            let mut a = self.hub.alarms.swap_remove(k); let (host, s) = (a.host.clone(), a.json()); if a.every > 0. { let ms = a.every * 60000.; a.at += ms * ((now - a.at) / ms).floor() + ms; self.hub.alarms.push(a); } else if let Some(e) = self.guard.exts.list.iter().find(|e| e.host == host).cloned() { self.kept("alarmas", &e, true).cut(&a.name); }
            self.send(&host, Note { name: "alarms.onAlarm".into(), a: format!("[{s}]"), from: String::new(), id: None }, |_| true);
        }
        if let Some(t) = self.hub.alarms.iter().map(|a| a.at).min_by(f64::total_cmp) { soon(Duration::from_secs_f64(((t - now) / 1000.).clamp(0.001, 86400.))); }
        // Mensajes cuyo destinatario ha desaparecido sin contestar.
        for k in (0..self.hub.talks.len()).rev() { let t = &self.hub.talks[k]; let (from, req) = (t.from, t.req); if !self.alive(from) { self.hub.talks.remove(k); continue; } let to: Vec<Addr> = t.to.iter().copied().filter(|&a| self.alive(a)).collect(); if to.is_empty() { self.hub.talks.remove(k); self.reply(from, req, Err(GONE.into())); } else { self.hub.talks[k].to = to; } }
        // Conexiones con un lado que ya no está.
        for k in (0..self.hub.ports.len()).rev() { let p = &self.hub.ports[k]; let (a, on) = (p.a, self.alive(p.a)); let b: Vec<Addr> = p.b.iter().copied().filter(|&b| self.alive(b)).collect(); if on && !b.is_empty() { self.hub.ports[k].b = b; continue; } let p = self.hub.ports.remove(k); if on { self.give(a, &Note::new("#shut", format!("[{},{}]", quote(&p.key), quote(if p.deaf { NOBODY } else { "" })))); } for x in b { self.pass(x, Note::new("#shut", format!("[\"{}\",\"\"]", p.id))); } }
        self.keep_jar(); if let Some(d) = self.card_tick() { soon(d); } let news = { let mut j = self.net.jar.lock().unwrap_or_else(|e| e.into_inner()); if j.news.is_empty() { vec![] } else { std::mem::take(&mut j.news) } };
        for (c, gone, why) in news { for e in self.guard.exts.list.clone() { if e.on && e.has("cookies") && App::owns(&e, &c) { self.send(&e.host, Note::new("cookies.onChanged", format!("[{{\"removed\":{gone},\"cookie\":{},\"cause\":\"{why}\"}}]", c.json())), |_| true); } } }
        if self.hub.was.is_some() { self.tab_news(); }
        for a in self.hub.areas.values_mut() { if let Some(t) = a.dirty { let d = Duration::from_millis(500).saturating_sub(t.elapsed()); if d.is_zero() { a.save(); } else { soon(d); } } } next
    }
    /// Al cerrar, o cuando se recoge lo que sobra: lo guardado va al disco y deja de ocupar memoria.
    pub fn ext_save(&mut self) { for a in self.hub.areas.values_mut() { a.save(); } self.hub.areas.retain(|_, a| a.file.is_none()); }
    /// Lo que han escrito las extensiones en la consola, con su nombre delante.
    pub(super) fn ext_log(&self) -> Vec<String> {
        let mut o = vec![]; if let Some(p) = self.tabs.get(self.cur).and_then(|t| t.page.as_ref()) { for w in &p.worlds { o.extend(w.js.as_ref().map_or(&w.log, |v| &v.log).iter().map(|l| format!("[{}] {l}", w.ext.name))); } }
        for b in &self.hub.backs { let now = b.tab.page.as_ref().and_then(|p| p.js.as_ref()).map(|v| &v.log); o.extend(b.log.iter().chain(now.into_iter().flatten()).map(|l| format!("[{}, fondo] {l}", b.ext.name))); } o
    }
    pub(super) fn ext_state(&self, e: &Extension) -> &'static str { match self.hub.backs.iter().find(|b| b.ext.host == e.host) { None => "", Some(b) if b.on() => "Guion de fondo en marcha.", Some(b) if b.fails > 2 => "Guion de fondo apagado: ha fallado varias veces.", Some(_) => "Guion de fondo dormido." } }

    // ---------- avisos y mensajes ----------
    pub(super) fn give(&mut self, a: Addr, n: &Note) { let Some(i) = self.find(a.tab) else { return }; if let Some(b) = self.hub.back(i) { b.used = Instant::now(); } match n.id { Some(id) => self.hand(i, a, "msg", &[&n.a, &n.from], &[id as f64]), None => self.hand(i, a, "happen", &[&n.name, &n.a], &[]) } }
    /// Lleva algo a una máquina de JavaScript, viva donde viva su página.
    fn hand(&mut self, i: usize, a: Addr, hook: &str, s: &[&str], n: &[f64]) { if let Some(to) = self.away_at(i, a.gen_) { self.split.send(to, a.tab, a.gen_, In::Tell((a.who, hook.into(), s.iter().map(|s| s.to_string()).collect(), n.to_vec()))); } else if let Some(t) = self.at(i) { Page::vm(&mut t.page, a.who, |v| v.native_top(|v| web::tell(v, hook, None, s, n))); } }
    /// Como `give`, pero si el guion de fondo está arrancando espera su turno detrás de lo anterior.
    fn pass(&mut self, a: Addr, n: Note) { if let Some(b) = self.hub.backs.iter_mut().find(|b| b.tab.id == a.tab && b.tab.page_gen == a.gen_ && !b.loaded()) { b.mail.push(n); } else { self.give(a, &n); } }
    pub(super) fn reply(&mut self, a: Addr, req: u32, r: Result<String, String>) { if !self.alive(a) { return; } let Some(i) = self.find(a.tab) else { return }; let (bad, s) = match &r { Ok(s) => (false, s), Err(s) => (true, s) }; self.hand(i, a, "reply", &[s], &[req as f64, bad as u8 as f64]); }
    /// Entrega algo a las partes de una extensión que lo escuchan y cumplen `ok`; si le interesa a su guion de fondo y está dormido, lo despierta. Dice a quién ha llegado.
    pub(super) fn send(&mut self, host: &str, n: Note, ok: impl Fn(Addr) -> bool) -> Vec<Addr> {
        let mut l: Vec<Addr> = self.hub.ears.iter().filter(|e| e.1 == host && e.2 == n.name && ok(e.0)).map(|e| e.0).collect(); l.retain(|&a| self.alive(a)); let back = self.hub.backs.iter().position(|b| b.ext.host == host);
        if let Some(k) = back { let b = &self.hub.backs[k]; let me = Addr { tab: b.tab.id, gen_: b.tab.page_gen, who: 0 }; l.retain(|&a| a != me || b.loaded()); if (!b.on() || !b.loaded()) && (!b.known || b.wants.contains(&n.name)) && ok(Addr { gen_: 0, ..me }) { if self.wake_back(k, Some(n.clone())) { let t = &self.hub.backs[k].tab; let a = Addr { tab: t.id, gen_: t.page_gen, who: 0 }; for &a in &l { self.give(a, &n); } l.push(a); return l; } } }
        for &a in &l { self.give(a, &n); } l
    }
    fn answered(&mut self, me: Addr, id: u32, how: &str, s: &str) {
        let Some(k) = self.hub.talks.iter().position(|t| t.id == id && t.to.contains(&me)) else { return }; let t = &mut self.hub.talks[k]; let (from, req) = (t.from, t.req);
        let r = match how { "ok" => Ok(s.to_string()), "err" => Err(s.to_string()), _ => { t.heard |= how == "none"; t.to.retain(|&a| a != me); if !t.to.is_empty() { return; } if t.heard { Ok(String::new()) } else { Err(NOBODY.into()) } } }; self.hub.talks.remove(k); self.reply(from, req, r);
    }
    /// Manda un mensaje y apunta quién puede contestarlo.
    fn talk(&mut self, i: usize, me: Addr, e: &Extension, req: u32, s: &str, ok: impl Fn(Addr) -> bool) -> Result<Option<String>, String> {
        let from = self.whoami(i, e); self.hub.last += 1; let id = self.hub.last; let to = self.send(&e.host, Note { name: "runtime.onMessage".into(), a: s.into(), from, id: Some(id) }, |a| a != me && !(a.tab == me.tab && a.gen_ == 0) && ok(a)); if to.is_empty() { return Err(NOBODY.into()); } self.hub.talks.push(Talk { id, from: me, req, to, heard: false }); Ok(None)
    }

    /// Quién manda algo, tal como se lo dice a quien lo recibe.
    fn whoami(&mut self, i: usize, e: &Extension) -> String { let url = self.at(i).and_then(|t| t.here()).unwrap_or("").to_string(); let tab = if i < BACK { format!(",\"tab\":{}", self.tab_json(i, e)) } else { String::new() }; format!("{{\"id\":{},\"url\":{},\"origin\":{},\"frameId\":0{tab}}}", quote(&e.host), quote(&url), quote(&net::origin(&url))) }
    // Conexiones que siguen abiertas. Quien la abre la llama por el número que le puso; los demás, por el que le da la aplicación.
    fn ext_port(&mut self, i: usize, me: Addr, e: &Rc<Extension>, op: &str, l: &[String]) -> Result<(), String> {
        let arg = |k: usize| l.get(k).map_or("", |s| &s[..]); let key = arg(0);
        if op == "port" {
            if self.hub.ports.len() > 2000 { return Err("Too many ports.".into()); } let to = arg(2); if !to.is_empty() && me.who > 0 { return Err("Not available in content scripts.".into()); } let from = self.whoami(i, e); self.hub.last += 1; let id = self.hub.last; let to_tab = to.parse::<u32>().unwrap_or(0);
            let n = Note::new("runtime.onConnect", format!("[\"{id}\",{},{from}]", quote(arg(1)))); self.hub.ports.push(Port { id, a: me, key: key.into(), b: vec![], deaf: false }); let b = self.send(&e.host, n, |a| a != me && !(a.tab == me.tab && a.gen_ == 0) && if to.is_empty() { a.who == 0 } else { a.tab == to_tab });
            if b.is_empty() { self.hub.ports.pop(); self.give(me, &Note::new("#shut", format!("[{},{}]", quote(key), quote(NOBODY)))); } else if let Some(p) = self.hub.ports.iter_mut().find(|p| p.id == id) { p.b = b; } return Ok(());
        }
        let Some(k) = self.hub.ports.iter().position(|p| (p.a == me && p.key == key) || (p.b.contains(&me) && p.id.to_string() == key)) else { return Ok(()) }; let p = &self.hub.ports[k]; let mine = p.a == me && p.key == key; let (to, name): (Vec<Addr>, String) = if mine { (p.b.clone(), quote(&p.id.to_string())) } else { (vec![p.a], quote(&p.key)) };
        if op == "post" { for a in to { self.pass(a, Note::new("#post", format!("[{name},{}]", arg(1)))); } return Ok(()); }
        if !mine { let p = &mut self.hub.ports[k]; p.b.retain(|&b| b != me); if !p.b.is_empty() { return Ok(()); } } self.hub.ports.remove(k); for a in to { self.pass(a, Note::new("#shut", format!("[{name},\"\"]"))); } Ok(())
    }

    // ---------- permisos que se piden sobre la marcha ----------
    fn granted(e: &Extension, p: &str) -> bool { if p.contains("://") || p == "<all_urls>" { e.hosts.iter().chain(e.extra.borrow().iter()).any(|h| within(p, h)) } else { e.has(p) } }
    fn ext_perms(&mut self, me: Addr, e: &Rc<Extension>, req: u32, op: &str, l: &[String]) -> Result<Option<String>, String> {
        let yes = |b: bool| Ok(Some(b.to_string()));
        match op {
            "perms" => { let x = e.extra.borrow(); let q = |web: bool| { let mut v: Vec<String> = e.perms.iter().chain(&e.hosts).chain(x.iter()).filter(|p| (p.contains("://") || *p == "<all_urls>") == web).map(|p| quote(p)).collect(); v.sort(); v.dedup(); v.join(",") }; Ok(Some(format!("{{\"permissions\":[{}],\"origins\":[{}]}}", q(false), q(true)))) }
            "perm-has" => yes(l.iter().all(|p| App::granted(e, p))),
            "perm-del" => { if l.iter().any(|p| e.perms.contains(p) || e.hosts.contains(p)) { return Err("You cannot remove required permissions.".into()); } let n = e.extra.borrow().len(); e.extra.borrow_mut().retain(|x| !l.contains(x)); for p in l { self.kept("permisos", e, true).cut(p); } let did = e.extra.borrow().len() < n; if did { self.perm_news(e, "permissions.onRemoved", l); } yes(did) }
            _ => {
                let new: Vec<String> = l.iter().filter(|p| !App::granted(e, p)).cloned().collect(); if new.is_empty() { return yes(true); } if let Some(p) = new.iter().find(|p| !e.optional.iter().any(|o| within(p, o))) { return Err(format!("Only permissions specified in the manifest may be requested: '{p}'.")); }
                if !self.gesture() { return Err("This function must be called during a user gesture".into()); } if self.hub.cards.iter().any(|c| c.host == e.host && c.ask.is_some()) { return Err("Another request is pending.".into()); }
                let (web, own): (Vec<&String>, Vec<&String>) = new.iter().partition(|p| p.contains("://") || *p == "<all_urls>"); let join = |l: &[&String]| l.iter().map(|s| &s[..]).collect::<Vec<_>>().join(", "); let mut text = String::from(loc("Pide más permisos.")); if !web.is_empty() { text += " "; text += &loc(&format!("Ver y cambiar lo que hay en: {}.", if web.iter().any(|p| matches!(&p[..], "<all_urls>" | "*://*/*" | "https://*/*" | "http://*/*")) { "todas las webs".into() } else { join(&web) })); } if !own.is_empty() { text += " "; text += &loc(&format!("Usar: {}.", join(&own))); }
                self.new_card(Card { host: e.host.clone(), title: e.name.clone(), text, icon: e.icon.clone(), buttons: vec![loc("Permitir").into(), loc("No permitir").into()], stay: true, ask: Some((me, req, new)), ..Default::default() }); Ok(None)
            }
        }
    }
    /// La persona ha contestado a una pregunta de permisos.
    pub(super) fn perm_answer(&mut self, host: &str, (me, req, l): (Addr, u32, Vec<String>), yes: bool) {
        if let Some(e) = self.guard.exts.list.iter().find(|e| yes && e.on && e.host == host).cloned() { for p in &l { self.kept("permisos", &e, true).put(p.clone(), "1".into()); } e.extra.borrow_mut().extend(l.iter().cloned()); self.send(host, Note::new("#grant", format!("[[{}]]", l.iter().map(|p| quote(p)).collect::<Vec<_>>().join(","))), |a| a.gen_ > 0); self.perm_news(&e, "permissions.onAdded", &l); } self.reply(me, req, Ok(yes.to_string()));
    }
    fn perm_news(&mut self, e: &Extension, name: &str, l: &[String]) { let q = |web: bool| l.iter().filter(|p| (p.contains("://") || *p == "<all_urls>") == web).map(|p| quote(p)).collect::<Vec<_>>().join(","); let a = format!("[{{\"permissions\":[{}],\"origins\":[{}]}}]", q(false), q(true)); self.send(&e.host, Note::new(name, a), |_| true); }

    // ---------- cookies ----------
    /// ¿Tiene permiso sobre la web de esta cookie?
    fn owns(e: &Extension, c: &Cookie) -> bool { e.may(&format!("https://{}{}", c.domain, c.path)) || (!c.secure && e.may(&format!("http://{}{}", c.domain, c.path))) }
    fn ext_cookies(&mut self, e: &Extension, op: &str, l: &[String]) -> Result<Option<String>, String> {
        if !e.has("cookies") { return Err("The 'cookies' permission is missing in the manifest.".into()); } let j = l.first().and_then(|s| json(s.as_bytes())).unwrap_or(J::Null); let (s, has) = (|k: &str| j.get(k).str(), |k: &str| *j.get(k) != J::Null);
        let u = if has("url") { let u = net::parse(s("url").as_bytes()).filter(|u| u.web()).ok_or(format!("Invalid url: \"{}\".", s("url")))?; if !e.may(s("url")) { return Err(format!("No host permissions for cookies at url: \"{}\".", s("url"))); } Some(u) } else { None }; let mut jar = self.net.jar.lock().unwrap_or_else(|e| e.into_inner()); let yes = |k: &str| *j.get(k) == J::Bool(true);
        match (op, u) {
            ("cookies", u) => { let d = s("domain").trim_start_matches('.').to_ascii_lowercase(); let mut v: Vec<&Cookie> = jar.l.iter().filter(|c| u.as_ref().is_none_or(|u| c.fits(u)) && App::owns(e, c) && (!has("name") || c.name == s("name")) && (d.is_empty() || crate::ext::under(&c.domain, &d)) && (!has("path") || c.path == s("path")) && (!has("secure") || c.secure == yes("secure")) && (!has("session") || c.until.is_none() == yes("session"))).collect(); v.sort_by_key(|c| std::cmp::Reverse(c.path.len())); Ok(Some(format!("[{}]", v.iter().map(|c| c.json()).collect::<Vec<_>>().join(",")))) }
            ("cookie-set", Some(u)) => {
                let bad = |e: &str| format!("Failed to parse or set cookie named \"{}\" ({e}).", s("name")); if s("value").contains(';') || s("name").contains([';', '=']) { return Err(bad("invalid value")); } let mut a = format!("{}={}", s("name"), s("value")); for k in ["domain", "path"] { if s(k).contains(';') { return Err(bad(k)); } if has(k) { a += &format!("; {k}={}", s(k)); } } if yes("secure") { a += "; secure"; } if yes("httpOnly") { a += "; httponly"; } if let Some(k) = crate::cookies::SAME.iter().position(|x| *x == s("sameSite")).filter(|&k| k > 0) { a += &format!("; samesite={}", ["", "lax", "strict", "none"][k]); }
                if let J::Num(t) = j.get("expirationDate") { a += &format!("; max-age={}", t - now_ms() / 1000.); } jar.set(&u, &a, true); let r = jar.l.iter().filter(|c| c.name == s("name") && c.value == s("value")).max_by_key(|c| c.age()).map(|c| c.json()); if r.is_none() && *j.get("expirationDate") == J::Null { return Err(bad("not allowed")); } Ok(Some(r.unwrap_or("null".into())))
            }
            ("cookie-del", Some(u)) => { let n = s("name"); let did = jar.drop_if(|c| c.name == n && c.fits(&u), "explicit"); Ok(Some(if did { format!("{{\"url\":{},\"name\":{},\"storeId\":\"0\"}}", quote(s("url")), quote(n)) } else { "null".into() })) }
            _ => Err("Missing required property 'url'.".into()),
        }
    }

    /// Ha terminado un script que metió una extensión en una página.
    pub(super) fn ext_done(&mut self, i: usize, who: u32, id: u32, how: &str, s: &str) { let Some(t) = self.at(i) else { return }; let me = Addr { tab: t.id, gen_: t.page_gen, who }; if let Some(l) = link() { return l.send(me.tab, me.gen_, Out::Done((who, id, how.into(), s.into()))); } self.answered(me, id, how, if how == "err" { s.lines().next().unwrap_or("") } else { s }); }

    // ---------- meter código y estilos ----------
    /// Sitio de una página, para recordar que la persona ha usado una extensión en él.
    fn place_of(u: &str) -> String { let o = net::origin(u); if o == "null" { bare(u).into() } else { o } }
    /// La persona acaba de usar esta extensión en la pestaña de delante: si pide `activeTab`, puede tocarla mientras siga en ese sitio.
    pub(super) fn ext_lend(&mut self, e: &Extension) { if !e.has("activeTab") { return; } let t = &mut self.tabs[self.cur]; let Some(u) = t.here().filter(|u| web(u) || scheme(u) == "file") else { return };   // ni las páginas del navegador ni las de otras extensiones
        let x = (e.host.clone(), App::place_of(u)); t.lent.retain(|l| l.1 == x.1); if !t.lent.contains(&x) { t.lent.push(x); } }
    fn lent(&self, e: &Extension, k: usize) -> bool { let t = &self.tabs[k]; !t.lent.is_empty() && t.here().is_some_and(|u| { let o = App::place_of(u); t.lent.iter().any(|l| l.0 == e.host && l.1 == o) }) }
    /// Pestaña cuya página puede tocar esta extensión. Manda la página que hay, no la dirección a la que esté yendo.
    fn reach(&self, e: &Extension, id: &str) -> Result<usize, String> {
        let k = if id.is_empty() { self.cur } else { self.tabs.iter().position(|t| t.id.to_string() == id).ok_or(format!("No tab with id: {id}."))? }; let Some(u) = self.tabs[k].here() else { return Err("Cannot access a tab that is discarded or has not loaded yet.".into()) };
        if e.may(u) || self.lent(e, k) { Ok(k) } else { Err("Cannot access contents of the page. Extension manifest must request permission to access the respective host.".into()) }
    }
    /// Máquina en la que meter código en una página: la suya o, si es esta extensión la que no tenía ninguna, una nueva.
    pub(super) fn seat_in(&mut self, k: usize, e: &Rc<Extension>, main: bool) -> Result<u32, String> {
        if let Some(a) = &mut self.tabs[k].away { if main { return Ok(0); } let i = a.exts.iter().position(|x| x.host == e.host).unwrap_or_else(|| { a.exts.push(e.clone()); a.exts.len() - 1 }); return Ok(i as u32 + 1); }   // su proceso las numera igual
        let see = k == self.cur && !self.hidden; let t = &mut self.tabs[k]; let n = t.hist.len(); let off = || Err("JavaScript has been turned off in this page.".to_string()); let Some(p) = &mut t.page else { return off() }; let world = p.worlds.iter().position(|w| w.ext.host == e.host);
        let who = if main { if p.js.is_some() { return Ok(0); } if p.wants_js() { return off(); } Page::boot(&mut t.page, vec![]); 0 } else if let Some(i) = world { return if p.worlds[i].js.is_some() { Ok(i as u32 + 1) } else { off() }; } else { let who = p.worlds.len() as u32 + 1; Page::enter(&mut t.page, e.clone(), vec![]); who };
        Page::vm(&mut t.page, who, |v| { v.d.live = true; v.d.visible = see; v.d.hist = n; }); Ok(who)
    }
    /// Textos de archivos suyos, o los que da tal cual.
    fn texts(e: &Extension, kind: &str, l: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> { l.iter().map(|s| if kind == "file" { Ok((e.url(s), e.read(s).ok_or(format!("Could not load file: '{s}'."))?)) } else { Ok((String::new(), s.clone().into_bytes())) }).collect() }
    fn ext_script(&mut self, me: Addr, e: &Rc<Extension>, req: u32, op: &str, l: &[String]) -> Result<Option<String>, String> {
        let arg = |k: usize| l.get(k).map_or("", |s| &s[..]); let done = || Ok(Some(String::new())); let tail = |k: usize| l.get(k..).unwrap_or(&[]);
        if !(e.has("scripting") || (e.v2 && matches!(op, "exec" | "css"))) { return Err("The 'scripting' permission is missing in the manifest.".into()); }
        match op {
            "exec" => {
                let k = self.reach(e, arg(0))?; let code = App::texts(e, arg(2), tail(3))?; if code.is_empty() { return Err("Nothing to execute.".into()); } let who = self.seat_in(k, e, arg(1) == "MAIN")?; self.hub.last += 1; let id = self.hub.last; let t = &mut self.tabs[k]; let to = Addr { tab: t.id, gen_: t.page_gen, who };
                if let Some(a) = &t.away { self.split.send(a.proc_, to.tab, to.gen_, In::Exec((e.guest(), who, id, code))); } else { Page::vm(&mut t.page, who, |v| v.native_top(|v| web::exec(v, id, code))); } self.hub.talks.push(Talk { id, from: me, req, to: vec![to], heard: true }); Ok(None)
            }
            "css" => {
                let k = self.reach(e, arg(0))?; let mut s: Vec<u8> = App::texts(e, arg(2), tail(3))?.into_iter().flat_map(|x| x.1.into_iter().chain([b'\n'])).collect::<Vec<_>>().text().replace(MY_ID, &e.host).into_bytes(); s.push(b'\n'); let add = arg(1) == "add"; if s.len() > CSS_MAX { return Err("Too much CSS.".into()); } if let Some(a) = &self.tabs[k].away { self.split.send(a.proc_, self.tabs[k].id, a.gen_, In::Css((add, s))); } else { self.css_in(k, add, s)?; } done()
            }
            // Scripts que se registran para las próximas páginas: (¿dura?, nombre, datos), varias veces.
            "script-new" | "script-set" => {
                for x in l.chunks_exact(3) { let had = [true, false].iter().any(|&d| self.kept("guiones", e, d).map.contains_key(&x[1])); if x[1].is_empty() || x[1].starts_with('_') { return Err("Script's ID must not be empty or start with '_'.".into()); } if had && op == "script-new" { return Err(format!("Duplicate script ID '{}'", x[1])); } if !had && op == "script-set" { return Err(format!("Nonexistent script ID '{}'", x[1])); } }
                for x in l.chunks_exact(3) { let old = [true, false].iter().find_map(|&d| self.kept("guiones", e, d).cut(&x[1])).unwrap_or("{}".into()); let a = self.kept("guiones", e, x[0] == "true"); if a.size + x[2].len() > QUOTA { return Err("Too many scripts.".into()); } a.put(x[1].clone(), merge(&old, &x[2])); } done()
            }
            "scripts" => { let mut v = vec![]; for d in [true, false] { v.extend(self.kept("guiones", e, d).map.values().cloned()); } Ok(Some(format!("[{}]", v.join(",")))) }
            _ => { for d in [true, false] { let a = self.kept("guiones", e, d); let ks: Vec<String> = if l.is_empty() { a.map.keys().cloned().collect() } else { l.to_vec() }; for k in ks { a.cut(&k); } } done() }
        }
    }
    /// Pone o quita estilos de una extensión en la página de una pestaña.
    pub(super) fn css_in(&mut self, k: usize, add: bool, s: Vec<u8>) -> Result<(), String> {
        let front = k == self.cur; let Some(p) = &mut self.tabs[k].page else { return Ok(()) }; let own = p.own_css;
        if add { if own + s.len() > CSS_MAX { return Err("Too much CSS.".into()); } p.own_css += s.len(); p.injected.splice(own..own, s); } else { let Some(at) = p.injected[..own].windows(s.len()).rposition(|w| w == s) else { return Ok(()) }; p.injected.drain(at..at + s.len()); p.own_css -= s.len(); } p.style_dirty = true; if front { self.cmd(Cmd::View); } Ok(())
    }
    /// Scripts y estilos registrados sobre la marcha que tocan a esta dirección, si la extensión tiene permiso en ella.
    pub(super) fn registered(&mut self, url: &str) -> Vec<(Rc<Extension>, Script, Vec<String>)> {
        let Some(u) = net::parse(url.as_bytes()) else { return vec![] }; let mut o = vec![]; let l: Vec<Rc<Extension>> = self.guard.exts.list.iter().filter(|e| e.on && e.has("scripting") && e.may(url)).cloned().collect();
        for e in l { for d in [true, false] { for v in self.kept("guiones", &e, d).map.values() { let Some(j) = json(v.as_bytes()) else { continue }; let s = Script::of(&j); if s.fits(&u) { o.push((e.clone(), s, j.get("css").texts())); } } } } o
    }

    // ---------- alarmas ----------
    fn ext_alarm(&mut self, e: &Extension, op: &str, l: &[String]) -> Result<Option<String>, String> {
        if !e.has("alarms") { return Err("The 'alarms' permission is missing in the manifest.".into()); } let name = l.first().cloned().unwrap_or_default(); let mine = |a: &Alarm| a.host == e.host;
        match op {
            "alarm" => { let num = |k: usize| l.get(k).and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite()).unwrap_or(0.); let least = self.hub.least.as_secs_f64() * 1000.; if self.hub.alarms.iter().filter(|a| mine(a)).count() >= 500 { return Err("An extension cannot have more than 500 active alarms.".into()); } self.hub.alarms.retain(|a| !(mine(a) && a.name == name)); let every = num(2); let a = Alarm { host: e.host.clone(), name: name.clone(), at: num(1).max(now_ms() + least), every: if every > 0. { every.max(least / 60000.).max(0.001) } else { 0. } }; self.kept("alarmas", e, true).put(name, a.json()); self.hub.alarms.push(a); Ok(Some(String::new())) }
            "alarms" => { let mut v: Vec<&Alarm> = self.hub.alarms.iter().filter(|a| mine(a)).collect(); v.sort_by(|a, b| a.name.cmp(&b.name)); Ok(Some(format!("[{}]", v.iter().map(|a| a.json()).collect::<Vec<_>>().join(",")))) }
            _ => { let n = self.hub.alarms.len(); let gone: Vec<String> = self.hub.alarms.extract_if(.., |a| mine(a) && (l.is_empty() || a.name == name)).map(|a| a.name).collect(); for k in gone { self.kept("alarmas", e, true).cut(&k); } Ok(Some((l.is_empty() || n != self.hub.alarms.len()).to_string())) }
        }
    }

    // ---------- pestañas ----------
    pub(super) fn busy_tab(t: &Tab) -> bool { t.loading || t.next.is_some() || t.coming.is_some() || t.away.as_ref().is_some_and(|a| a.busy) || t.page.as_ref().is_some_and(|p| p.vms().any(|(_, v)| !v.d.settled())) }
    fn sees(&self, e: &Extension, url: &str) -> bool { e.has("tabs") || e.may(url) || self.guard.exts.owner(url).is_some_and(|o| o.host == e.host) }
    /// Una pestaña tal como la ve una extensión: la dirección y el título, solo con permiso.
    pub(super) fn tab_json(&self, k: usize, e: &Extension) -> String {
        let t = &self.tabs[k]; let on = k == self.cur; let more = if self.sees(e, t.shown()) || self.lent(e, k) { format!(",\"url\":{},\"title\":{}", quote(t.shown()), quote(t.name())) } else { String::new() };
        format!("{{\"id\":{},\"index\":{k},\"windowId\":1,\"active\":{on},\"highlighted\":{on},\"selected\":{on},\"pinned\":false,\"incognito\":false,\"audible\":false,\"discarded\":{},\"autoDiscardable\":true,\"groupId\":-1,\"status\":\"{}\",\"width\":{},\"height\":{}{more}}}", t.id, t.nap, if App::busy_tab(t) { "loading" } else { "complete" }, self.vw, self.vh)
    }
    fn tab_list(&self) -> (u32, Vec<(u32, String, String, bool)>) { (self.tabs.get(self.cur).map_or(0, |t| t.id), self.tabs.iter().map(|t| (t.id, t.shown().to_string(), t.name().to_string(), App::busy_tab(t))).collect()) }
    /// Cuenta a las extensiones que lo escuchan lo que ha cambiado en las pestañas.
    fn tab_news(&mut self) {
        let new = self.tab_list(); if self.hub.was.as_ref() == Some(&new) { return; } let Some(old) = self.hub.was.replace(new.clone()) else { return };
        for e in self.guard.exts.list.clone() {
            if !e.on || !(self.hub.ears.iter().any(|x| x.1 == e.host && x.2.starts_with("tabs.")) || self.hub.backs.iter().any(|b| b.ext.host == e.host && b.wants.iter().any(|w| w.starts_with("tabs.")))) { continue; } let mut l = vec![];
            for o in &old.1 { if !new.1.iter().any(|n| n.0 == o.0) { l.push(("tabs.onRemoved", format!("[{},{{\"windowId\":1,\"isWindowClosing\":false}}]", o.0))); } }
            for (k, n) in new.1.iter().enumerate() {
                let o = old.1.iter().find(|o| o.0 == n.0); if o.is_none() { l.push(("tabs.onCreated", format!("[{}]", self.tab_json(k, &e)))); } let see = self.sees(&e, &n.1); let mut c = vec![];
                if o.is_none_or(|o| o.3 != n.3 || (n.3 && o.1 != n.1)) { c.push(format!("\"status\":\"{}\"", if n.3 { "loading" } else { "complete" })); } if see && o.is_none_or(|o| o.1 != n.1) { c.push(format!("\"url\":{}", quote(&n.1))); } if see && o.is_some_and(|o| o.2 != n.2) { c.push(format!("\"title\":{}", quote(&n.2))); }
                if !c.is_empty() { l.push(("tabs.onUpdated", format!("[{},{{{}}},{}]", n.0, c.join(","), self.tab_json(k, &e)))); }
            }
            if old.0 != new.0 { l.push(("tabs.onActivated", format!("[{{\"tabId\":{},\"windowId\":1}}]", new.0))); } for (name, a) in l { self.send(&e.host, Note { name: name.into(), a, from: String::new(), id: None }, |_| true); }
        }
    }
    /// Dirección que una extensión puede abrir: la web o sus propias páginas.
    fn may_open(&self, i: usize, e: &Extension, url: &str) -> Result<String, String> { let base = if i >= BACK { e.url("") } else { self.tabs[i].url.clone() }; let u = net::resolve(&base, url.as_bytes()); if web(&u) || self.guard.exts.owner(&u).is_some_and(|o| o.host == e.host) { Ok(u) } else { Err(format!("Cannot open url: \"{url}\".")) } }

    // ---------- peticiones ----------
    /// Un script de una extensión pide algo.
    pub(super) fn ext_ask(&mut self, i: usize, who: u32, req: u32, op: &str, l: &[String]) {
        let Some(t) = self.at(i) else { return }; let me = Addr { tab: t.id, gen_: t.page_gen, who }; if let Some(w) = link() { return w.send(me.tab, me.gen_, Out::Ext((who, req, op.into(), l.to_vec()))); } let Some(e) = t.page.as_ref().and_then(|p| if who == 0 { p.ext.clone() } else { Some(p.worlds.get(who as usize - 1)?.ext.clone()) }).or_else(|| { let a = t.away.as_ref()?; if who == 0 { a.own.clone() } else { a.exts.get(who as usize - 1).cloned() } }) else { return };
        if !self.runs(&e.host) { return; } if let Some(b) = self.hub.back(i) { b.used = Instant::now(); } match self.ext_do(i, me, &e, req, op, l) { Ok(None) => {} Ok(Some(s)) => self.reply(me, req, Ok(s)), Err(s) => self.reply(me, req, Err(s)) }
    }
    /// `None`: se contestará más tarde, o no hace falta.
    pub(super) fn ext_do(&mut self, i: usize, me: Addr, e: &Rc<Extension>, req: u32, op: &str, l: &[String]) -> Result<Option<String>, String> {
        let arg = |k: usize| l.get(k).map_or("", |s| &s[..]); let done = || Ok(Some(String::new()));
        match op {
            "listen" => { let n = arg(0).to_string(); if n.starts_with("tabs.") { if me.who > 0 { return Ok(None); } if self.hub.was.is_none() { self.hub.was = Some(self.tab_list()); } } if n.starts_with("cookies.") { self.net.jar.lock().unwrap_or_else(|e| e.into_inner()).watch = true; } if let Some(b) = self.hub.back(i) { let w = &mut b.wants; if !w.contains(&n) { w.push(n.clone()); } } let mut ears = std::mem::take(&mut self.hub.ears); ears.retain(|x| self.alive(x.0)); if ears.len() < 5000 { ears.push((me, e.host.clone(), n)); } self.hub.ears = ears; return Ok(None); }
            "answer" => { if let Ok(id) = arg(0).parse() { self.answered(me, id, arg(1), arg(2)); } return Ok(None); }
            "send" => return self.talk(i, me, e, req, arg(0), |a| a.who == 0),
            "port" | "post" | "unplug" => { if let Err(s) = self.ext_port(i, me, e, op, l) { return Err(s); } return Ok(None); }
            "get" | "set" | "remove" | "clear" | "size" => return self.ext_store(me, e, op, l).map(Some), _ => {}
        }
        if me.who > 0 { return Err(format!("'{op}' is not available in content scripts.")); }   // dentro de una página, solo mensajes y lo guardado
        let tab = |s: &App, id: &str| s.tabs.iter().position(|t| t.id.to_string() == id).ok_or(format!("No tab with id: {id}."));
        match op {
            "exec" | "css" | "script-new" | "script-set" | "scripts" | "script-del" => self.ext_script(me, e, req, op, l),
            "alarm" | "alarms" | "alarm-del" => self.ext_alarm(e, op, l), "look" | "looked" | "popup" => self.ext_look(e, op, l), "menu-new" | "menu-set" | "menu-del" => self.ext_items(e, op, l), "card" | "card-set" | "card-del" | "cards" => self.ext_card(e, op, l), "perms" | "perm-has" | "perm-del" | "perm-ask" => self.ext_perms(me, e, req, op, l), "cookies" | "cookie-set" | "cookie-del" => self.ext_cookies(e, op, l),
            "net" | "net-del" | "verdict" => self.ext_watch(me, e, op, l),
            "shut" => { if i == POP { self.close_pop(); } else if i < BACK && self.tabs.len() > 1 { self.close(i); } Ok(None) }   // `window.close()` en una página suya
            "tabs" => { let v: Vec<String> = (0..self.tabs.len()).filter(|&k| { let u = self.tabs[k].shown(); l.is_empty() || (self.sees(e, u) && net::parse(u.as_bytes()).is_some_and(|u| l.iter().any(|p| pattern(p, &u)))) }).map(|k| self.tab_json(k, e)).collect(); Ok(Some(format!("[{}]", v.join(",")))) }
            "tab" => { let k = if !l.is_empty() { tab(self, arg(0))? } else if i < BACK { i } else { return done(); }; Ok(Some(self.tab_json(k, e))) }
            "open" => { if self.tabs.len() >= MANY { return Err("Too many tabs.".into()); } let u = if arg(0).is_empty() { HOME.into() } else { self.may_open(i, e, arg(0))? }; let id = self.next_id; self.open(&u, arg(1) == "true"); let k = tab(self, &id.to_string())?; Ok(Some(self.tab_json(k, e))) }
            "update" => { let k = if arg(0).is_empty() { self.cur } else { tab(self, arg(0))? }; if !arg(1).is_empty() { let u = self.may_open(i, e, arg(1))?; self.navigate(k, &u, vec![], true); } if arg(2) == "true" && k != self.cur { self.select(k); } Ok(Some(self.tab_json(k, e))) }
            "close" => { for id in l { let k = tab(self, id)?; if self.tabs.len() == 1 { self.open(HOME, true); } let k = tab(self, id).unwrap_or(k); self.close(k); } done() }   // una extensión no puede cerrar el navegador
            "reload" => { let k = if l.is_empty() { self.cur } else { tab(self, arg(0))? }; let u = self.tabs[k].shown().to_string(); self.navigate(k, &u, vec![], false); done() }
            "tell" => { let k = tab(self, arg(0))?; let id = self.tabs[k].id; self.talk(i, me, e, req, arg(1), |a| a.tab == id) }
            "options" => { if e.options.is_empty() { return Err("Could not create an options page.".into()); } let u = e.url(&e.options); self.open(&u, true); done() }
            "restart" => { if let Some(k) = self.hub.backs.iter().position(|b| b.ext.host == e.host) { self.stop_back(k); self.wake_back(k, None); } Ok(None) }
            _ => Err(format!("Unknown request: {op}.")),
        }
    }
    fn ext_store(&mut self, me: Addr, e: &Rc<Extension>, op: &str, l: &[String]) -> Result<String, String> {
        if !e.has("storage") { return Err("The 'storage' permission is missing in the manifest.".into()); } let Some((name, l)) = l.split_first().filter(|x| matches!(&x.0[..], "local" | "sync" | "session")) else { return Err("Unknown storage area.".into()) }; if name == "session" && me.who > 0 { return Err("Access to storage is not allowed from this context.".into()); }
        let dir = self.guard.dir.join("datos/extensiones"); let a = self.hub.areas.entry(format!("{name}/{}", e.id)).or_insert_with(|| Area::open(match &name[..] { "session" => None, "sync" => Some(dir.join(format!("{}.sync.json", e.id))), _ => Some(dir.join(format!("{}.json", e.id))) }));
        let mut diff: Vec<(String, Option<String>, Option<String>)> = vec![];
        match op {
            "get" => return Ok(if l.first().is_some_and(|k| k == "*") { Area::json(a.map.iter()) } else { let mut k: Vec<&String> = l.iter().skip(1).collect(); k.sort(); k.dedup(); Area::json(k.into_iter().filter_map(|k| a.map.get_key_value(k))) }),
            "size" => return Ok(if l.is_empty() { a.size } else { l.iter().filter_map(|k| Some(k.len() + a.map.get(k)?.len())).sum() }.to_string()),
            "set" => { let more: usize = l.iter().map(String::len).sum(); let less: usize = l.chunks(2).filter_map(|p| Some(p[0].len() + a.map.get(&p[0])?.len())).sum(); if a.size + more > QUOTA + less { return Err("QUOTA_BYTES quota exceeded".into()); } for p in l.chunks_exact(2) { let old = a.put(p[0].clone(), p[1].clone()); if old.as_ref() != Some(&p[1]) { diff.push((p[0].clone(), old, Some(p[1].clone()))); } } }
            _ => { let ks: Vec<String> = if op == "clear" { a.map.keys().cloned().collect() } else { l.to_vec() }; for k in ks { if let Some(o) = a.cut(&k) { diff.push((k, Some(o), None)); } } }
        }
        if !diff.is_empty() {
            let d: Vec<String> = diff.iter().map(|(k, o, n)| { let v: Vec<String> = [("oldValue", o), ("newValue", n)].iter().filter_map(|(k, v)| v.as_ref().map(|v| format!("\"{k}\":{v}"))).collect(); format!("{}:{{{}}}", quote(k), v.join(",")) }).collect(); let d = format!("{{{}}}", d.join(","));
            for (n, a) in [("storage.onChanged".to_string(), format!("[{d},\"{name}\"]")), (format!("storage.{name}.onChanged"), format!("[{d}]"))] { self.send(&e.host, Note { name: n, a, from: String::new(), id: None }, |a| a.who == 0 || name != "session"); }
        } Ok(String::new())
    }
}
