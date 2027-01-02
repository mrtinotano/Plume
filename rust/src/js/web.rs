//! Lo que mueve una página desde JavaScript: scripts, módulos, temporizadores, peticiones y avisos.
use super::dom::{self, Host, by_id, dex, dm, dr, id, node, pg, text};
use super::heap::*;
use super::obj::Er;
use super::tree;
use super::parse::{Script, Vk};
use super::promise::Cap;
use super::{A, Module, Vm, base, comp};
use crate::csp::Csp;
use crate::css::{self, Query};
use crate::html::{self, DOC, ON, RAN};
use crate::net::{self, Response};
use crate::charset::{self, Charset, UTF8};
use crate::page::{HIGH, Inject, Own, Page};
use crate::util::*;
use crate::ext::{Extension, When};
use crate::{a, is, url};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Lo que la página pide a la aplicación. Se atiende al acabar cada rato de JavaScript.
pub enum Req { /** coger el ratón, o soltarlo */ Tie(bool), /** un aviso para la persona (`Out::Note`) */ Note((u8, u32, String, String, String)), /** ese elemento quiere llenar la pantalla; ninguno: que se deje de llenar */ Full(Id), Get(Box<Get>), /** a algo que sigue abierto, por su número: qué se le dice (`net::Pool::say`) y con qué */ Say(u32, u8, Vec<u8>), /** guardar en el equipo lo que ha hecho la página: nombre, dirección, tipo y lo que es */ Save(String, String, String, Vec<u8>), /** dirección y cómo: 0 normal, 1 sin apuntar en el historial, 2 recargar, 3 pestaña nueva */ Go(String, u8), Move(i32), Push(String, i32, bool), Send(Id, Id), /** decirle a la persona qué le falta a ese campo */ Nag(Id), Act(Id, bool), /** el botón derecho sobre un nodo, si la página no lo ha impedido */ Menu(Id), Scroll, /** se ha desplazado lo de dentro de ese elemento */ Roll(Id), Focus(Id), /** la persona ha cogido un deslizador */ Grip(Id), Pass(i32), /** empezar a seleccionar texto donde se ha pulsado; si es para alargar lo que hay */ Mark(Id, bool), /** que se vea el cursor de escribir */ See, /** al portapapeles */ Copy(String), /** imprimir la página, o solo lo que hay en ese marco */ Print(Id), /** una extensión pide algo: número de la petición, qué, y con qué */ Ext(u32, String, Vec<String>), /** mensaje para otra página: ver `Out::Mail` */ Mail(u32, Id, String, String), /** llevar a otra página a una dirección */ Steer(u32, Id, String), /** un dedo que la página no se ha quedado: qué hace, cuánto la mueve y con qué teclas */ Finger(u8, f32, i32), /** una vuelta de rueda que la página no se ha quedado */ Wheel(f32, i32), /** fin de un script metido por una extensión: número, cómo ha ido («ok» o «err») y su valor */ Done(u32, &'static str, String) }
#[derive(Default)] pub struct Get { pub id: u32, pub url: String, pub method: String, pub heads: Vec<(String, String)>, pub body: Vec<u8>, pub kind: net::Kind, /** comprobar permisos entre sitios */ pub cors: bool, /** solo el mismo sitio */ pub same: bool, /** 0 sin cookies, 1 en el mismo sitio, 2 siempre */ pub creds: u8, /** de una vez, aunque tarde */ pub whole: bool, /** lo que le prohíbe la página, si es un script */ pub csp: Arc<Csp> }
pub(super) enum Task { Call(V, V, Vec<V>), Mod(usize), /** número al que contestar (0: a nadie), dirección y texto */ Exec(u32, String, Vec<u8>) }
#[derive(Clone, Copy, PartialEq)] pub(super) enum How { Block, Defer, Async, Order }
pub(super) struct Scr { id: u32, pub(super) n: V, how: How, src: Option<Vec<u8>>, url: String, line: u32, bad: bool, module: Option<usize>, /** huella que debe tener */ sri: String, /** estaba escrito en el documento: no va antes que los de delante, que son los que lo han dejado leer hasta ahí */ put: bool }
struct Timer { /** en qué habitación */ room: u32, id: u32, f: V, args: Vec<V>, every: Option<Duration>, nest: u8 }
enum Net { Script(u32), Module(usize), Fetch(V), /** lo pide `importScripts` */ Pull }
enum What { Mail, After, Task, Script(usize), Wait(usize), Phase, Timer, Frame, Look }
pub struct Dom_ {
    /// Arrays que se están pasando a texto (para no dar vueltas en uno que se contiene).
    pub joining: Vec<O>, pub pg: Option<Box<Page>>, pub hooks: V,
    /// Objeto de cada nodo, prototipos por etiqueta y de las listas y objetos que reflejan otra cosa.
    /// Elementos con sombra en los que quizá haya cambiado lo que enseñan sus `<slot>`, y lo que enseñaba cada uno la última vez que se avisó.
    pub slots: Vec<Id>, pub shown: Map<Id, Vec<Id>>,
    pub out: Shared, pub protos: Map<Atom, O>, pub lists: (O, O), pub hosts: [O; 4], /** lo de los lienzos, cuando alguien lo ha pedido */ pub draw: Option<super::draw::Protos>, pub gl: Option<super::webgl::Protos>, pub tunes: super::tune::Tunes, /** la persona deja que avise: no se la duerme */ pub rings: bool,
    pub muts: Vec<V>, /** elementos propios y los atributos que vigilan */ pub custom: Map<Atom, Vec<Atom>>, /** imágenes y marcos nuevos, sin pasar por el bloqueador */ pub fresh: Vec<Id>, /** imágenes fuera del documento que se están cargando */ pub imgs: Vec<V>, /** el rango de lo seleccionado en cada documento */ pub picked: Map<Id, V>,
    pub names: Map<u32, Atom>, pub props: Map<u32, Option<Rc<str>>>, pub queries: HashMap<String, Rc<Query>>, pub ids: Map<Atom, (Id, u32)>, pub sty: Rc<dom::Sty>,
    /** acaba de atender un aviso */ turn: bool, /** cuántas de las primeras tareas vienen de las extensiones */ near: usize, /** avisos atendidos sin que avance la carga */ row: u32, pub current: V, /** 0 leyendo, 1 leído, 2 avisado, 3 cargado */ pub phase: u8, pub written: String, pub sync: Vec<Id>, pub spent: Duration,
    /** cada una, en su habitación */ tasks: VecDeque<(u32, Task)>, timers: BTreeMap<(Instant, u32), Timer>, raf: Vec<(u32, V)>, frame_at: Instant, nest: u8, last: u32, pub(super) scripts: Vec<Scr>, pub(super) after: Option<(V, bool)>, nets: Map<u32, Net>, waits: Vec<(usize, O)>, pub(super) map: Vec<(String, String)>, t0: Instant,
    /// La página ya se ve (antes no se ejecuta nada), está delante, hay observadores y toca avisarles.
    pub live: bool, pub visible: bool, looks: bool, pub look: bool, mute: bool, pub req: Vec<Req>, pub hist: usize,
    /// Extensión a la que pertenece este JavaScript, si vive aparte del de la página, y por qué fase va el de la página.
    pub ext: Option<Rc<Extension>>, /** algún script ha pedido una animación, o ha preguntado por ellas */ pub moving: bool, pub world: bool, pub stage: u8, /** lo que ocupan las peticiones a la aplicación sin atender */ pub asked: usize, /** script de una extensión que se está ejecutando ahora mismo */ pub doing: u32, /** es un trabajador, no la página; y bytes de mensajes que tiene sin leer */ /** parado hasta que llegue una respuesta, y la respuesta */ pub hold: bool, pub landed: Option<V>, pub job: Option<Box<super::crew::Job>>, pub owed: usize,
    /// Se ha dibujado en un lienzo desde la última pausa, y cuándo fue esa pausa.
    pub drew: bool, /** los archivos que ha elegido la persona, abiertos para leer mientras dure la página */ files: Vec<std::fs::File>, rest: Instant, /** se está metiendo en la página lo escrito con `document.write` mientras se lee */ pub(super) writing: bool, /** el documento en el que se está (`rooms`) */ pub doc: Id, /** ha habido algún marco en la página */ pub framed: bool, /** lo que trae de fábrica la ventana: con ello se hacen las de los marcos */ pub globe: Vec<(K, u8, V)>,
}
/// Lo que las demás máquinas de JavaScript de la página necesitan de esta aunque esté parada: a qué nodos ha puesto objeto, qué escucha, si vigila cambios, y su buzón.
#[derive(Default)] pub struct Shared { pub wrap: Vec<u32>, pub types: HashSet<String>, /** qué cambios interesan, y a quién, por nodo vigilado */ pub watch: Map<Id, Vec<Want>>, pub mail: Vec<Mail> }
/// Lo que un `MutationObserver` quiere saber de un nodo: qué cambios (1 hijos, 2 atributos, 4 texto), si también los de dentro (8) y, si solo mira unos atributos, cuáles.
/// `what`: 1 hijos, 2 atributos, 4 texto, 8 también lo de dentro, 16 y 32 con lo que valían antes un atributo y un texto.
pub struct Want { who: u32, what: u8, only: Option<String> }
impl Shared {
    /// A qué observadores les interesa ese cambio.
    pub fn wants(&self, d: &html::Dom, ty: u8, n: Id, attr: &str) -> Vec<u32> {
        let mut l = vec![]; if self.watch.is_empty() { return l; }
        for p in d.up(n) { for w in self.watch.get(&p).into_iter().flatten() { if w.what >> ty & 1 != 0 && (p == n || w.what & 8 != 0) && !(ty == 1 && w.only.as_ref().is_some_and(|o| !o.split(' ').any(|a| a == attr))) { let who = w.who | ((w.what >> 3 >> ty & 1 != 0 && ty > 0) as u32) << 31; match l.iter_mut().find(|x| **x << 1 == who << 1) { Some(x) => *x |= who, None => l.push(who) } } } } l
    }
}
/// Un cambio del árbol, contado sin objetos de JavaScript para que valga en cualquier máquina.
pub struct Mut { pub ty: u8, pub n: Id, pub add: Vec<Id>, pub del: Vec<Id>, pub around: (Id, Id), pub attr: String, pub old: Option<String> }
#[derive(Clone)] pub struct Cross { pub n: Id, pub class: String, pub ty: String, pub json: String, pub rel: Id, pub trusted: bool }
pub enum Mail { Mut(Rc<Mut>, Vec<u32>), Event(Cross), Script(Id), /** de un trabajador o para él: quién lo manda, el texto y las memorias que lleva */ Word(u32, String, Vec<Vec<u8>>) }
impl Shared {
    pub fn holds(&self, n: Id) -> bool { self.wrap.get(n as usize).is_some_and(|&o| o != NIL) }
    /// Nodos que hay que conservar por esta máquina.
    fn nodes(&self) -> impl Iterator<Item = Id> + '_ { self.wrap.iter().enumerate().filter(|x| *x.1 != NIL).map(|x| x.0 as Id).chain(self.mail.iter().flat_map(|m| match m { Mail::Mut(m, _) => m.add.iter().chain(&m.del).copied().chain([m.n, m.around.0, m.around.1]).collect::<Vec<_>>(), Mail::Event(c) => vec![c.n, c.rel], Mail::Script(n) => vec![*n], Mail::Word(..) => vec![] }).filter(|&n| n != NONE)) }
}
impl Default for Dom_ {
    fn default() -> Dom_ {
        let (z, now) = (O(0), Instant::now());
        Dom_ { doc: DOC, picked: Map::default(), framed: false, globe: vec![], slots: vec![], shown: Map::default(), drew: false, files: vec![], rest: now, writing: false, moving: false, joining: vec![], pg: None, hooks: V::Undef, out: Shared::default(), protos: Map::default(), lists: (z, z), hosts: [z; 4], draw: None, gl: None, tunes: Default::default(), rings: false, muts: vec![], custom: Map::default(), fresh: vec![], imgs: vec![], names: Map::default(), props: Map::default(), queries: HashMap::new(), ids: Map::default(), sty: Rc::default(), turn: false, near: 0, row: 0, current: V::Null, phase: 0, written: String::new(), sync: vec![], spent: Duration::ZERO, tasks: VecDeque::new(), timers: BTreeMap::new(), raf: vec![], frame_at: now, nest: 0, last: 0, scripts: vec![], after: None, nets: Map::default(), waits: vec![], map: vec![], t0: now, live: false, visible: true, looks: false, look: false, mute: false, req: vec![], hist: 1, ext: None, world: false, stage: 0, asked: 0, doing: 0, hold: false, landed: None, job: None, owed: 0 }
    }
}
impl Dom_ {
    /// Al acabar una tarea que ha dibujado hay que parar un momento para que se vea: si no, quien tarda más de un turno en cada fotograma empieza el siguiente sin que ninguno llegue a la pantalla.
    pub fn pause(&mut self) -> bool { if !self.drew || !self.tasks.is_empty() || self.rest.elapsed() < Duration::from_millis(12) { return false; } self.drew = false; self.rest = Instant::now(); true }
    pub fn each(&self, f: &mut dyn FnMut(V)) {
        for v in [self.hooks, self.current, self.landed.unwrap_or(V::Null)] { f(v); } for &o in self.protos.values().chain([&self.lists.0, &self.lists.1]).chain(&self.hosts).chain(self.draw.iter().flatten()).chain(self.gl.iter().flatten()) { f(V::Obj(o)); } for &v in self.muts.iter().chain(&self.imgs).chain(self.picked.values()).chain(self.globe.iter().map(|g| &g.2)) { f(v); } for t in &self.tasks { if let Task::Call(a, b, l) = &t.1 { f(*a); f(*b); for &v in l { f(v); } } }
        for t in self.timers.values() { f(t.f); for &v in &t.args { f(v); } } for r in &self.raf { f(r.1); } for s in &self.scripts { f(s.n); } if let Some(x) = self.after { f(x.0); } for n in self.nets.values() { if let Net::Fetch(v) = n { f(*v); } } for w in &self.waits { f(V::Obj(w.1)); }
    }
    /// Una extensión con scripts que van antes que los de la página, en cola o a medias.
    pub fn starting(&self, busy: bool) -> bool { self.world && self.stage == 0 && (busy || self.scripts.iter().any(|s| s.how == How::Block)) }
    /// ¿Ha terminado de cargar y de ejecutar sus scripts?
    pub fn settled(&self) -> bool { if self.world { self.scripts.is_empty() } else { self.phase > 2 } }
    /// ¿Está esperando respuesta de la red?
    pub fn asking(&self) -> bool { !self.nets.is_empty() }
    /// Resumen de lo que falta, para las pruebas.
    pub fn pending(&self) -> String { format!("{} scripts, {} peticiones, {} relojes, {} módulos sin acabar", self.scripts.len(), self.nets.len(), self.timers.len(), self.waits.len()) + &self.scripts.iter().map(|s| format!("\n    {} {} bytes, tipo {}{}", s.url, s.src.as_ref().map_or(-1, |s| s.len() as i64), s.how as u8, if s.bad { ", mal" } else { "" })).collect::<String>() }
    pub fn clear_tasks(&mut self) { self.out.mail.clear(); self.tasks.clear(); self.near = 0; self.timers.clear(); self.raf.clear(); self.scripts.clear(); self.nets.clear(); self.waits.clear(); self.after = None; self.look = false; }
    /// Nada de lo que tuviera pendiente la habitación `r` se hace ya.
    pub(super) fn drop_room(&mut self, r: u32, mods: &mut [Module]) { self.timers.retain(|_, t| t.room != r); self.tasks.retain(|t| t.0 != r); self.waits.retain(|w| mods[w.0].room != r); for m in mods.iter_mut().filter(|m| m.room == r) { m.room = GONE; } }
    fn next_id(&mut self) -> u32 { self.last += 1; self.last }
}

/// La habitación de los módulos de un marco que ya no está.
const GONE: u32 = u32::MAX - 1;
// ---------- qué toca hacer ----------
fn pick(vm: &Vm) -> Option<(u32, What)> {
    let d = &vm.d; if !d.live { return None; } if d.after.is_some() { return Some((0, What::After)); } if let Some((r, _)) = vm.yards().find(|r| r.1.after.is_some()) { return Some((r, What::After)); }
    // Un trabajador no lee nada hasta haber ejecutado su guion. Tras cada aviso se deja pasar a lo que ya esté listo: hay webs que se avisan a sí mismas sin parar hasta que llega un guion.
    // Lo que pasa entre la página y sus extensiones no espera: es la misma página.
    let own = || if !d.out.mail.is_empty() && (d.job.is_none() || d.scripts.is_empty()) { Some((0, What::Mail)) } else { d.tasks.front().map(|t| (t.0, What::Task)) }; let busy = own().is_some(); if busy && (!d.turn || d.near > 0 || d.out.mail.iter().any(|m| !matches!(m, Mail::Word(..)))) { return own(); }
    if let Some(i) = d.waits.iter().position(|w| loaded(vm, w.0)) { return Some((vm.mods[d.waits[i].0].room, What::Wait(i))); }
    if d.world { if let Some(i) = d.scripts.iter().position(|s| d.stage >= match s.how { How::Block => 0, How::Defer => 1, _ => 2 }) { return Some((0, What::Script(i))); } }
    else { let ages = !busy || d.row > 64; if let Some(w) = lesson(vm, &d.scripts, d.phase, DOC, ages) { return Some((0, w)); } for (r, x) in vm.yards() { if let Some(w) = lesson(vm, &x.scripts, x.phase, x.doc, ages) { return Some((r, w)); } } }
    let now = Instant::now(); if let Some((k, t)) = d.timers.first_key_value() && k.0 <= now { return Some((t.room, What::Timer)); } if d.visible && !d.raf.is_empty() && d.frame_at <= now { return Some((0, What::Frame)); } if busy { return own(); } (d.look && d.visible).then_some((0, What::Look))
}
/// Qué toca en la carga del documento `doc`: uno de sus guiones o, si `ages`, pasar de fase.
fn lesson(vm: &Vm, l: &[Scr], phase: u8, doc: Id, ages: bool) -> Option<What> {
    let d = &vm.d; if phase > 2 && l.is_empty() { return None; } let ok = |s: &Scr| s.bad || match s.module { Some(m) => loaded(vm, m), None => s.src.is_some() }; let first = |h: How| l.iter().position(|s| s.how == h); let wall = first(How::Block).unwrap_or(usize::MAX);
    if let Some(i) = l.iter().enumerate().position(|(i, s)| s.how == How::Async && ok(s) && (!s.put || i < wall)) { return Some(What::Script(i)); } if let Some(i) = first(How::Order).filter(|&i| ok(&l[i])) { return Some(What::Script(i)); } if !ages { return None; }
    let held = || doc == DOC && phase == 1 && d.pg.as_ref().is_some_and(|p| p.worlds.iter().any(|w| w.js.as_ref().is_some_and(|v| v.d.stage == 1 && (!v.fr.is_empty() || v.d.scripts.iter().any(|s| s.how == How::Defer)))));   // antes de avisar de que está leída, los de `document_end`
    let rest = || d.pg.as_ref().is_some_and(|p| p.im.v.iter().any(|i| i.now && matches!(i.state, crate::page::Load::Idle | crate::page::Load::Asked)) || p.due.iter().any(|&n| p.dom.doc_of(n) == doc) || vm.yards().any(|r| r.0 > 0 && r.1.phase < 3 && p.dom.doc_of(r.1.frame) == doc));   // las fotos y los marcos
    match phase { 0 | 1 => match first(if phase == 0 { How::Block } else { How::Defer }) { Some(i) if ok(&l[i]) => Some(What::Script(i)), Some(_) => None, None => (!held()).then_some(What::Phase) }, 2 if l.is_empty() && !rest() => Some(What::Phase), _ => None }
}
pub fn ready(vm: &Vm) -> bool { pick(vm).is_some() }
/// Cuánto falta para que haya algo que hacer, si es que está previsto.
pub fn wake(vm: &Vm) -> Option<Duration> { if vm.dead { return None; } if vm.busy() || !vm.d.req.is_empty() || vm.d.job.as_ref().is_some_and(|j| !j.booted) { return Some(Duration::ZERO); } if vm.held() { return None; } let d = &vm.d; let a = d.timers.first_key_value().map(|t| t.0.0); let b = (d.visible && !d.raf.is_empty()).then_some(d.frame_at); a.into_iter().chain(b).min().map(|t| t.saturating_duration_since(Instant::now())) }
/// Empieza la siguiente tarea de la página. Falso: no hay ninguna.
pub fn next_task(vm: &mut Vm) -> bool {
    let Some((room, w)) = pick(vm) else { return false }; if super::tic() { eprintln!("toca {} {:?}", match w { What::Mail => "correo", What::After => "tras", What::Task => "tarea", What::Script(_) => "guion", What::Wait(_) => "espera", What::Phase => "fase", What::Timer => "reloj", What::Frame => "cuadro", What::Look => "mirar" }, vm.d.rest.elapsed()); } vm.d.spent = Duration::ZERO; vm.d.nest = 0; vm.d.turn = matches!(w, What::Mail | What::Task); if matches!(w, What::Task) { vm.d.near = vm.d.near.saturating_sub(1); } vm.d.row = if vm.d.turn { vm.d.row.saturating_add(1) } else if matches!(w, What::Script(_) | What::Phase) || vm.d.tasks.is_empty() && vm.d.out.mail.is_empty() { 0 } else { vm.d.row };
    vm.go_room(room); step(vm, w); vm.go_room(0); true
}
fn step(vm: &mut Vm, w: What) {
    match w {
        What::Mail => read_mail(vm),
        What::After => { let (n, ext) = vm.d.after.take().unwrap(); vm.d.current = V::Null; let w = std::mem::take(&mut vm.d.written); if !w.is_empty() { if let Err(e) = written(vm, n, &w) { vm.uncaught(e); } } if ext { vm.fire(n, "Event", "load", false); } }
        What::Task => match vm.d.tasks.pop_front().unwrap().1 { Task::Call(f, t, l) => vm.start(f, t, &l), Task::Mod(i) => run_module(vm, i), Task::Exec(id, url, src) => run_for(vm, id, &url, src) },
        What::Script(i) => { let s = vm.d.scripts.remove(i); run_script(vm, s); }
        What::Wait(i) => { let (m, p) = vm.d.waits.remove(i); let done = evaluate(vm, m); let ok = vm.data(|vm, _, _| { let (p, m) = (vm.slot(0), vm.slot(1)); if let (V::Obj(p), V::Num(m)) = (p, m) { let ns = namespace(vm, m as usize); vm.resolve(p, ns); } Ok(V::Undef) }, vec![V::Obj(p), V::from(m)]); let no = vm.data(|vm, _, a| { if let V::Obj(p) = vm.slot(0) { let e = vm.a(a, 0); vm.reject(p, e); } Ok(V::Undef) }, vec![V::Obj(p)]); vm.then(done, ok, no, Cap::None); }
        What::Phase => {
            vm.d.phase += 1; let (ph, home) = (vm.d.phase, vm.room == 0); if home { vm.hook("aged", vec![V::Num(if ph > 2 { 3. } else { ph as f64 - 1. })]); for w in pg!(vm).worlds.iter_mut().filter_map(|w| w.js.as_mut()) { w.d.stage = ph; } } if ph == 1 { links(vm); if home { super::draw::needs(vm); } } let (doc, gl) = (node(vm, vm.d.doc), V::Obj(vm.gl));
            match ph { 1 => vm.fire(doc, "Event", "readystatechange", false), 2 => { vm.fire(doc, "Event", "DOMContentLoaded", true); if home { vm.hook("aged", vec![V::Num(2.)]); } } _ => { vm.fire(doc, "Event", "readystatechange", false); vm.fire(gl, "Event", "load", false); if home { vm.hook("aged", vec![V::Num(4.)]); } vm.fire(gl, "PageTransitionEvent", "pageshow", false); if let Some(f) = dr!(vm).host(vm.d.doc) { vm.fire_at(f, "load"); } } }   // un marco cargado avisa también en la página que lo contiene
        }
        What::Timer => {
            let ((due, _), t) = vm.d.timers.pop_first().unwrap(); if let Some(e) = t.every { let e = if t.nest > 4 { e.max(Duration::from_millis(4)) } else { e }; let at = (due + if vm.d.visible { e } else { e.max(Duration::from_secs(1)) }).max(Instant::now() + Duration::from_millis(1)); vm.d.timers.insert((at, t.id), Timer { args: t.args.clone(), nest: t.nest.saturating_add(1), ..t }); }
            vm.d.nest = t.nest.saturating_add(1); if vm.callable(t.f) { let g = V::Obj(vm.gl); vm.start(t.f, g, &t.args); } else if let Err(e) = vm.may_eval() { vm.uncaught(e); } else { let s = match vm.text(t.f) { Ok(s) => s, Err(e) => { vm.uncaught(e); return; } }; run_text(vm, s.into_bytes(), "", 1); }
        }
        What::Frame => { vm.d.frame_at = (vm.d.frame_at + Duration::from_micros(16_667)).max(Instant::now());   // se cuenta desde cuando tocaba: el reloj de Windows despierta tarde, y si no se quedaría en 32 por segundo
            let t = V::Num(clock(vm)); for (_, f) in std::mem::take(&mut vm.d.raf) { vm.push(Task::Call(f, V::Undef, vec![t])); } }
        What::Look => { vm.d.look = false; vm.hook("tick", vec![]); }
    }
}
fn clock(vm: &Vm) -> f64 { (vm.d.t0.elapsed().as_secs_f64() * 1e4).round() / 10. }
impl Vm {
    /// ¿Escucha alguien alguno de estos avisos, en esta máquina o en otra de la página?
    pub fn hears(&self, l: &[&str]) -> bool { l.iter().any(|t| { let on = format!("on{t}"); self.wants(t, &on) || self.d.pg.as_ref().is_some_and(|p| p.dom.knows(atom(on.as_bytes())) || p.vms().any(|(_, v)| v.wants(t, &on))) }) }
    fn wants(&self, ty: &str, on: &str) -> bool { !self.dead && (self.d.out.types.contains(ty) || (!NOISY.contains(&ty) && self.h.known(on))) }
    /// Deja apuntada una llamada a una función de `pagina.js`.
    pub fn hook(&mut self, name: &str, args: Vec<V>) { let h = self.d.hooks; let k = self.h.atom(name); if let Ok(f) = self.get(h, k) { self.push(Task::Call(f, h, args)); } }
    fn push(&mut self, t: Task) { let r = self.room; self.d.tasks.push_back((r, t)); }
    /// Como `hook`, pero si lo último en la cola es el mismo aviso, solo cuenta el más nuevo (ratón, desplazamiento).
    pub fn hook_last(&mut self, name: &str, args: Vec<V>) { let n = self.d.tasks.len(); self.hook(name, args); if n > 0 && self.d.tasks.len() > n { if let (Task::Call(f, ..), Task::Call(g, ..)) = (&self.d.tasks[n - 1].1, &self.d.tasks[n].1) { if f == g { self.d.tasks.remove(n - 1); } } } }
    pub fn fire(&mut self, t: V, class: &str, ty: &str, bubbles: bool) { let (c, y) = (self.new_str(class), self.new_str(ty)); let i = if bubbles { let o = self.obj(); let k = self.h.atom("bubbles"); self.field(o, k, V::Bool(true)); V::Obj(o) } else { V::Undef }; self.hook("event", vec![t, c, y, i]); }
    /// Algo ha terminado de cargar, o no se ha podido; cada máquina de la página se entera por su cuenta.
    fn fire_local(&mut self, n: Id, ok: bool) { let l = vec![node(self, n), self.new_str("Event"), self.new_str(if ok { "load" } else { "error" }), V::Undef, V::Bool(true)]; self.hook("event", l); }
    pub fn fire_at(&mut self, n: Id, ty: &str) { let v = node(self, n); self.fire(v, "Event", ty, false); }
}
pub fn on_error(vm: &mut Vm, e: V) { if vm.d.pg.is_some() && !vm.d.mute && vm.hears(&["error"]) { vm.native_top(|vm| vm.hook("error", vec![e])); } }
pub fn on_reject(vm: &mut Vm, p: O, v: V) { if vm.d.pg.is_some() && vm.hears(&["unhandledrejection"]) { vm.native_top(|vm| vm.hook("reject", vec![V::Obj(p), v])); } }
/// Elementos con `id` como variables globales.
/// Los marcos de un documento, en su orden.
fn panes(vm: &Vm, doc: Id) -> impl Iterator<Item = Id> + '_ { let d = &dr!(vm); d.all(doc).filter(|&n| is!(d.n[n].tag, "iframe")) }
/// Lo que se pide a una ventana y no tiene: puede ser la de uno de sus marcos, por su número o por su nombre.
#[cold] pub fn pane(vm: &mut Vm, o: O, k: K) -> R {
    if vm.d.pg.is_none() || vm.h.is_sym(k) { return Ok(V::Undef); } let Some(r) = vm.room_at(V::Obj(o)) else { return Ok(V::Undef) }; let doc = if r == vm.room { vm.d.doc } else { vm.rooms[r as usize].doc }; if doc == NONE { return Ok(V::Undef); }
    let n = match k.idx() { Some(i) => panes(vm, doc).nth(i as usize), None => { let s = vm.h.ktext(k); panes(vm, doc).find(|&n| dr!(vm).attr(n, a!("name")) == s.as_bytes()) } }; let Some(n) = n else { return Ok(V::Undef) }; let (h, n) = (vm.d.hooks, node(vm, n)); if h == V::Undef { return Ok(h); } vm.method(h, "pane", &[n])
}
pub fn named(vm: &mut Vm, k: K) -> Option<V> { vm.d.pg.as_ref().filter(|_| vm.d.job.is_none())?; if vm.h.is_sym(k) || k.idx().is_some() { return None; } let s = vm.h.ktext(k); let n = by_id(vm, &s); (n != NONE).then(|| node(vm, n)) }

// ---------- scripts ----------
fn run_text(vm: &mut Vm, src: Vec<u8>, url: &str, line: u32) { let url = if url.is_empty() { pg!(vm).url_of(vm.d.doc).to_string() } else { url.into() }; match vm.compile_script(src, &url, line, false) { Ok(f) => { let g = V::Obj(vm.gl); vm.start(f, g, &[]); }
    // De un archivo de otro sitio que no era un script, la página no se entera de lo que ponía.
    Err(e) if e != V::Empty && !vm.d.world && !url.starts_with("blob:") && net::origin(&url) != net::origin(&pg!(vm).url) => { let s = vm.show(e); vm.say(format!("{url}: {s}")); let e = vm.err(Er::Error, "Script error."); vm.uncaught(e); } Err(e) => vm.uncaught(e) } }
/// Mete código de una extensión en esta máquina. Se contesta con el valor del último, cuando lo tenga.
/// Lo que ha elegido la persona para un campo. Se queda abierto mientras dure la página: lo que tiene dentro se lee cuando haga falta, y no ocupa memoria.
pub fn chosen(vm: &mut Vm, n: Id, l: Vec<(std::fs::File, String, u64, u64)>) {
    let l: Vec<V> = l.into_iter().map(|(f, name, len, date)| { vm.d.files.push(f); let o = vec![V::Num(vm.d.files.len() as f64 - 1.), vm.new_str(&name), V::Num(len as f64), V::Num(date as f64), vm.new_str(crate::save::kind(&name))]; vm.array(o) }).collect(); let l = vm.array(l); let n = node(vm, n); vm.hook("files", vec![n, l]);
}
/// Un formulario con archivos, como se manda.
pub fn pack(vm: &mut Vm, form: Id, by: Id, cs: Charset) -> Option<Vec<u8>> { let (h, f, b) = (vm.d.hooks, node(vm, form), if by == NONE { V::Null } else { node(vm, by) }); let cs = vm.new_str(cs.name()); let v = vm.method(h, "form", &[f, b, cs]).ok()?; super::base::as_bytes(vm, v) }
/// La página se va a imprimir, o ya se ha hecho.
pub fn printing(vm: &mut Vm, on: bool) { vm.hook("print", vec![V::Bool(on)]); }
/// La persona ha pulsado un enlace a algo hecho por la página (`blob:`): los datos los tiene la parte en JavaScript.
pub fn save(vm: &mut Vm, u: &str, name: &str) { let (h, u, n) = (vm.d.hooks, vm.new_str(u), vm.new_str(name)); let _ = vm.method(h, "save", &[u, n]); }
pub fn exec(vm: &mut Vm, id: u32, l: Vec<(String, Vec<u8>)>) { let n = l.len(); for (i, (url, src)) in l.into_iter().enumerate() { vm.h.bytes += src.len(); vm.push(Task::Exec(if i + 1 == n { id } else { 0 }, url, charset::utf8(src))); } }
fn run_for(vm: &mut Vm, id: u32, url: &str, src: Vec<u8>) {
    if id == 0 { return run_text(vm, src, url, 1); }
    let f = match vm.compile_script(src, if url.is_empty() { "about:extension" } else { url }, 1, true) { Ok(f) => f, Err(e) => { let s = vm.show(e); vm.d.req.push(Req::Done(id, "err", s)); return vm.uncaught(e); } }; vm.root(f); let p = vm.new_promise(); vm.root(V::Obj(p));
    let ok = vm.data(|vm, _, a| { let v = vm.a(a, 0); let s = match base::stringify(vm, v, V::Undef, V::Undef) { Ok(V::Str(s)) => vm.h.text(s), Err(V::Empty) => return Err(V::Empty), _ => "null".into() }; if let V::Num(n) = vm.slot(0) { vm.d.req.push(Req::Done(n as u32, "ok", s)); } Ok(V::Undef) }, vec![V::from(id as usize)]); vm.root(ok);
    let no = vm.data(|vm, _, a| { let v = vm.a(a, 0); let s = vm.show(v); if let V::Num(n) = vm.slot(0) { vm.d.req.push(Req::Done(n as u32, "err", s)); } Ok(V::Undef) }, vec![V::from(id as usize)]); vm.root(no);
    vm.then(p, ok, no, Cap::None); vm.cont = Cap::Prom(p); vm.d.doing = id; let g = V::Obj(vm.gl); vm.start(f, g, &[]);
}
/// La habitación del documento de un nodo; si es de un marco que aún no la tiene, se le abre. Ninguna: ahí no se ejecuta nada.
pub(super) fn yard(vm: &mut Vm, n: Id) -> R<Option<u32>> {
    let d = &dr!(vm); let doc = d.doc_of(n); if let Some(r) = vm.room_of(doc) { return Ok(Some(r)); } let Some(f) = d.host(doc) else { return Ok(None) };
    let (h, l) = (vm.d.hooks, [node(vm, f), node(vm, doc)]); vm.method(h, "house", &l)?; Ok(vm.room_of(doc))
}
/// Ha llegado a un marco un documento del mismo sitio que la página: se le pone ventana y se empieza con sus guiones.
pub fn house(vm: &mut Vm, doc: Id) { vm.native_top(|vm| { vm.leave_rooms(); let l: Vec<Id> = dr!(vm).kids(doc).collect(); if let Err(e) = dom::entered(vm, doc, &l).and_then(|_| settle(vm, doc, false)) { vm.uncaught(e); } }); }
/// En ese documento, que está en un marco, solo ha cambiado lo de detrás de la almohadilla.
pub fn hopped(vm: &mut Vm, doc: Id, from: &str) { let l = vec![node(vm, doc), vm.new_str(from)]; vm.hook("hopped", l); }
/// `now`: lo está escribiendo un guion, y los que llevan el código dentro no esperan, salvo que haya antes uno por llegar.
pub fn settle(vm: &mut Vm, doc: Id, now: bool) -> R<()> {
    let Some(r) = yard(vm, doc)? else { return Ok(()) }; let was = vm.go_room(r); vm.d.phase = 0; let l: Vec<Id> = dr!(vm).all(doc).filter(|&n| is!(dr!(vm).n[n].tag, "script")).collect(); let mut now = now;
    for n in l {
        if vm.d.doc != doc { break; } let d = &dr!(vm); let ext = d.code(n).is_some(); if ext && !d.has(n, a!("async")) && !d.has(n, a!("defer")) { now = false; } if let Err(e) = lesson_in(vm, n, !now || ext) { if e == V::Empty { vm.go_room(was); return Err(e); } vm.uncaught(e); }
        if now && !vm.d.written.is_empty() { let (w, v) = (std::mem::take(&mut vm.d.written), node(vm, n)); if let Err(e) = written(vm, v, &w) { vm.uncaught(e); } }
    } vm.go_room(was); Ok(())
}
/// Apunta un `<script>` para cuando le toque; los que mete JavaScript con el código dentro se ejecutan en el acto.
pub fn script(vm: &mut Vm, n: Id, parsed: bool) -> R<()> {
    if vm.d.world || vm.d.doc == dr!(vm).doc_of(n) { return lesson_in(vm, n, parsed); } let Some(r) = yard(vm, n)? else { return Ok(()) }; let was = vm.go_room(r); let r = lesson_in(vm, n, parsed); vm.go_room(was); r
}
fn lesson_in(vm: &mut Vm, n: Id, parsed: bool) -> R<()> {
    if vm.d.world { if visit(vm, 0, |v| if let Err(e) = script(v, n, false) { v.uncaught(e); }).is_none() { post(vm, 0, || Mail::Script(n)); } return Ok(()); }   // lo que mete una extensión en la página es de la página
    let parsed = parsed || vm.d.writing; let p = pg!(vm); let d = &p.dom; let ty = d.attr(n, a!("type")).text().trim().to_ascii_lowercase(); let ty = if ty.is_empty() && !d.has(n, a!("type")) { let l = d.attr(n, a!("language")).text().trim().to_ascii_lowercase(); if l.is_empty() || l.starts_with("javascript1.") { ty } else { format!("text/{l}") } } else { ty }; let ty = ty.split(';').next().unwrap_or(""); let module = ty == "module";
    if ty == "importmap" { let s = d.text_of(n).text(); p.dom.n[n].fl |= RAN; return import_map(vm, &s); } if !module && (d.has(n, a!("nomodule")) || !matches!(ty, "" | "text/javascript" | "application/javascript" | "application/x-javascript" | "text/ecmascript" | "application/ecmascript" | "text/jscript")) { return Ok(()); }
    let src = d.code(n); let ext = src.is_some(); let url = src.map_or(String::new(), |s| p.link_of(n, s)); let code = if ext { vec![] } else { d.text_of(n) }; if !ext && code.trim_ascii().is_empty() { return Ok(()); }
    if vm.d.ext.is_some() && (!ext || net::origin(&url) != net::origin(&p.url)) { vm.say(format!("Script bloqueado: las páginas de una extensión solo ejecutan sus propios archivos. {url}")); return Ok(()); } let (defer, asy) = (d.has(n, a!("defer")), d.has(n, a!("async"))); let line = p.dom.line(n); let (key, sri) = (d.attr(n, a!("nonce")).text(), d.attr(n, a!("integrity")).text()); p.dom.n[n].fl |= RAN;
    let doc = vm.d.doc; if !ext && !p.csp_of(doc).inline("script", &key, &code) { vm.say(format!("Script bloqueado: la propia web prohíbe el código metido en la página (CSP). {}", String::from_utf8_lossy(code.get(..60).unwrap_or(&code)))); return Ok(()); } let csp = p.csp_of(doc).rest("script", &key, !parsed); let mute = doc != DOC && p.dom.mute(n); let v = node(vm, n); if mute { return Ok(()); }
    if !parsed && !ext && !module { let (was, g, url) = (vm.d.current, V::Obj(vm.gl), pg!(vm).url_of(doc).to_string()); vm.d.current = v; let r = vm.compile_script(code, &url, 1, false).and_then(|f| { vm.root(f); vm.call(f, g, &[]) }); vm.d.current = was; return match r { Err(V::Empty) => Err(V::Empty), Err(e) => { vm.uncaught(e); Ok(()) } Ok(_) => Ok(()) }; }
    let how = match () { _ if parsed && asy && (ext || module) => How::Async, _ if parsed && (module || (ext && defer)) => How::Defer, _ if parsed => How::Block, _ if vm.d.sync.contains(&n) => How::Order, _ => How::Async }; let sid = vm.d.next_id(); let mut s = Scr { id: sid, n: v, how, src: None, bad: ext && url.is_empty(), url: url.clone(), line, module: None, sri, put: parsed };
    if module { let i = if ext { if s.bad { 0 } else { find_module(vm, &url, csp) } } else { let base = pg!(vm).base_of(doc).to_string(); let i = new_module(vm, &base, true); parse_module(vm, i, code); i }; if !s.bad { s.module = Some(i); } } else if ext { if !s.bad { vm.d.nets.insert(sid, Net::Script(sid)); ask(vm, Get { id: sid, url, kind: net::Kind::Script, creds: 2, csp, ..Default::default() }); } } else { s.src = Some(code); } vm.d.scripts.push(s); Ok(())
}
fn run_script(vm: &mut Vm, s: Scr) {
    if s.bad { let m = if s.url.is_empty() { "No se puede cargar un script: dirección no válida.".into() } else { format!("No se ha cargado el script {}", s.url) }; vm.say(m); vm.fire(s.n, "Event", "error", false); return; }
    if let Some(m) = s.module { let done = evaluate(vm, m); let ok = vm.data(|vm, _, _| { let n = vm.slot(0); if vm.slot(1) == V::Bool(true) { vm.fire(n, "Event", "load", false); } Ok(V::Undef) }, vec![s.n, V::Bool(!s.url.is_empty())]); let no = vm.data(|vm, _, a| { let (e, n) = (vm.a(a, 0), vm.slot(0)); vm.uncaught(e); vm.fire(n, "Event", "error", false); Ok(V::Undef) }, vec![s.n]); vm.then(done, ok, no, Cap::None); return; }
    vm.d.current = s.n; vm.d.after = Some((s.n, !s.url.is_empty() && s.n != V::Null)); run_text(vm, s.src.unwrap_or_default(), &s.url, s.line);
}
/// `document.write`: lo escrito por un script va justo detrás de él, y sus scripts se ejecutan antes que los que quedaban por leer.
fn written(vm: &mut Vm, n: V, s: &str) -> R<()> { let n = id(vm, n)?; let d = &dr!(vm); let (par, at) = if d.attached(n) && vm.d.phase == 0 { (d.n[n].parent, d.n[n].next) } else { (dom::body_of(d, vm.d.doc), NONE) }; if par == NONE { return Ok(()); }; let (par, at) = if is!(d.n[par].tag, "head") && !s.trim_start().to_ascii_lowercase().starts_with("<script") && !s.contains("<link") && !s.contains("<style") && let b = dom::body_of(d, vm.d.doc) && b != NONE { (b, d.n[b].first) } else { (par, at) }; let f = dom::frag(vm, par, s, true)?; let k = vm.d.scripts.len(); vm.d.writing = vm.d.phase == 0; let r = dom::insert(vm, par, f, at); if std::mem::take(&mut vm.d.writing) { let l = vm.d.scripts.split_off(k.min(vm.d.scripts.len())); vm.d.scripts.splice(0..0, l); } r }

/// Pone en marcha el guion de un trabajador; si no viene el código, lo pide.
pub fn work(vm: &mut Vm, url: String, src: Option<Vec<u8>>, module: bool) {
    let id = vm.d.next_id(); let csp = pg!(vm).csp.clone(); let mut s = Scr { id, n: V::Null, sri: String::new(), how: How::Order, put: false, src: None, bad: false, url: url.clone(), line: 1, module: None }; let src = src.map(|b| charset::utf8(b));
    match (module, src) { (true, Some(b)) => { let i = new_module(vm, &url, true); parse_module(vm, i, b); s.module = Some(i); } (true, None) => s.module = Some(find_module(vm, &url, csp)), (_, Some(b)) => s.src = Some(b), _ => { vm.d.nets.insert(id, Net::Script(id)); ask(vm, Get { id, url, kind: net::Kind::Script, creds: 1, csp, ..Default::default() }); } } vm.d.scripts.push(s);
}
pub fn pull(vm: &mut Vm, url: String) { let id = vm.d.next_id(); let csp = pg!(vm).csp.clone(); vm.d.nets.insert(id, Net::Pull); vm.d.req.push(Req::Get(Box::new(Get { id, url, kind: net::Kind::Script, creds: 2, csp, ..Default::default() }))); }

/// Pide un guion. Los de una dirección `blob:` los tiene la propia página (contesta `code`, abajo), y pasan por la misma norma.
fn ask(vm: &mut Vm, g: Get) { if !g.url.starts_with("blob:") { vm.d.req.push(Req::Get(Box::new(g))); return; } let ok = vm.d.ext.is_none() && g.csp.url("script", &g.url, false); if !ok { vm.say(format!("Script bloqueado: la propia web lo prohíbe (CSP). {}", g.url)); } let (h, s) = (vm.d.hooks, vm.new_str(if ok { &g.url } else { "" })); let _ = vm.method(h, "code", &[V::Num(g.id as f64), s]); }

// ---------- módulos ----------
fn import_map(vm: &mut Vm, s: &str) -> R<()> { let (j, s) = (vm.h.atom("JSON"), vm.new_str(s)); let j = vm.geto(vm.gl, j)?; let Ok(m) = vm.method(j, "parse", &[s]) else { return Ok(()) }; let k = vm.h.atom("imports"); let V::Obj(o) = vm.get(m, k)? else { return Ok(()) }; for k in vm.keys(o)? { let v = vm.geto(o, k)?; let v = vm.text(v)?; let b = pg!(vm).base_of(vm.d.doc).to_string(); vm.d.map.push((vm.h.ktext(k), net::resolve(&b, v.as_bytes()))); } Ok(()) }
fn locate(vm: &Vm, base: &str, s: &str) -> String {
    if let Some(m) = vm.d.map.iter().find(|m| m.0 == s) { return m.1.clone(); } if s.starts_with('/') || s.starts_with("./") || s.starts_with("../") { return net::resolve(base, s.as_bytes()); }
    if let Some(m) = vm.d.map.iter().filter(|m| m.0.ends_with('/') && s.starts_with(&m.0)).max_by_key(|m| m.0.len()) { return net::resolve(&m.1, &s.as_bytes()[m.0.len()..]); } if net::parse(s.as_bytes()).is_some() { net::resolve("", s.as_bytes()) } else { String::new() }
}
fn new_module(vm: &mut Vm, url: &str, inline: bool) -> usize { vm.mods.push(Module { room: vm.room, url: url.into(), inline, s: None, id: 0, m: Default::default(), env: Map::default(), to: vec![], state: 0, ns: V::Undef, done: V::Undef, err: V::Empty }); vm.mods.len() - 1 }
fn find_module(vm: &mut Vm, url: &str, csp: Arc<Csp>) -> usize {
    if let Some(i) = vm.mods.iter().position(|m| !m.inline && m.room == vm.room && m.url == url) { return i; } let i = new_module(vm, url, false); let nid = vm.d.next_id(); vm.d.nets.insert(nid, Net::Module(i)); ask(vm, Get { id: nid, url: url.into(), kind: net::Kind::Script, cors: true, creds: 1, csp, ..Default::default() }); i
}
fn fail_module(vm: &mut Vm, i: usize, m: &str) { let e = vm.err(Er::Type, m); vm.mods[i].err = e; vm.mods[i].state = 1; }
fn parse_module(vm: &mut Vm, i: usize, src: Vec<u8>) {
    let url = vm.mods[i].url.clone(); let s = Rc::new(Script::new(src, &url, 1, true)); s.room.set(vm.room); let n = std::mem::replace(&mut vm.h.native, false); let r = comp::program(&mut vm.h, &s, false, vm.lim, None); vm.h.native = n; vm.h.bytes += s.src.len(); vm.mods[i].state = 1;
    let (fid, m) = match r { Ok(x) => x, Err((m, p)) => { let e = vm.syntax(&s, &m, p); vm.mods[i].err = e; return; } }; let mut env = Map::default(); for &(k, kind) in &m.env { if kind != Vk::Import { let c = vm.h.cell(if kind.lexical() { V::Empty } else { V::Undef }); env.insert(k.0, c); } }
    let reqs = m.reqs.clone(); let x = &mut vm.mods[i]; x.s = Some(s.clone()); x.id = fid; x.m = m; x.env = env; vm.scripts.push(s);
    for r in reqs { let t = vm.h.ktext(r); let u = locate(vm, &url, &t); if u.is_empty() { fail_module(vm, i, &format!("Failed to resolve module specifier \"{t}\".")); return; } let csp = pg!(vm).csp_of(vm.d.doc).imports(); let j = find_module(vm, &u, csp); vm.mods[i].to.push((r, j)); }
}
fn walk(vm: &Vm, i: usize, seen: &mut Vec<usize>) { if seen.contains(&i) { return; } seen.push(i); for &(_, j) in &vm.mods[i].to { walk(vm, j, seen); } }
/// ¿Han llegado ya este módulo y todo lo que necesita?
fn loaded(vm: &Vm, i: usize) -> bool { if vm.mods[i].state > 1 { return true; } let mut l = vec![]; walk(vm, i, &mut l); l.iter().all(|&j| vm.mods[j].state > 0) }
fn target(vm: &Vm, i: usize, r: K) -> usize { vm.mods[i].to.iter().find(|t| t.0 == r).map_or(i, |t| t.1) }
/// Variable que hay detrás de un nombre exportado.
fn export(vm: &mut Vm, i: usize, k: K, seen: &mut Vec<(usize, K)>) -> Option<C> {
    if seen.contains(&(i, k)) { return None; } seen.push((i, k)); let m = &vm.mods[i].m;
    if let Some(&(_, l)) = m.exports.iter().find(|e| e.0 == k) { if let Some(&(r, there, _)) = m.imports.iter().find(|x| x.2 == l) { let j = target(vm, i, r); if there == NOK { let ns = namespace(vm, j); return Some(vm.h.cell(ns)); } return export(vm, j, there, seen); } return vm.mods[i].env.get(&l.0).copied(); }
    if let Some(&(_, r, there)) = m.re.iter().find(|e| e.0 == k) { let j = target(vm, i, r); if there == NOK { let ns = namespace(vm, j); return Some(vm.h.cell(ns)); } return export(vm, j, there, seen); } if k == k::default { return None; } let stars = m.stars.clone(); stars.into_iter().find_map(|r| { let j = target(vm, i, r); export(vm, j, k, seen) })
}
fn namespace(vm: &mut Vm, i: usize) -> V {
    if vm.mods[i].ns != V::Undef { return vm.mods[i].ns; } let o = vm.h.alloc(Kind::Plain, None); vm.mods[i].ns = V::Obj(o); let (mut names, mut seen, mut todo) = (vec![], vec![], vec![i]); while let Some(j) = todo.pop() { if seen.contains(&j) { continue; } seen.push(j); let m = &vm.mods[j].m; for k in m.exports.iter().map(|e| e.0).chain(m.re.iter().map(|e| e.0)) { if !names.contains(&k) && (j == i || k != k::default) { names.push(k); } } for &r in &m.stars { todo.push(target(vm, j, r)); } }
    let mut l = vec![]; for k in names { if let Some(c) = export(vm, i, k, &mut vec![]) { l.push((k, c)); } } l.sort_by_cached_key(|e| vm.h.ktext(e.0)); vm.h.m(o).k = Kind::Host(Box::new(Host::Ns(l))); vm.tag(o, "Module"); vm.h.m(o).fl |= NOEXT; V::Obj(o)
}
/// Enlaza un módulo con los que usa y los pone en cola, detrás de los que ya esperan: puede necesitarlos. Devuelve la promesa de que ha terminado.
fn evaluate(vm: &mut Vm, i: usize) -> O {
    let mut all = vec![]; walk(vm, i, &mut all); let bad = all.iter().map(|&j| vm.mods[j].err).find(|&e| e != V::Empty); if let Some(e) = bad { let p = vm.new_promise(); vm.reject(p, e); return p; }
    for &j in &all { if vm.mods[j].state != 1 { continue; } vm.mods[j].state = 2; for (r, there, here) in vm.mods[j].m.imports.clone() { let t = target(vm, j, r); let c = if there == NOK { let ns = namespace(vm, t); Some(vm.h.cell(ns)) } else { export(vm, t, there, &mut vec![]) }; let Some(c) = c else { let m = format!("The requested module '{}' does not provide an export named '{}'", vm.h.ktext(r), vm.h.ktext(there)); let e = vm.err(Er::Syntax, &m); vm.mods[j].err = e; let p = vm.new_promise(); vm.reject(p, e); return p; }; vm.mods[j].env.insert(here.0, c); } }
    fn order(vm: &mut Vm, i: usize, out: &mut Vec<usize>) { if vm.mods[i].state != 2 { return; } vm.mods[i].state = 3; for (_, j) in vm.mods[i].to.clone() { order(vm, j, out); } out.push(i); }
    let mut l = vec![]; order(vm, i, &mut l); for &j in &l { let p = vm.new_promise(); vm.mods[j].done = V::Obj(p); } let at = vm.d.tasks.iter().rposition(|t| matches!(t.1, Task::Mod(_))).map_or(0, |p| p + 1); let room = vm.room; for j in l.into_iter().rev() { vm.d.tasks.insert(at, (room, Task::Mod(j))); } if let V::Obj(p) = vm.mods[i].done { p } else { vm.new_promise() }
}
/// Estados: 3 en cola, 4 en marcha o terminado, 5 esperando a otro con `await` fuera de funciones.
fn run_module(vm: &mut Vm, i: usize) {
    let V::Obj(done) = vm.mods[i].done else { return };
    for (_, j) in vm.mods[i].to.clone() { let V::Obj(q) = vm.mods[j].done else { continue }; let Kind::Promise(x) = vm.h.k(q) else { continue }; let (st, v) = (x.state, x.v); if st == 2 { vm.reject(done, v); return; } if st == 0 && ((vm.mods[j].state == 4 && vm.mods[j].m.tla) || vm.mods[j].state == 5) { vm.mods[i].state = 5; let f = vm.data(|vm, _, _| { if let V::Num(i) = vm.slot(0) { let i = i as usize; let room = vm.mods[i].room; vm.d.tasks.push_back((room, Task::Mod(i))); } Ok(V::Undef) }, vec![V::from(i)]); vm.then(q, f, f, Cap::None); return; } }
    let m = &mut vm.mods[i]; m.state = 4; let Some(s) = m.s.clone() else { return }; let fid = m.id; let free = s.free(fid); let ups: Box<[C]> = free.iter().filter_map(|k| m.env.get(&k.0).copied()).collect(); let f = vm.program_fn(s, fid, ups); vm.cont = Cap::Prom(done); vm.start(f, V::Undef, &[]);
}
/// Para el examen: lee y ejecuta un módulo, y avisa de cómo ha ido.
#[cfg(test)] pub fn examine(vm: &mut Vm, url: &str, src: Vec<u8>, ok: V, no: V) { let i = new_module(vm, url, false); parse_module(vm, i, src); let p = vm.new_promise(); vm.d.waits.push((i, p)); vm.then(p, ok, no, Cap::None); }
impl Vm {
    /// `import()`.
    pub fn import(&mut self, spec: V, func: O) -> R {
        let p = self.new_promise(); if self.d.pg.is_none() { let e = self.err(Er::Type, "Modules are not available here"); self.reject(p, e); return Ok(V::Obj(p)); } let s = match self.text(spec) { Ok(s) => s, Err(V::Empty) => return Err(V::Empty), Err(e) => { self.reject(p, e); return Ok(V::Obj(p)); } };
        let b = if let Kind::Func(f) = self.h.k(func) { f.s.url.clone() } else { String::new() }; let g = pg!(self); let b = if b == g.url_of(self.d.doc) { g.base_of(self.d.doc).to_string() } else { b }; let u = locate(self, &b, &s); if u.is_empty() { let e = self.err(Er::Type, &format!("Failed to resolve module specifier '{s}'")); self.reject(p, e); return Ok(V::Obj(p)); }
        let csp = pg!(self).csp_of(self.d.doc).imports(); let i = find_module(self, &u, csp); self.d.waits.push((i, p)); Ok(V::Obj(p))
    }
    pub fn meta(&mut self, func: O) -> V { let u = if let Kind::Func(f) = self.h.k(func) { f.s.url.clone() } else { String::new() }; let o = self.obj(); let (k, v) = (self.h.atom("url"), self.new_str(&u)); self.field(o, k, v); let f = self.func("resolve", 1, |vm, this, a| { let s = text(vm, a, 0)?; let k = vm.h.atom("url"); let b = vm.get(this, k)?; let b = vm.text(b)?; let u = locate(vm, &b, &s); Ok(vm.new_str(&u)) }, false, NOK); let k = self.h.atom("resolve"); self.field(o, k, V::Obj(f)); V::Obj(o) }
}

// ---------- red ----------
/// Lo que se espera sin poder soltar el turno (`importScripts` o un `XMLHttpRequest` síncrono dentro de un `forEach`): se pide y se aguarda aquí. Falso: aquí no se puede.
pub fn rush(vm: &mut Vm) -> bool {
    let Some(l) = crate::wire::link() else { return false }; let Some(i) = vm.d.req.iter().rposition(|r| matches!(r, Req::Get(g) if matches!(vm.d.nets.get(&g.id), Some(Net::Pull) | Some(Net::Fetch(V::Null))))) else { return false }; let Req::Get(g) = vm.d.req.remove(i) else { return false };
    let who = vm.d.job.as_ref().map_or(0, |j| j.me); let id = g.id; let p = pg!(vm); let url = crate::app::upgrade(&p.url, g.url); let (tab, page_gen) = p.tag; let q = net::Request { who, page: p.url.clone(), public: p.public, csp: if g.kind == net::Kind::Script { g.csp } else { p.csp.clone() }, kind: g.kind, tab, page_gen, idx: id as usize, alive: Some(p.alive.clone()), method: g.method, heads: g.heads, post: g.body, cors: g.cors, same: g.same, creds: g.creds, whole: true, url, ..Default::default() };
    let t = Instant::now(); let Some(r) = l.pull(q) else { return false }; vm.stop_at += t.elapsed(); if r.error == net::STOPPED { pg!(vm).blocked += 1; } arrived(vm, id, r); true
}
/// Llega una respuesta a algo que pidió la página.
pub fn arrived(vm: &mut Vm, nid: u32, r: Response) {
    let Some(n) = (match (r.part, vm.d.nets.get(&nid)) { (1 | 2, Some(&Net::Fetch(f))) => Some(Net::Fetch(f)), (1 | 2, _) => { vm.d.req.push(Req::Say(nid, 0, vec![])); None } _ => vm.d.nets.remove(&nid) }) else { return }; let ok = r.error.is_empty() && (200..300).contains(&r.status);
    match n {
        Net::Script(i) => {
            let room = if vm.d.scripts.iter().any(|s| s.id == i) { 0 } else { match vm.yards().find(|r| r.1.scripts.iter().any(|s| s.id == i)) { Some(r) => r.0, None => return } }; vm.go_room(room); let k = vm.d.scripts.iter().position(|s| s.id == i).unwrap_or(0);
            let v = vm.d.scripts[k].n; let n = if v == V::Null { NONE } else { id(vm, v).unwrap_or(NONE) }; let p = pg!(vm); let cs = if n == NONE { None } else { Charset::of(&p.dom.attr(n, a!("charset")).text()) }.unwrap_or(p.cs_of(vm.d.doc)); let s = &mut vm.d.scripts[k]; if ok && crate::csp::intact(&s.sri, &r.body) { s.src = Some(charset::to_utf8(r.body, &r.ctype, cs)); } else { s.bad = true; } vm.go_room(0);
        }
        Net::Pull => { vm.d.hold = false; if let Some(j) = &mut vm.d.job { j.pulled = Some(ok.then_some(r.body)); } }
        Net::Module(i) => if vm.mods[i].room == GONE {} else if ok { vm.go_room(vm.mods[i].room); let b = charset::utf8(r.body); parse_module(vm, i, b); vm.go_room(0); } else { let m = format!("Failed to fetch dynamically imported module: {}", r.req.url); fail_module(vm, i, &m); },
        Net::Fetch(f) => {
            let err = if r.error.is_empty() { V::Null } else { vm.new_str(&r.error) }; let mut l = vec![]; for (k, v) in &r.heads { l.push(vm.new_str(k)); l.push(vm.new_str(v)); } let heads = vm.array(l); let (tx, url, ty) = (vm.new_str(""), vm.new_str(&r.url), vm.new_str(if r.opaque { "opaque" } else if r.cross { "cors" } else { "basic" })); let body = base::bytes(vm, &r.body);
            let l = vec![err, V::Num(r.status as f64), tx, url, heads, body, ty, V::from(r.part as usize)]; if f == V::Null { vm.d.hold = false; vm.d.landed = Some(vm.array(l)); } else { vm.push(Task::Call(f, V::Undef, l)); }
        }
    }
}
pub fn image_fire(vm: &mut Vm, n: Id, ok: bool) { vm.fire_local(n, ok); let v = node(vm, n); vm.d.imgs.retain(|&x| x != v); }
/// Una imagen ha terminado de cargar (o no se ha podido).
pub fn image_done(vm: &mut Vm, ix: usize, ok: bool) {
    let mut l = vec![]; let on = atom(if ok { b"onload" } else { b"onerror" }); let p = pg!(vm); for n in 0..p.dom.n.0.len() as Id { let x = &p.dom.n[n]; if !is!(x.tag, "img") || x.fl & html::FREE != 0 || !(vm.d.out.wrap.get(n as usize).is_some_and(|&w| w != NIL) || p.dom.has(n, on)) { continue; } if p.im.of(&p.dom, n) == Some(ix) { l.push(n); } }
    for n in l { image_fire(vm, n, ok); }
}

/// Los `<link>` que se cargaron antes de que hubiera nadie escuchando, y los marcos vacíos: esos cargan en el acto, así que solo se entera quien lo lleve puesto en la etiqueta.
fn links(vm: &mut Vm) {
    let p = pg!(vm); let d = &p.dom; let l: Vec<(Id, bool)> = d.page().filter(|&n| (d.blank(n) && !p.led.contains(&n) && (d.has(n, a!("onload")) || istarts(d.attr(n, a!("src")).trim_ascii(), b"javascript:"))) || (is!(d.n[n].tag, "link") && (html::is_sheet(d, n) || d.has(n, a!("onload"))))).filter(|&n| d.doc_of(n) == vm.d.doc).filter_map(|n| match p.sheets.iter().rfind(|s| s.node == n) { Some(s) => s.ready.then_some((n, !s.bad)), None => Some((n, true)) }).collect(); for (n, ok) in l { if is!(dr!(vm).n[n].tag, "iframe") { dom::bare(vm, n); } else { vm.fire_at(n, if ok { "load" } else { "error" }); } }
}
/// Una hoja ha terminado de cargar.
pub fn sheet_done(vm: &mut Vm, n: Id, ok: bool) { if vm.d.phase > 0 || vm.d.world { vm.fire_local(n, ok); } }

// ---------- memoria ----------
/// Un objeto de nodo con cosas propias (propiedades, avisos) vive mientras viva su árbol. Se llama con lo demás ya marcado.
pub fn keep_nodes(vm: &mut Vm) {
    let Vm { d, h, .. } = vm; let Some(p) = &d.pg else { return }; let mut todo: Vec<(u32, Id)> = vec![]; let mut live: HashSet<Id> = [DOC].into();
    live.extend(p.dom.held().map(|n| p.dom.root(n)));
    for (n, &w) in d.out.wrap.iter().enumerate().filter(|x| *x.1 != NIL) { let t = p.dom.root(n as Id); if h.marked(O(w)) { live.insert(t); } else if !h.o(O(w)).slots.is_empty() || d.custom.contains_key(&p.dom.n[n as Id].tag) { todo.push((w, t)); } }
    loop { let n = todo.len(); todo.retain(|&(w, t)| { let k = live.contains(&t); if k { h.mark(V::Obj(O(w))); } !k }); if todo.len() == n { break; } h.trace(); for (n, &w) in d.out.wrap.iter().enumerate() { if w != NIL && h.marked(O(w)) { live.insert(p.dom.root(n as Id)); } } }
    for w in &mut d.out.wrap { if *w != NIL && !h.marked(O(*w)) { *w = NIL; } }
}
/// Suelta los árboles que ya nadie puede alcanzar y cuenta lo que ocupa el resto.
pub fn drop_nodes(vm: &mut Vm) {
    let Some(p) = &mut vm.d.pg else { return }; let wrapped: HashSet<Id> = vm.d.out.nodes().chain(p.shared().flat_map(|o| o.nodes())).chain(p.dom.held()).map(|n| p.dom.root(n)).collect(); let mut dead = vec![];
    for n in 0..p.dom.n.0.len() as Id { let x = &p.dom.n[n]; if n == DOC || x.parent != NONE || x.fl & html::FREE != 0 { continue; } if x.tag == 0 && x.kind == html::ATTR { if !vm.d.out.holds(n) && !p.shared().any(|o| o.holds(n)) { dead.push(n); } continue; } let t = p.dom.root(n); if t != DOC && !wrapped.contains(&t) { dead.push(n); dead.extend(p.dom.every(n)); } }
    for n in dead { dom::release(vm, n); } let Some(p) = &mut vm.d.pg else { return }; p.dom.tidy(); let b = vm.h.bytes + p.dom.bytes() + p.memo_bytes(); vm.h.plan(b);
}

// ---------- lo que usa `pagina.js` ----------
fn nums(vm: &mut Vm, l: &[f64]) -> V { let v: Vec<V> = l.iter().map(|&n| V::Num(n)).collect(); vm.array(v) }
fn strs(vm: &mut Vm, l: &[&str]) -> V { let v: Vec<V> = l.iter().map(|s| vm.new_str(s)).collect(); vm.array(v) }
fn int(vm: &mut Vm, a: A, i: usize) -> R<i32> { let v = vm.a(a, i); vm.to_i32(v) }
/// Una hoja: su etiqueta, o su número si la ha creado un script.
fn sheet_id(vm: &mut Vm, a: A) -> R<Id> { match vm.a(a, 0) { V::Num(k) if k >= HIGH as f64 => Ok(k as u32), v => id(vm, v) } }
/// Los scripts no pueden leer ni tocar las hojas de otros sitios.
// límite: tampoco las que su servidor permite leer (`crossorigin`): habría que guardar la respuesta de permisos con la hoja.
fn own_sheet(vm: &mut Vm, n: Id) -> R<()> { if n >= HIGH { return Ok(()); } let p = pg!(vm); let ok = p.sheets.iter().rfind(|s| s.node == n).is_none_or(|s| s.url.is_empty() || s.url.starts_with("data:") || net::origin(&s.url) == net::origin(&p.url)); if ok { Ok(()) } else { dex(vm, "SecurityError", "Failed to read the 'cssRules' property from 'CSSStyleSheet': Cannot access rules") } }
fn rule_list(vm: &mut Vm, t: &[u8], nested: bool) -> V { let l = css::split_rules(t, nested); vm.h.bytes += t.len(); let mut o = vec![]; for (h, b) in l { o.push(vm.new_str(&h)); o.push(b.map_or(V::Null, |b| vm.new_str(&b))); } vm.array(o) }
/// Un documento, o el de la página si no se dice.
fn doc_arg(vm: &mut Vm, a: A, i: usize) -> R<Id> { Ok(match node_or(vm, a, i)? { NONE => DOC, n => n }) }
fn node_or(vm: &mut Vm, a: A, i: usize) -> R<Id> { let v = vm.a(a, i); if v.nullish() { Ok(NONE) } else { id(vm, v) } }
/// Cambia el desplazamiento de la página, en píxeles de pantalla.
pub fn scroll(vm: &mut Vm, x: f32, y: f32) { let p = dom::laid(vm); let to = (x.clamp(0., (p.lay.w - p.env.vw).max(0.)), y.clamp(0., (p.lay.h - p.env.vh).max(0.))); if !x.is_nan() && !y.is_nan() && to != p.scroll { p.scroll = to; vm.d.req.push(Req::Scroll); } }
fn timer(vm: &mut Vm, this: V, a: A, every: bool) -> R { let room = if vm.rooms.is_empty() { 0 } else { vm.room_at(this).unwrap_or(vm.room) }; let f = vm.a(a, 0); let ms = vm.a(a, 1); let ms = vm.to_num(ms)?; let ms = if ms > 0. { ms.min(2147483647.) } else { 0. }; let ms = if vm.d.nest > 4 { ms.max(4.) } else { ms }; let ms = if vm.d.visible { ms } else { ms.max(1000.) }; let id = vm.d.next_id(); let e = Duration::from_secs_f64(ms / 1000.); let args = vm.args(a).into_iter().skip(2).collect(); vm.h.bytes += 100; vm.d.timers.insert((Instant::now() + e, id), Timer { room, id, f, args, every: every.then_some(e), nest: vm.d.nest }); Ok(V::Num(id as f64)) }
fn untimer(vm: &mut Vm, _: V, a: A) -> R { let v = vm.a(a, 0); let n = vm.to_num(v)?; vm.d.timers.retain(|k, _| k.1 as f64 != n); Ok(V::Undef) }
/// Una dirección en trozos, como los da la clase `URL`.
fn url_parts(vm: &mut Vm, u: &url::Url) -> V { let pre = |c: char, s: &Option<String>| match s { Some(s) if !s.is_empty() => format!("{c}{s}"), _ => String::new() }; strs(vm, &[&u.href(true), &format!("{}:", u.scheme), u.host.as_deref().unwrap_or(""), &u.port.map_or(String::new(), |p| p.to_string()), &u.pathname(), &pre('?', &u.query), &pre('#', &u.frag), &u.origin(), &u.user, &u.pass]) }
/// Función que atiende un aviso por `onclick` y similares: la propiedad o, si no, el atributo del HTML.
fn handler(vm: &mut Vm, _: V, a: A) -> R {
    let (c, k) = (vm.a(a, 0), vm.a(a, 1)); let k = vm.to_key(k)?; let v = vm.get(c, k)?; if vm.callable(v) { return Ok(v); } let V::Obj(o) = c else { return Ok(V::Undef) };
    if vm.d.ext.is_some() { return Ok(V::Undef); }   // los `onclick` del HTML son de la página, y en las páginas de extensiones no valen
    let name = vm.h.ktext(k); let gl = vm.room_at(c); let body = if let Some(r) = gl { let d = if r == vm.room { vm.d.doc } else if r == 0 { DOC } else { vm.rooms[r as usize].doc }; dom::body_of(&dr!(vm), d) } else { NONE }; // Algunos atributos de <body> son en realidad de la ventana.
    let win = matches!(name.get(2..).unwrap_or(""), "load" | "error" | "resize" | "scroll" | "focus" | "blur" | "beforeunload" | "unload" | "hashchange" | "popstate" | "pageshow" | "pagehide" | "message" | "storage" | "online" | "offline" | "beforeprint" | "afterprint");
    let n = match *vm.h.k(o) { Kind::Node(n) => { if vm.h.own(o, k).is_some() || (win && is!(dr!(vm).n[n].tag, "body") && dom::body_of(&dr!(vm), dr!(vm).doc_of(n)) == n) { return Ok(V::Undef); } n } _ if gl.is_some() && win => body, _ => return Ok(V::Undef) }; if n == NONE { return Ok(V::Undef); } let p = pg!(vm); if p.dom.n[n].tag == 0 || p.dom.mute(n) { return Ok(V::Undef); } let Some(s) = p.dom.attr_opt(n, atom(name.as_bytes())) else { return Ok(V::Undef) };
    let doc = p.dom.doc_of(n); if !p.csp_of(doc).inline("handler", "", s) { vm.say(format!("`{name}` bloqueado: la propia web prohíbe el código metido en la página (CSP).")); return Ok(V::Undef); } let (s, url) = (s.text(), p.url_of(doc).to_string()); let Some(room) = yard(vm, n)? else { return Ok(V::Undef) }; let was = vm.go_room(room); let src = format!("(function () {{ with (document) with (this) return function {name}(event) {{\n{s}\n}} }})"); let f = (|| { let f = vm.compile_script(src.into_bytes(), &url, 1, true)?; vm.root(f); let f = vm.call(f, V::Undef, &[])?; vm.root(f); vm.call(f, V::Obj(o), &[]) })(); vm.go_room(was); let f = f?; vm.h.put(o, k, f, WC); Ok(f)
}
/// Tamaño de una lista de cabeceras o de pares: `[a, b, c, d]` son dos.
fn pairs(vm: &mut Vm, v: V) -> R<Vec<(String, String)>> { let l = vm.list(v)?; let mut o = vec![]; for p in l.chunks(2) { if let [a, b] = *p { o.push((vm.text(a)?, vm.text(b)?)); } } Ok(o) }
/// Los mandos de un reproductor: elemento, qué, y con qué. Lo que no devuelve nada devuelve, si falla, el nombre del error.
fn av(vm: &mut Vm, _: V, a: A) -> R {
    let (n, op) = (node_or(vm, a, 0)?, text(vm, a, 1)?); if n == NONE || !is!(dr!(vm).n[n].tag, "video" | "audio") { return vm.te("Illegal invocation"); } let v = vm.a(a, 2); let w = vm.a(a, 3); let num = |v: V| if let V::Num(x) = v { x } else { f64::NAN }; let (x, i) = (num(v), num(v).max(0.) as usize);
    match &op[..] {
        "append" => { let b = base::as_bytes(vm, w).unwrap_or_default(); let r = pg!(vm).player(n).append(i, &b); return Ok(r.err().map_or(V::Undef, |e| vm.new_str(e))); }
        "blob" => { let (b, u) = (base::as_bytes(vm, v).unwrap_or_default(), text(vm, a, 3)?); let m = pg!(vm).player(n); m.load(&u, 1); m.got(200, "", b); return Ok(V::Undef); } "mse" => { let u = text(vm, a, 2)?; pg!(vm).player(n).load(&u, 2); return Ok(V::Undef); }
        "src" => { let s = pg!(vm).player(n).src.clone(); return Ok(vm.new_str(if s == "-" { "" } else { &s })); } _ => {}
    }
    let p = pg!(vm); let acted = p.acted; let m = p.player(n); let mut r = None; let some = match &op[..] {
        "get" => { let c = m.counts(); let b = |x: bool| x as u8 as f64; match i { 0 => b(m.paused), 1 => b(m.ended), 2 => b(m.seeking), 3 => m.ready as f64, 4 => if m.err == 4 { 3. } else { m.kind as f64 }, 5 => m.err as f64, 6 => m.vol, 7 => b(m.muted), 8 => m.rate, 9 => m.size.0 as f64, 10 => m.size.1 as f64, 11 => c[0] as f64, 12 => c[1] as f64, 13 => if m.ready == 0 { 0. } else { m.time() }, 14 => if m.ready == 0 { f64::NAN } else { m.length() }, 15 => m.length(), _ => 0. } }
        "ranges" => { let l: Vec<f64> = m.ranges(matches!(v, V::Num(_)).then_some(i)).into_iter().flat_map(|r| [r.0, r.1]).collect(); return Ok(nums(vm, &l)); }
        "add" => m.add() as f64, "play" => { if m.err == 4 { r = Some("NotSupportedError"); } else if !acted && !m.silent() { r = Some("NotAllowedError"); } else { m.play(); } f64::NAN }
        o => { match o { "pause" => m.pause(), "seek" => m.seek(x), "vol" => m.volume(x, m.muted), "mute" => m.volume(m.vol, x != 0.), "rate" => m.speed(x), "load" => { if !m.paused { m.pause(); } m.touched = false; m.load("", 0); } "cut" => { let l = vm.list(w)?; if let [a, b] = l[..] { pg!(vm).player(n).cut(i, num(a), num(b)); } } "abort" => m.abort(i), "gone" => m.drop_feed(i), "plus" => m.plus(i, num(w)), "long" => m.set_length(x), "done" => m.done(x != 0.), _ => {} } return Ok(V::Undef); }
    }; Ok(match r { Some(e) => vm.new_str(e), None if op == "play" => V::Undef, None => V::Num(some) })
}
const NATIVE: &[(&str, u8, Nf)] = &[
    ("av", 4, av), ("can", 2, |vm, _, a| { let s = text(vm, a, 0)?; Ok(V::Num(crate::media::can(&s, vm.truthy(vm.a(a, 1))) as f64)) }),
    ("now", 0, |vm, _, _| Ok(V::Num(clock(vm)))), ("post", 2, |vm, _, a| { let (f, l) = (vm.a(a, 0), vm.a(a, 1)); let l = vm.list(l)?; vm.push(Task::Call(f, V::Undef, l)); Ok(V::Undef) }), ("report", 1, |vm, _, a| { let e = vm.a(a, 0); vm.uncaught(e); Ok(V::Undef) }), ("mute", 1, |vm, _, a| { vm.d.mute = vm.truthy(vm.a(a, 0)); Ok(V::Undef) }),
    /* por dónde pasa un aviso, y a quién cree cada uno que le ha pasado, si no es a todos el mismo. El segundo: si sale de la sombra en la que ocurre */
    ("path", 2, |vm, _, a| {
        let t = vm.a(a, 0); let g = V::Obj(vm.gl_of(0)); let n = if let V::Obj(o) = t { if let Kind::Node(n) = *vm.h.k(o) { n } else { NONE } } else { NONE }; if n == NONE { let l = vm.array(if t.obj().is_some() { vec![t] } else { vec![] }); return Ok(vm.array(vec![l, V::Null])); }
        let out = vm.truthy(vm.a(a, 1)); let d = &dr!(vm); let (mut l, mut c, mut shade) = (vec![], n, false); let home = if d.shadows.is_empty() { NONE } else { d.tree(n) }; while c != NONE { l.push(c); c = match d.slot_of(c) { Some(s) => s, None if d.n[c].parent != NONE => d.n[c].parent, None => match d.owner(c) { Some(h) => { shade = true; if out || c != home { h } else { NONE } } None => NONE } }; }
        let aims: Vec<Id> = if shade { l.iter().map(|&c| d.aim(n, c)).collect() } else { vec![] }; let on = l.last() == Some(&DOC); let mut v: Vec<V> = l.into_iter().map(|n| node(vm, n)).collect(); let mut w: Vec<V> = aims.into_iter().map(|n| node(vm, n)).collect(); if on { v.push(g); if let Some(&z) = w.last() { w.push(z); } }
        let (v, w) = (vm.array(v), if shade { vm.array(w) } else { V::Null }); Ok(vm.array(vec![v, w]))
    }),
    ("aim", 2, |vm, _, a| { let (n, by) = (id(vm, vm.a(a, 0))?, id(vm, vm.a(a, 1))?); let r = dr!(vm).aim(n, by); Ok(node(vm, r)) }), ("over", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; let d = &dr!(vm); let r = d.way(n).skip(1).find(|&c| d.n[c].tag != 0 && c != DOC).unwrap_or(NONE); Ok(node(vm, r)) }),
    ("shade", 2, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; let shut = vm.truthy(vm.a(a, 1)); let d = &mut dm!(vm); if !d.shady(n) { return Ok(V::Null); } if let Some(s) = d.shadow(n) { if d.n[s].fl & RAN == 0 || (d.n[s].fl & ON != 0) != shut { return Ok(V::Null); } d.n[s].fl &= !RAN; dom::empty(vm, s)?; return Ok(node(vm, s)); } let s = d.shade(n); if shut { d.n[s].fl |= ON; } let p = pg!(vm); if p.dom.attached(n) { p.redo(n); } Ok(node(vm, s)) }),
    ("veil", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; dm!(vm).veil(n); Ok(V::Undef) }), ("keeper", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; let h = dr!(vm).owner(n).unwrap_or(NONE); Ok(node(vm, h)) }), ("closed", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; Ok(V::Bool(dr!(vm).n[n].fl & ON != 0)) }),
    ("slot", 1, |vm, _, a| { let v = vm.a(a, 0); dom::slot_of(vm, v, a) }), ("slotted", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; let l = dr!(vm).slotted(n); Ok(dom::nodes(vm, l)) }), ("named", 1, |vm, _, a| { let s = text(vm, a, 0)?; let k = atom(s.as_bytes()); let d = &dr!(vm); let doc = if vm.d.doc == NONE { DOC } else { vm.d.doc }; let l = d.page().filter(|&n| d.n[n].tag == k && d.doc_of(n) == doc).collect(); Ok(dom::nodes(vm, l)) }),
    ("on", 2, handler), ("type", 1, |vm, _, a| { let s = text(vm, a, 0)?; vm.d.out.types.insert(s); Ok(V::Undef) }),
// `url(texto, base, de la página)`: sin base, ''; con lo último, lo que pregunta va en las letras de la página
    ("url", 3, |vm, _, a| { let (u, b) = (text(vm, a, 0)?, text(vm, a, 1)?); let cs = if vm.truthy(vm.a(a, 2)) { pg!(vm).cs_of(vm.d.doc) } else { UTF8 }; let b = if b.is_empty() { None } else { let Some(b) = url::parse(&b, None, UTF8) else { return Ok(V::Null) }; Some(b) }; Ok(match url::parse(&u, b.as_ref(), cs) { Some(u) => url_parts(vm, &u), None => V::Null }) }),
    ("urlset", 4, |vm, _, a| { let (u, k, v) = (text(vm, a, 0)?, text(vm, a, 1)?, text(vm, a, 2)?); let cs = if vm.truthy(vm.a(a, 3)) { pg!(vm).cs_of(vm.d.doc) } else { UTF8 }; let Some(mut u) = url::parse(&u, None, UTF8) else { return Ok(V::Null) }; u.set(&k, &v, cs); Ok(url_parts(vm, &u)) }),
    ("query", 1, |vm, _, a| { let s = text(vm, a, 0)?; let mut l = vec![]; for p in s.split('&').filter(|p| !p.is_empty()) { let (k, v) = p.split_once('=').unwrap_or((p, "")); let mut f = |s: &str| UTF8.read(&url::unesc(&s.replace('+', " ")), true, false, &mut 0).map_or(String::new(), |r| r.0); let (k, v) = (f(k), f(v)); l.push(strs(vm, &[&k, &v])); } Ok(vm.array(l)) }),
    ("formenc", 1, |vm, _, a| { let s = text(vm, a, 0)?; let mut o = String::with_capacity(s.len()); UTF8.percent(&s, url::in_form, true, &mut o); Ok(vm.new_str(&o)) }),
    ("charset", 0, |vm, _, _| { let n = pg!(vm).cs.name(); Ok(vm.new_str(n)) }), ("label", 1, |vm, _, a| { let s = text(vm, a, 0)?; Ok(Charset::of(&s).map_or(V::Null, |c| vm.new_str(c.name()))) }), ("encode", 2, |vm, _, a| { let (s, l) = (text(vm, a, 0)?, text(vm, a, 1)?); let b = Charset::of(&l).unwrap_or(UTF8).bytes(&s); Ok(base::bytes(vm, &b)) }),
    // `deco(bytes, en qué, estricto, último trozo, estado)`: el texto, cuántos bytes ha leído y el estado para el siguiente
    ("deco", 5, |vm, _, a| { let b = base::as_bytes(vm, vm.a(a, 0)).unwrap_or_default(); let l = text(vm, a, 1)?; let (strict, last, mut st) = (vm.truthy(vm.a(a, 2)), vm.truthy(vm.a(a, 3)), int(vm, a, 4)? as u8); vm.room(b.len())?; let Some((s, n)) = Charset::of(&l).unwrap_or(UTF8).read(&b, last, strict, &mut st) else { return Ok(V::Null) }; let s = vm.new_str(&s); Ok(vm.array(vec![s, V::Num(n as f64), V::Num(st as f64)])) }),
    ("enc", 1, |vm, _, a| { let s = text(vm, a, 0)?; Ok(base::bytes(vm, s.as_bytes())) }), ("dec", 1, |vm, _, a| { let b = base::as_bytes(vm, vm.a(a, 0)).unwrap_or_default(); vm.room(b.len())?; Ok(V::Str(vm.h.bstr(&b))) }),
    ("code", 3, |vm, _, a| { let (id, url) = (int(vm, a, 0)? as u32, text(vm, a, 1)?); let v = vm.a(a, 2); let b = base::as_bytes(vm, v); let status = if b.is_some() { 200 } else { 404 }; arrived(vm, id, Response { status, body: b.unwrap_or_default(), ctype: "text/javascript;charset=utf-8".into(), req: net::Request { url, ..Default::default() }, ..Default::default() }); Ok(V::Undef) }),
    ("zip", 2, |vm, _, a| { let (b, k) = (base::as_bytes(vm, vm.a(a, 0)).unwrap_or_default(), text(vm, a, 1)?); vm.room(b.len())?; Ok(base::bytes(vm, &crate::pics::zip(&b, &k))) }), ("unzip", 2, |vm, _, a| { let (b, k) = (base::as_bytes(vm, vm.a(a, 0)).unwrap_or_default(), text(vm, a, 1)?); match crate::pics::unzip(&b, &k, 128 << 20) { Some(o) => { vm.room(o.len())?; Ok(base::bytes(vm, &o)) } None => Ok(V::Null) } }),
    ("btoa", 1, |vm, _, a| { let b = base::as_bytes(vm, vm.a(a, 0)).unwrap_or_default(); let s = net::to_b64(&b); Ok(vm.new_str(&s)) }), ("atob", 1, |vm, _, a| { let s: String = text(vm, a, 0)?.chars().filter(|c| !c.is_ascii_whitespace()).collect(); let t = if s.len() % 4 == 0 { s.strip_suffix("==").or(s.strip_suffix('=')).unwrap_or(&s) } else { &s }; if t.len() % 4 == 1 || !t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/') { return Ok(V::Null); } let b = net::b64(t.as_bytes()); Ok(V::Str(vm.h.lat(&b))) }),
    ("form", 2, |vm, _, a| { let (f, b) = (node_or(vm, a, 0)?, node_or(vm, a, 1)?); let l = pg!(vm).form_data(f, b); let l: Vec<V> = l.iter().map(|(k, v, c)| if *c == NONE { strs(vm, &[k, v]) } else { let l = vec![vm.new_str(k), node(vm, *c)]; vm.array(l) }).collect(); Ok(vm.array(l)) }),
    ("chose", 3, |vm, _, a| { let (n, s, k) = (node_or(vm, a, 0)?, text(vm, a, 1)?, int(vm, a, 2)?); let p = pg!(vm); if p.dom.picks(n) { let c = p.ctl(n); c.sel = k.max(0) as usize; c.dirty = true; p.layout_dirty = true; p.write(n, s); } Ok(V::Undef) }),
    ("read", 3, |vm, _, a| { let mut k = [0f64; 3]; for (i, k) in k.iter_mut().enumerate() { let v = vm.a(a, i); *k = vm.to_num(v)?; } if !(0. ..=net::BIG_MAX as f64).contains(&k[2]) { return vm.rg("Array buffer allocation failed"); } vm.room_buf(k[2] as usize)?; use std::io::{Read, Seek}; let mut b = vec![0; k[2] as usize]; Ok(if vm.d.files.get_mut(k[0] as usize).is_some_and(|f| f.seek(std::io::SeekFrom::Start(k[1] as u64)).is_ok() && f.read_exact(&mut b).is_ok()) { base::bytes(vm, &b) } else { V::Null }) }),
    ("fetch", 7, |vm, _, a| { let (url, method, h, mode, creds, f) = (text(vm, a, 0)?, text(vm, a, 1)?, vm.a(a, 2), text(vm, a, 4)?, text(vm, a, 5)?, vm.a(a, 6)); let heads = pairs(vm, h)?; let body = base::as_bytes(vm, vm.a(a, 3)).unwrap_or_default(); if body.len() > crate::wire::FIT { return vm.te("Failed to fetch: the body is too large"); } let id = vm.d.next_id(); vm.d.nets.insert(id, Net::Fetch(f)); vm.h.bytes += body.len() + 200; vm.d.req.push(Req::Get(Box::new(Get { id, url, method, heads, body, kind: net::Kind::Xhr, csp: Default::default(), cors: mode != "no-cors", same: mode == "same-origin", creds: match &creds[..] { "omit" => 0, "include" => 2, _ => 1 }, whole: f == V::Null }))); Ok(V::Num(id as f64)) }),
    ("sock", 3, |vm, _, a| { let (url, p, f) = (text(vm, a, 0)?, text(vm, a, 1)?, vm.a(a, 2)); let id = vm.d.next_id(); vm.d.nets.insert(id, Net::Fetch(f)); vm.h.bytes += 400; vm.d.req.push(Req::Get(Box::new(Get { id, url, heads: if p.is_empty() { vec![] } else { vec![("sec-websocket-protocol".into(), p)] }, kind: net::Kind::Xhr, creds: 2, ..Default::default() }))); Ok(V::Num(id as f64)) }),
    ("say", 3, |vm, _, a| { let (id, op) = (int(vm, a, 0)? as u32, int(vm, a, 1)? as u8); let b = base::as_bytes(vm, vm.a(a, 2)).unwrap_or_default(); if b.len() > crate::wire::FIT { return vm.te("The message is too large"); } if vm.d.nets.contains_key(&id) { vm.h.bytes += b.len() + 100; vm.d.req.push(Req::Say(id, op, b)); } Ok(V::Undef) }),
    ("abort", 1, |vm, _, a| { let n = int(vm, a, 0)? as u32; if vm.d.nets.remove(&n).is_some() { vm.d.req.push(Req::Say(n, 0, vec![])); } Ok(V::Undef) }), ("html", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; if n == NONE { return Ok(V::Str(vm.h.empty)); } let s = dr!(vm).html_of(n, n != DOC); Ok(V::Str(vm.h.bstr(&s))) }), ("watch", 4, |vm, _, a| { let (n, who, what) = (node_or(vm, a, 0)?, int(vm, a, 1)? as u32, int(vm, a, 2)? as u8); let only = if let V::Str(s) = vm.a(a, 3) { Some(vm.h.text(s)) } else { None }; let m = &mut vm.d.out.watch; let l = m.entry(n).or_default(); l.retain(|w| w.who != who); if what > 0 { l.push(Want { who, what, only }); } if l.is_empty() { m.remove(&n); } Ok(V::Undef) }), ("muts", 0, |vm, _, _| { let l = std::mem::take(&mut vm.d.muts); Ok(vm.array(l)) }), ("tick", 0, |vm, _, _| { vm.d.looks = true; vm.d.look = true; Ok(V::Undef) }),
    ("play", 5, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; let k = int(vm, a, 1)?; let (t, ease) = (text(vm, a, 2)?, text(vm, a, 4)?); let mut how = [0.; 5]; for (o, v) in how.iter_mut().zip(vm.list(vm.a(a, 3))?) { *o = vm.to_num(v)?; } vm.d.moving = true; vm.h.bytes += t.len() + 400; let p = dom::laid(vm); p.tick(); let Page { moves, dom, .. } = p; Ok(V::Num(moves.play(dom, n, k.clamp(0, 2) as usize, crate::css::frames(t.as_bytes()), how, ease.as_bytes()) as f64)) }),
    ("moving", 3, |vm, _, a| { let (id, what, v) = (int(vm, a, 0)?, text(vm, a, 1)?, vm.a(a, 2)); let v = vm.to_num(v)?; let p = pg!(vm); p.tick(); match p.moves.control(id as u32, &what, v) { Some(r) => Ok(nums(vm, &r)), None => Ok(V::Null) } }),
    ("trace", 2, |vm, _, a| { let d = dom::text(vm, a, 0)?; let at = vm.a(a, 1); let mut p = crate::svg::Path::new(0.02); p.read(d.as_bytes()); if at == V::Undef { return Ok(V::Num(p.walk(0.).0 as f64)); } let at = vm.to_num(at)?; let (_, (x, y)) = p.walk(at as f32); Ok(nums(vm, &[x as f64, y as f64])) }),
    ("moves", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; vm.d.moving = true; let p = dom::laid(vm); let l: Vec<f64> = p.moves.of(&p.dom, Some(n).filter(|&n| n != NONE)).into_iter().map(|x| x as f64).collect(); Ok(nums(vm, &l)) }),
    ("rect", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let r = if n == NONE { [0.; 4] } else { dom::rect(vm, n) }; Ok(nums(vm, &r)) }), ("win", 0, |vm, _, _| { let p = pg!(vm); let s = p.env.s as f64; let l = [p.env.vw as f64 / s, p.env.vh as f64 / s, p.scroll.0 as f64 / s, p.scroll.1 as f64 / s].map(|v| v.round()); Ok(nums(vm, &[l[0], l[1], l[2], l[3], s])) }), ("shown", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; Ok(V::Bool(n != NONE && dom::laid(vm).lay.box_of(n).is_some())) }), ("size", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let s = dom::size(vm, n); Ok(nums(vm, &[s[0], s[1], s[4], s[5]])) }),
    ("panes", 1, |vm, _, a| { let d = doc_arg(vm, a, 0)?; Ok(V::from(panes(vm, d).count())) }), ("href", 1, |vm, _, a| { let d = doc_arg(vm, a, 0)?; let p = pg!(vm); let s = if d == DOC || p.dom.sites.contains_key(&d) { p.url_of(d).to_string() } else { "about:blank".into() }; Ok(vm.new_str(&s)) }), ("ref", 1, |vm, _, a| { let d = doc_arg(vm, a, 0)?; let p = pg!(vm); let s = match p.dom.host(d) { Some(f) => p.url_of(p.dom.doc_of(f)).split('#').next().unwrap_or("").to_string(), None => p.kin.as_ref().map_or(String::new(), |k| k.from.clone()) }; Ok(vm.new_str(&s)) }),
    ("kin", 0, |vm, _, _| { let Some(k) = pg!(vm).kin.clone() else { return Ok(V::Null) }; let l = vec![V::from(k.up as usize), V::from(k.top as usize), vm.new_str(&k.name), V::Bool(k.opaque)]; Ok(vm.array(l)) }),
    ("mail", 4, |vm, _, a| { let (to, n, want, s) = (int(vm, a, 0)? as u32, node_or(vm, a, 1)?, text(vm, a, 2)?, text(vm, a, 3)?); vm.room(s.len())?; vm.d.req.push(Req::Mail(to, n, want, s)); Ok(V::Undef) }),
    ("steer", 3, |vm, _, a| { let (to, n, u) = (int(vm, a, 0)? as u32, node_or(vm, a, 1)?, text(vm, a, 2)?); vm.d.req.push(Req::Steer(to, n, u)); Ok(V::Undef) }),
    ("finger", 3, |vm, _, a| { let (how, m) = (int(vm, a, 0)?, int(vm, a, 2)?); let d = vm.a(a, 1); let d = vm.to_num(d)? as f32; vm.d.req.push(Req::Finger(how as u8, d, m)); Ok(V::Undef) }), ("touch", 0, |_, _, _| Ok(V::Bool(crate::app::hands::touch()))),
    ("reach", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let p = pg!(vm); let no = if n == NONE { 0 } else { p.dom.way(n).filter_map(|k| p.sty.v.get(p.sty.of.get(k as usize)?[0] as usize)).fold(0, |o, s| o | s.palm) }; Ok(V::from(7 & !no as usize)) }),
    ("wheel", 2, |vm, _, a| { let (d, m) = (vm.a(a, 0), int(vm, a, 1)?); let d = vm.to_num(d)? as f32; vm.d.req.push(Req::Wheel(d, m)); Ok(V::Undef) }),
     ("seen", 0, |vm, _, _| Ok(V::Bool(vm.d.visible))), ("hist", 0, |vm, _, _| Ok(V::from(vm.d.hist))), ("move", 1, |vm, _, a| { let n = int(vm, a, 0)?; vm.d.req.push(Req::Move(n)); Ok(V::Undef) }),
    /* a dónde, cómo y de qué documento es la ventana que se lleva */ ("go", 3, |vm, _, a| {
        let (s, how, d) = (text(vm, a, 0)?, int(vm, a, 1)? as u8, doc_arg(vm, a, 2)?); let js = s.trim_start().to_ascii_lowercase().starts_with("javascript:"); let p = pg!(vm); let f = p.dom.host(d); if js { if let Some(f) = f { let s = s.trim_start()[11..].to_string(); return dom::script_url(vm, f, &s).map(|_| V::Undef); } return Ok(V::Undef); }
        let u = if how == 2 { p.url_of(d).to_string() } else { net::link(p.base_of(vm.d.doc), s.as_bytes(), p.cs_of(vm.d.doc), false) }; if u.is_empty() { return dex(vm, "SyntaxError", &format!("'{s}' is not a valid URL.")); } vm.d.req.push(match f { Some(f) if how < 3 => Req::Steer(0, f, u), _ => Req::Go(u, how) }); Ok(V::Undef) }),
    ("push", 4, |vm, _, a| { let (u, t, r, d) = (text(vm, a, 0)?, int(vm, a, 1)?, vm.truthy(vm.a(a, 2)), doc_arg(vm, a, 3)?); let p = pg!(vm); if d != DOC { if let Some(s) = p.dom.sites.get_mut(&d).filter(|s| net::twin(&u, &s.url)) { if s.base == s.url { s.base.clone_from(&u); } s.url = u; } return Ok(V::Undef); } if !net::twin(&u, &p.url) { return Ok(V::Undef); } p.set_url(&u); if !r { vm.d.hist += 1; } vm.d.req.push(Req::Push(u, t, r)); Ok(V::Undef) }), ("media", 1, |vm, _, a| { let s = text(vm, a, 0)?; let mut e = pg!(vm).env; if let Some(f) = (vm.d.doc != DOC && vm.d.doc != NONE).then(|| dr!(vm).host(vm.d.doc)).flatten() { let p = dom::laid(vm); let [_, _, w, h] = p.lay.pos(f).unwrap_or([0.; 4]); (e.vw, e.vh) = (w, h); } Ok(V::Bool(css::media_matches(&e, s.as_bytes()))) }), ("supports", 1, |vm, _, a| { let s = text(vm, a, 0)?; Ok(V::Bool(css::supports(s.as_bytes()))) }),
    ("tokens", 2, |vm, _, a| { let v = vm.a(a, 0); id(vm, v)?; let k = text(vm, a, 1)?; let k = dom::atom_of(vm, &k); let p = vm.d.hosts[0]; Ok(dom::host(vm, Host::Tokens(v, k), p)) }),
    // Una parte de lo nuestro que casi ninguna página usa: se compila al pedirla.
    ("part", 0, |vm, _, _| { let f = vm.compile_script(include_bytes!("../datos/cifrado.js").to_vec(), "about:nativo", 1, true)?; vm.root(f); vm.call(f, V::Undef, &[]) }),
    // (qué, un número, hasta cuatro listas de bytes, dos números más): cuentas de cifrado, o nulo si no salen
    ("crypt", 8, |vm, _, a| {
        use crate::crypt as c; let (op, n, turns, len) = (text(vm, a, 0)?, int(vm, a, 1)?, int(vm, a, 6)?.max(1) as u32, int(vm, a, 7)?.clamp(0, 1 << 20) as usize); let mut b: [Vec<u8>; 4] = Default::default();
        for (i, o) in b.iter_mut().enumerate() { let v = vm.a(a, i + 2); *o = match base::as_bytes(vm, v) { Some(b) => b, None if matches!(v, V::Obj(_)) => { let mut l = vec![]; for x in vm.list(v)? { l.push(vm.to_num(x)? as u8); } l } None => vec![] }; } let [x, y, z, w] = &b;
        let r = match &*op {
            "sum" => Some(c::hash(n, x)), "mac" => Some(c::Mac::new(n, x).of(y)), "pbkdf2" => Some(c::stretch(n, x, y, turns, len)), "gcm" => c::gcm(x, y, z, w, (n & 31) as usize, n & 256 != 0), "ctr" => c::count(x, y, n as u32, z), "cbc" => c::cbc(x, y, z, n != 0), "kw" => c::wrap(x, z, n != 0),
            "pow" => c::powmod(x, y, z), "prime" => c::prime(n.max(0) as usize, x.iter().take(8).fold(0, |v, &b| v << 8 | b as u64)), "ec" => c::on_curve(n, x, y, z), "ed" => c::ed25519(x, y, z), "x" => c::x25519(x, y), _ => None };
        Ok(match r { Some(r) => base::bytes(vm, &r), None => V::Null })
    }),
    ("rand", 1, |vm, _, a| { let n = int(vm, a, 0)?.clamp(0, 65536) as usize; let mut b = vec![0; n]; crate::plat::random(&mut b); Ok(base::bytes(vm, &b)) }),
    ("scroll", 2, |vm, _, a| { let (x, y) = (vm.a(a, 0), vm.a(a, 1)); let (x, y) = (vm.to_num(x)? as f32, vm.to_num(y)? as f32); let s = pg!(vm).env.s; scroll(vm, x * s, y * s); Ok(V::Undef) }), ("into", 2, |vm, _, a| {
        let (n, how) = (node_or(vm, a, 0)?, int(vm, a, 1)?); let to = |at: f32, h: f32, view: f32| match how { 0 => at, 1 if at >= 0. && at + h <= view => 0., 1 if at < 0. => at, 1 => at.min(at + h - view), 2 => at + (h - view) / 2., _ => at + h - view };   // 0 arriba, 1 lo justo para que se vea, 2 en medio, 3 abajo
        let p = dom::laid(vm); let up: Vec<Id> = p.dom.way(n).skip(1).filter(|&q| p.lay.box_of(q).is_some_and(|b| p.lay.rolls.contains_key(&b))).collect(); let mut did = vec![];
        for q in up { let (Some(e), Some(o), Some(b)) = (p.lay.pos(n), p.lay.pos(q), p.lay.box_of(q)) else { continue }; let r = p.lay.rolls[&b]; let y = to(e[1] - o[1] - p.lay.b[b].bd[0], e[3], r.size[1]); if p.roll(q, [f32::NAN, r.at[1] + y]) { did.push(Req::Roll(q)); } }
        vm.d.req.extend(did); let r = dom::rect(vm, n); let p = pg!(vm); let (s, (x, y), vh) = (p.env.s, p.scroll, p.env.vh); scroll(vm, x, y + to(r[1] as f32 * s, r[3] as f32 * s, vh)); Ok(V::Undef)
    }),
    // Hojas de estilo. `sheet`: cuándo cambió (nulo si no ha llegado); `rules`: cabeceras y cuerpos, una detrás de otro; `rule`: mete una regla, la quita (nulo) o cambia la hoja entera (-1).
    ("sheet", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let p = pg!(vm); if p.sheets_dirty { p.sync_sheets(); } let ok = p.dom.attached(n) && (is!(p.dom.n[n].tag, "style") || p.sheets.iter().rfind(|s| s.node == n).is_some_and(|s| s.ready && !s.bad)); Ok(if ok { V::Num(p.stamps.get(&n).copied().unwrap_or(0) as f64) } else { V::Null }) }),
    ("rules", 1, |vm, _, a| { let n = sheet_id(vm, a)?; own_sheet(vm, n)?; let t = pg!(vm).sheet_text(n).unwrap_or_default(); vm.room(t.len())?; Ok(rule_list(vm, &t, false)) }), ("split", 2, |vm, _, a| { let s = text(vm, a, 0)?; let nested = vm.truthy(vm.a(a, 1)); Ok(rule_list(vm, s.as_bytes(), nested)) }),
    ("rule", 3, |vm, _, a| { let n = sheet_id(vm, a)?; own_sheet(vm, n)?; let i = vm.a(a, 1); let i = vm.to_num(i)?; let t = if vm.a(a, 2) == V::Null { None } else { Some(text(vm, a, 2)?) }; vm.h.bytes += t.as_ref().map_or(0, String::len); let p = pg!(vm); let k = if i < 0. { p.extra.insert(n, Own { l: vec![t.unwrap_or_default().into()], raw: true }); p.stamp(n) } else { p.edit_sheet(n, i as usize, t.as_deref()) }; Ok(V::Num(k as f64)) }),
    ("off", 2, |vm, _, a| { let n = sheet_id(vm, a)?; let on = vm.truthy(vm.a(a, 1)); let p = pg!(vm); if if on { p.off.insert(n) } else { p.off.remove(&n) } { p.sheets_dirty = true; p.style_dirty = true; } Ok(V::Undef) }), ("key", 0, |vm, _, _| { let k = pg!(vm).stamp(NONE); Ok(V::Num((k | HIGH) as f64)) }), ("adopt", 3, |vm, _, a| { let t = node_or(vm, a, 0)?; let t = if t == NONE { DOC } else { t }; let mut l = [vec![], vec![]]; for (i, l) in l.iter_mut().enumerate() { let v = vm.a(a, i + 1); for x in vm.list(v)? { l.push(vm.to_num(x)? as u32); } } let p = pg!(vm); let [old, new] = l; p.adopted.retain(|a| a.0 != t || !old.contains(&a.1)); p.adopted.extend(new.into_iter().map(|k| (t, k))); for k in &old { if !p.adopted.iter().any(|a| a.1 == *k) { p.extra.remove(k); } } if p.dom.attached(t) { p.sheets_dirty = true; p.style_dirty = true; } Ok(V::Undef) }),
    /* lo de los marcos del mismo sitio (`rooms`): un objeto global recién hecho, el que ya había dejado como nuevo, y la habitación para un marco, su documento y su ventana */ ("globe", 1, |vm, _, a| { let o = if let V::Obj(o) = vm.a(a, 0) { o } else { let p = vm.h.proto(vm.gl_of(0)); vm.h.alloc(Kind::Plain, p) }; vm.fresh_globe(o); Ok(V::Obj(o)) }),
    ("house", 3, |vm, _, a| { let (f, d, w) = (node_or(vm, a, 0)?, node_or(vm, a, 1)?, vm.a(a, 2)); if let V::Obj(w) = w { vm.leave_rooms(); if vm.room_of(d).is_none() { vm.new_room(d, f, w); } } Ok(V::Undef) }),
    ("noNodes", 0, |vm, _, _| Ok(dom::node_list(vm, vec![]))), ("pick", 1, tree::pick), ("back", 1, tree::pick_back), ("setPick", 3, tree::put_pick), ("trek", 1, tree::trek), ("trekAt", 3, tree::trek_at), ("nthAttr", 2, tree::nth_attr), ("seenAttrs", 1, tree::seen_attrs), ("kind", 4, tree::new_kind), ("xml", 3, tree::new_xml), ("readXml", 2, |vm, _, a| { let (s, m) = (text(vm, a, 0)?, text(vm, a, 1)?); vm.room(s.len() * 4)?; let n = dm!(vm).create(a!("#document"), 0); dm!(vm).fill_xml(n, &s, &m, true, false); vm.h.bytes += s.len() * 3 + 400; Ok(node(vm, n)) }), ("xmlText", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; dom::xml_text(vm, n, false, false) }),
    /* lo escrito en el documento de un marco */ ("fill", 2, |vm, _, a| { let d = id(vm, vm.a(a, 0))?; let s = text(vm, a, 1)?; if dr!(vm).host(d).is_some() { dom::fill(vm, d, &s)?; } Ok(V::Undef) }),
    ("here", 0, |vm, _, _| Ok(V::Obj(vm.gl))),
    ("decls", 2, |vm, _, a| { let s = text(vm, a, 0)?; vm.h.bytes += s.len(); let r = vm.a(a, 1); let p = vm.d.hosts[1]; Ok(dom::host(vm, Host::Rule(s.into(), r), p)) }),
    ("frag", 3, |vm, _, a| { let n = node_or(vm, a, 0)?; let s = text(vm, a, 1)?; let run = vm.truthy(vm.a(a, 2)); vm.room(s.len() * 4)?; let f = dom::frag(vm, if n == NONE { DOC } else { n }, &s, run)?; Ok(node(vm, f)) }), ("host", 1, |vm, _, a| { let n = id(vm, vm.a(a, 0))?; let d = &dr!(vm); let h = d.host(d.top(n)); Ok(h.map_or(V::Null, |h| node(vm, h))) }), ("guest", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let p = pg!(vm); if n == NONE || !p.dom.attached(n) { return Ok(V::Null); } if let Some(g) = p.dom.guest(n) { return Ok(node(vm, g)); } if p.far.contains(&n) || (!p.dom.blank(n) && !p.homely(n)) { return Ok(V::Null); } vm.h.bytes += 1000; let g = pg!(vm).guest(n); Ok(node(vm, g)) }), ("doc", 1, |vm, _, a| { let s = text(vm, a, 0)?; vm.room(s.len() * 4)?; vm.h.bytes += s.len() * 3 + 400; let n = html::document(&mut dm!(vm), s.as_bytes(), false, false); Ok(node(vm, n)) }),
    ("text", 1, |vm, _, a| { let v = vm.a(a, 0); let s = vm.show(v); Ok(vm.new_str(&s)) }), ("reset", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; pg!(vm).reset(n); Ok(V::Undef) }), ("log", 2, |vm, _, a| { let (mut s, l) = (text(vm, a, 0)?, vm.a(a, 1)); for (i, v) in vm.list(l)?.into_iter().enumerate() { if i > 0 { s.push(' '); } if let V::Str(t) = v { s += &vm.h.text(t); } else { s += &vm.show(v); } } vm.say(s); Ok(V::Undef) }),
    ("store", 1, |vm, _, a| { let i = int(vm, a, 0)?; let p = vm.d.hosts[3]; Ok(dom::host(vm, Host::Store(i.clamp(0, 2) as usize), p)) }), ("css", 1, |vm, _, a| { let v = vm.a(a, 0); id(vm, v)?; let p = vm.d.hosts[1]; Ok(dom::host(vm, Host::Style(v, true), p)) }),
    ("define", 2, |vm, _, a| { let s = text(vm, a, 0)?; let l = vm.a(a, 1); let mut o = vec![]; for v in vm.list(l)? { let s = vm.text(v)?; o.push(atom(s.as_bytes())); } let k = atom(s.as_bytes()); vm.d.custom.insert(k, o); let p = pg!(vm); p.dom.known.insert(k, ()); p.style_dirty |= p.knows(b'd'); Ok(V::Undef) }), ("lang", 0, |vm, _, _| Ok(vm.new_str(crate::say::locale()))), ("ua", 0, |vm, _, _| { let s = net::ua(&net::host(&pg!(vm).url)); Ok(vm.new_str(s)) }),
    /* una variable declarada desde un script */ ("prop", 1, |vm, _, a| { let t = text(vm, a, 0)?; let p = pg!(vm); let k = NONE - 1; p.extra.entry(k).or_insert(crate::page::Own { l: vec![], raw: false }).l.push(t.into()); if !p.adopted.contains(&(DOC, k)) { p.adopted.insert(0, (DOC, k)); } p.stamp(k); Ok(V::Undef) }), ("create", 1, |vm, _, a| { let s = text(vm, a, 0)?; let k = dm!(vm).name(s.as_bytes()); let n = dm!(vm).create(k, 0); Ok(node(vm, n)) }),
    ("flip", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; Ok(dom::flip(vm, n)) }), ("unflip", 1, |vm, _, a| { let v = vm.a(a, 0); dom::unflip(vm, v)?; Ok(V::Undef) }), ("flaws", 2, |vm, _, a| { let n = node_or(vm, a, 0)?; let v = vm.a(a, 1); let used = vm.truthy(v); let p = pg!(vm); if used { p.dom.used.insert(n, ()); p.layout_dirty = true; } Ok(V::Num(crate::check::flaws(p, n) as f64)) }), ("nib", 3, |vm, _, a| { let n = node_or(vm, a, 0)?; let (x, y) = (vm.a(a, 1), vm.a(a, 2)); let set = if x == V::Undef { None } else { Some([vm.to_num(x)?, vm.to_num(y)?]) }; let c = pg!(vm).ctl(n); if let Some(l) = set { let n = c.value.encode_utf16().count() as f64; c.at = l.map(|v| v.max(0.).min(n) as u32); } let l = c.at.map(|v| V::Num(v as f64)).to_vec(); Ok(vm.array(l)) }), ("put", 4, |vm, _, a| { let n = node_or(vm, a, 0)?; let s = text(vm, a, 1)?; let (x, y) = (vm.a(a, 2), vm.a(a, 3)); let l = [vm.to_num(x)?, vm.to_num(y)?].map(|v| v.max(0.) as u32); pg!(vm).put(n, s, l); Ok(V::Undef) }), ("counts", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; Ok(V::Bool(crate::check::counts(&dr!(vm), n))) }), ("why", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let s = crate::check::why(pg!(vm), n); Ok(vm.new_str(&s)) }), ("nag", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; vm.d.req.push(Req::Nag(n)); Ok(V::Undef) }),
    ("tie", 1, |vm, _, a| { let on = vm.truthy(vm.a(a, 0)); vm.d.req.push(Req::Tie(on)); Ok(V::Undef) }), ("may", 0, |vm, _, _| { let p = pg!(vm); let (tab, g) = p.tag; let r = if p.kin.is_some() { None } else { crate::wire::link().and_then(|l| l.ask_of(tab, g, crate::wire::Out::May(()))) }; let s = r.map_or("denied".into(), |b| b.text()); vm.d.rings = s == "granted"; Ok(vm.new_str(&s)) }),
    ("note", 5, |vm, _, a| { let q = (int(vm, a, 0)? as u8, int(vm, a, 1)? as u32, text(vm, a, 2)?, text(vm, a, 3)?, text(vm, a, 4)?); vm.d.req.push(Req::Note(q)); Ok(V::Undef) }), ("room", 1, |vm, _, a| { let s = text(vm, a, 0)?; dom::say(vm, dom::Said::Room(s)); Ok(V::Undef) }), ("fills", 0, |vm, _, _| { let p = pg!(vm); Ok(V::Bool(p.kin.as_ref().is_none_or(|k| k.full) && p.csp_of(vm.d.doc).may("fullscreen", p.url_of(vm.d.doc)))) }), ("lets", 1, |vm, _, a| { let s = text(vm, a, 0)?; let p = pg!(vm); Ok(V::Bool(p.csp_of(vm.d.doc).may(&s, p.url_of(vm.d.doc)))) }), ("full", 1, |vm, _, a| { let v = vm.a(a, 0); let n = if v.nullish() { NONE } else { node_or(vm, a, 0)? }; vm.d.req.push(Req::Full(n)); Ok(V::Undef) }), ("filled", 0, |vm, _, _| { let n = pg!(vm).dom.full; Ok(if n == NONE { V::Null } else { dom::node(vm, n) }) }),
    ("top", 3, |vm, _, a| { let n = node_or(vm, a, 0)?; let (k, on) = (vm.a(a, 1), vm.a(a, 2)); let (k, on) = (vm.to_num(k)? as u8, vm.truthy(on)); pg!(vm).raise(n, k, on); Ok(V::Undef) }), ("tip", 0, |vm, _, _| { let t = pg!(vm).dom.tops.last().copied(); Ok(match t { Some((n, k)) => { let n = dom::node(vm, n); vm.array(vec![n, V::Num(k as f64)]) } None => V::Null }) }),
    ("scold", 2, |vm, _, a| { let n = node_or(vm, a, 0)?; let s: String = text(vm, a, 1)?.chars().take(2000).collect(); let p = pg!(vm); if s.is_empty() { p.scold.remove(&n); } else { p.scold.insert(n, s); } p.layout_dirty = true; Ok(V::Undef) }), ("give", 2, |vm, _, a| { let n = node_or(vm, a, 0)?; let v = vm.a(a, 1); let s = if v == V::Null { None } else { Some(vm.text(v)?) }; let p = pg!(vm); match s { Some(s) => p.ctl(n).value = s, None => { p.ctls.remove(&n); } } Ok(V::Undef) }),
    ("send", 2, |vm, _, a| { let (f, b) = (node_or(vm, a, 0)?, node_or(vm, a, 1)?); vm.d.req.push(Req::Send(f, b)); Ok(V::Undef) }), ("focus", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; pg!(vm).active = n; vm.d.req.push(Req::Focus(n)); Ok(V::Undef) }), ("grip", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; vm.d.req.push(Req::Grip(n)); Ok(V::Undef) }), ("focused", 0, |vm, _, _| { let n = pg!(vm).active; Ok(if n != NONE && dr!(vm).attached(n) { node(vm, n) } else { V::Null }) }),
    ("hear", 1, |vm, _, a| { let s = text(vm, a, 0)?; Ok(V::Bool(hear(vm, &s))) }), ("cross", 6, |vm, _, a| { let c = Cross { n: node_or(vm, a, 0)?, class: text(vm, a, 1)?, ty: text(vm, a, 2)?, json: text(vm, a, 3)?, rel: node_or(vm, a, 4)?, trusted: vm.truthy(vm.a(a, 5)) }; Ok(V::Bool(cross(vm, c))) }), ("pass", 1, |vm, _, a| { let n = int(vm, a, 0)?; vm.d.req.push(Req::Pass(n)); Ok(V::Undef) }),
    ("save", 4, |vm, _, a| { let (n, u, t) = (text(vm, a, 0)?, text(vm, a, 1)?, text(vm, a, 2)?); let v = vm.a(a, 3); if let Some(b) = super::base::as_bytes(vm, v).filter(|b| b.len() <= crate::wire::FIT) { vm.d.req.push(Req::Save(n, u, t, b)); } Ok(V::Undef) }),
    ("word", 3, |vm, _, a| { let k = int(vm, a, 0)?; let (s, w) = (text(vm, a, 1)?, text(vm, a, 2)?); vm.say(format!("Aviso de la web: {s}")); let Some(l) = crate::wire::link() else { return Ok(V::Null) }; let (tab, g) = pg!(vm).tag; let t = Instant::now(); let r = l.ask_of(tab, g, crate::wire::Out::Word((k as u8, s, w))); vm.stop_at += t.elapsed(); Ok(match r { Some(b) => { let s = b.text(); vm.new_str(&s) } None => V::Null }) }),
    ("mark", 2, |vm, _, a| { let n = node_or(vm, a, 0)?; let v = vm.a(a, 1); let more = vm.truthy(v); vm.d.req.push(Req::Mark(n, more)); Ok(V::Undef) }), ("print", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; vm.d.req.push(Req::Print(n)); Ok(V::Undef) }), ("copy", 1, |vm, _, a| { let s = text(vm, a, 0)?; let ok = pg!(vm).acted && !s.is_empty(); if ok { vm.d.req.push(Req::Copy(s)); } Ok(V::Bool(ok)) }),
    // El cursor y lo seleccionado, en sitios del documento. `step`: a dónde va el cursor (`Page::step`); `near`: el sitio más cercano a un punto de la ventana.
    ("sel", 0, |vm, _, _| { let Some((a, b)) = dr!(vm).picked() else { return Ok(V::Null) }; let l = vec![node(vm, a.0), V::Num(a.1 as f64), node(vm, b.0), V::Num(b.1 as f64)]; Ok(vm.array(l)) }),
    ("select", 4, |vm, _, a| { let (n, m) = (id(vm, vm.a(a, 0))?, id(vm, vm.a(a, 2))?); let (i, j) = (int(vm, a, 1)?.max(0) as u32, int(vm, a, 3)?.max(0) as u32); dom::laid(vm).select_at((n, i), (m, j)); Ok(V::Undef) }),
    ("step", 5, |vm, _, a| { let (h, n) = (id(vm, vm.a(a, 0))?, id(vm, vm.a(a, 2))?); let (how, i) = (int(vm, a, 1)?, int(vm, a, 3)?.max(0) as u32); let g = vm.a(a, 4); let g = vm.to_num(g)? as f32; let r = dom::laid(vm).step(h, how as u8, (n, i), g); Ok(match r { Some(((n, i), g)) => { let l = vec![node(vm, n), V::Num(i as f64), V::Num(g as f64)]; vm.array(l) } None => V::Null }) }),
    ("near", 3, |vm, _, a| { let h = id(vm, vm.a(a, 0))?; let (x, y) = (vm.a(a, 1), vm.a(a, 2)); let (x, y) = (vm.to_num(x)? as f32, vm.to_num(y)? as f32); let p = dom::laid(vm); let r = p.stop_near(h, x * p.env.s + p.scroll.0, y * p.env.s + p.scroll.1); Ok(match r { Some((n, i)) => { let l = vec![node(vm, n), V::Num(i as f64)]; vm.array(l) } None => V::Null }) }),
    ("rects", 4, |vm, _, a| { let (n, m) = (id(vm, vm.a(a, 0))?, id(vm, vm.a(a, 2))?); let (i, j) = (int(vm, a, 1)?.max(0) as u32, int(vm, a, 3)?.max(0) as u32); let p = dom::laid(vm); let (s, o) = (p.env.s, p.scroll); let l = p.rects((n, i), (m, j)); let l = l.into_iter().flat_map(|r| [(r[0] - o.0) / s, (r[1] - o.1) / s, r[2] / s, r[3] / s]).map(|v| V::Num(v as f64)).collect::<Vec<_>>(); Ok(vm.array(l)) }),
    ("see", 0, |vm, _, _| { vm.d.req.push(Req::See); Ok(V::Undef) }), ("pen", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; let h = if n == NONE { NONE } else { dr!(vm).writing(n) }; Ok(if h == NONE { V::Null } else { node(vm, h) }) }),
    ("picked", 0, |vm, _, _| { let s = dom::laid(vm).chosen(); Ok(vm.new_str(&s)) }), ("unpick", 0, |vm, _, _| { pg!(vm).unselect(); Ok(V::Undef) }), ("ends", 0, |vm, _, _| { let Some((a, b)) = pg!(vm).sides() else { return Ok(V::Null) }; let l = [node(vm, a), node(vm, b)]; Ok(vm.array(l.to_vec())) }),
    ("menu", 1, |vm, _, a| { let n = node_or(vm, a, 0)?; vm.d.req.push(Req::Menu(n)); Ok(V::Undef) }),
    ("act", 2, |vm, _, a| {
        let n = node_or(vm, a, 0)?; let d = &dr!(vm); let l = d.way(n).find(|&c| is!(d.n[c].tag, "a") && d.has(c, a!("href"))); if let Some(l) = l { let h = d.attr(l, a!("href")).trim_ascii(); if istarts(h, b"javascript:") { let src = net::unpct(&h[11..]); if vm.d.ext.is_some() || d.mute(l) || { let p = pg!(vm); !p.csp_of(p.dom.doc_of(l)).inline("handler", "", &src) } { return Ok(V::Undef); } let Some(r) = yard(vm, l)? else { return Ok(V::Undef) }; let was = vm.go_room(r); let url = pg!(vm).url_of(vm.d.doc).to_string(); match vm.compile_script(src, &url, 1, false) { Ok(f) => vm.push(Task::Call(f, V::Undef, vec![])), Err(e) => vm.uncaught(e) } vm.go_room(was); return Ok(V::Undef); } }
        let t = vm.truthy(vm.a(a, 1)); vm.d.req.push(Req::Act(n, t)); Ok(V::Undef) }),
];
/// Lo que se repite sin parar aunque nadie lo escuche: solo se avisa si alguien ha puesto un `onmousemove` o parecido.
pub const NOISY: [&str; 11] = ["mousemove", "mouseover", "mouseout", "mouseenter", "mouseleave", "pointermove", "pointerover", "pointerout", "pointerenter", "pointerleave", "scroll"];
/// Monta los objetos de la página y apunta sus scripts.
pub fn init(vm: &mut Vm) {
    let r = vm.native_top(|vm| -> R<()> {
        vm.init_nodes(); let g = vm.gl;
        for o in [vm.d.protos[&a!("#html")], vm.h.proto(vm.d.protos[&a!("#document")]).unwrap_or(g), g] { for t in NOISY { let n = format!("on{t}"); vm.defs(o, &[(&format!("get {n}"), 0, |_, _, _| Ok(V::Null)), (&format!("set {n}"), 1, |vm, this, a| { let (k, v) = (vm.magic, vm.a(a, 0)); let t = vm.h.ktext(k)[2..].to_string(); vm.d.out.types.insert(t); let o = this.obj().unwrap_or(vm.gl); vm.h.put(o, k, v, WEC); Ok(V::Undef) })]); } }
        vm.defs(g, &[("setTimeout", 1, |vm, this, a| timer(vm, this, a, false)), ("setInterval", 1, |vm, this, a| timer(vm, this, a, true)), ("clearTimeout", 1, untimer), ("clearInterval", 1, untimer), ("cancelAnimationFrame", 1, |vm, _, a| { let v = vm.a(a, 0); let n = vm.to_num(v)?; vm.d.raf.retain(|r| r.0 as f64 != n); Ok(V::Undef) }),
            ("requestAnimationFrame", 1, |vm, _, a| { let f = vm.a(a, 0); if !vm.callable(f) { return vm.te("Failed to execute 'requestAnimationFrame' on 'Window': parameter 1 is not of type 'Function'."); } if vm.d.raf.is_empty() { vm.d.frame_at = vm.d.frame_at.max(Instant::now()); } let id = vm.d.next_id(); vm.d.raf.push((id, f)); Ok(V::Num(id as f64)) })]);
        let n = vm.obj(); vm.root(V::Obj(n)); vm.defs(n, NATIVE); vm.defs(n, super::draw::NATIVE); vm.defs(n, super::webgl::NATIVE); vm.defs(n, super::crew::NATIVE); vm.defs(n, super::tune::NATIVE); vm.defs(n, super::wasm::NATIVE); vm.stop_at = Instant::now() + Duration::from_secs(5); vm.ticks = 3000; let f = vm.compile_script(include_bytes!("../datos/pagina.js").to_vec(), "about:nativo", 1, true)?; vm.root(f); let f = vm.call(f, V::Undef, &[])?; vm.root(f); vm.d.hooks = vm.call(f, V::Undef, &[V::Obj(n), V::Obj(g)])?; if !vm.d.world && vm.d.job.is_none() { vm.d.globe = vm.props_of(g); } Ok(())
    });
    if let Err(e) = r { let s = if e == V::Empty { vm.fatal.to_string() } else { vm.show(e) }; vm.say(format!("Fallo al preparar la página: {s}")); vm.kill(); return; }
    if vm.d.ext.is_some() { api(vm); } if vm.d.world || vm.d.job.is_some() { return; }
    // Solo en compilaciones de prueba (NAV_LAB al compilar): un guion de diagnóstico antes que los de la página.
    if option_env!("NAV_LAB").is_some() && let Some(b) = std::env::var_os("NAV_CHIVO").and_then(|f| std::fs::read(f).ok()) { vm.native_top(|vm| { if let Err(e) = vm.compile_script(b, "chivo", 1, false).and_then(|f| { vm.root(f); vm.call(f, V::Undef, &[]) }) { vm.uncaught(e); } }); }
    vm.native_top(|vm| { let p = pg!(vm); vm.d.framed |= p.dom.page().any(|n| is!(p.dom.n[n].tag, "iframe")); let l: Vec<Id> = p.dom.page().filter(|&n| is!(p.dom.n[n].tag, "iframe") && !p.nest.contains_key(&n) && p.awaits(n)).collect(); p.due.extend(l); let l: Vec<Id> = p.dom.page().filter(|&n| is!(p.dom.n[n].tag, "script")).collect(); for n in l { if let Err(e) = script(vm, n, true) { vm.uncaught(e); } } });
}
// ---------- varias máquinas en la misma página ----------
/// Ejecuta algo ahora mismo en otra máquina de la página, que mientras tanto se queda con ella. `None`: no está o tiene algo a medias.
pub fn visit<T>(vm: &mut Vm, who: u32, f: impl FnOnce(&mut Vm) -> T) -> Option<T> {
    let seat = pg!(vm).seat(who)?; if seat.as_ref().is_none_or(|v| v.dead || !v.fr.is_empty()) { return None; } let mut o = seat.take()?; let t = Instant::now(); let mut p = vm.d.pg.take()?; p.lent.push(std::mem::take(&mut vm.d.out)); o.d.pg = Some(p);
    (o.lim, o.stop_at, o.ticks) = (vm.lim, t + Duration::from_secs(1), 3000); let room = o.go_room(0); let r = catch_unwind(AssertUnwindSafe(|| o.native_top(f))); o.go_room(room); let mut p = o.d.pg.take()?; vm.d.out = p.lent.pop().unwrap_or_default(); p.settle(who, o, r.is_err()); vm.d.pg = Some(p); let e = t.elapsed(); vm.stop_at += e; vm.slice += e; r.ok()
}
/// Deja algo en el buzón de otra máquina.
fn post(vm: &mut Vm, who: u32, m: impl FnOnce() -> Mail) { let p = pg!(vm); if let Some(Some(v)) = p.seat(who) { v.d.out.mail.push(m()); } else if who == 0 { if let Some(o) = p.lent.first_mut() { o.mail.push(m()); } } }
fn hears_type(v: &Vm, p: &Page, ty: &str, on: &str) -> bool { v.wants(ty, on) || (!v.d.world && p.dom.knows(atom(on.as_bytes()))) }
/// ¿Le interesa a otra máquina de la página este tipo de evento?
fn hear(vm: &Vm, ty: &str) -> bool { let Some(p) = vm.d.pg.as_ref().filter(|p| !p.worlds.is_empty()) else { return false }; let on = format!("on{ty}"); !p.lent.is_empty() || p.vms().any(|(_, v)| hears_type(v, p, ty, &on)) }
/// Un evento de esta máquina ocurre también en las demás. Dice si nadie ha impedido lo que viene después.
fn cross(vm: &mut Vm, c: Cross) -> bool {
    let (mut ok, on) = (true, format!("on{}", c.ty)); let p = pg!(vm); let l: Vec<u32> = p.vms().filter(|(_, v)| hears_type(v, p, &c.ty, &on)).map(|x| x.0).collect(); for o in &mut p.lent { o.mail.push(Mail::Event(c.clone())); }
    for who in l { match visit(vm, who, |v| { let a = cross_args(v, &c); let h = v.d.hooks; match v.method(h, "cross", &a) { Ok(r) => v.truthy(r), Err(e) => { v.uncaught(e); true } } }) { Some(r) => ok &= r, None => post(vm, who, || Mail::Event(c.clone())) } } ok
}
/// Avisa de lo que han hecho las transiciones y las animaciones.
/// A un `<video>` o un `<audio>` le ha pasado algo.
pub fn av_news(vm: &mut Vm, n: Id, s: &str) { let a = vec![node(vm, n), vm.new_str(s)]; vm.hook("av", a); }
pub fn moved(vm: &mut Vm, l: Vec<crate::moves::News>) { for x in l { let on = !matches!(x.ty, "finish" | "cancel"); if !vm.d.moving && !(on && vm.hears(&[x.ty])) { continue; } let n = if on && x.n != NONE { node(vm, x.n) } else { V::Null }; let args = vec![V::Num(x.id as f64), n, V::Num(x.k as f64), vm.new_str(x.ty), vm.new_str(&x.name), V::Num(x.time)]; vm.hook("moved", args); } }
fn cross_args(vm: &mut Vm, c: &Cross) -> Vec<V> { vec![node(vm, c.n), vm.new_str(&c.class), vm.new_str(&c.ty), vm.new_str(&c.json), node(vm, c.rel), V::Bool(c.trusted)] }
fn read_mail(vm: &mut Vm) {
    let (mut l, was, mut words) = (vec![], vm.d.tasks.len(), vec![]); vm.d.owed = 0; let gone = |vm: &Vm, n: Id| n != NONE && dr!(vm).n[n].fl & html::FREE != 0;
    for m in std::mem::take(&mut vm.d.out.mail) { match m {
        Mail::Mut(m, who) => { if !vm.d.out.watch.is_empty() { let old = m.old.as_ref().map_or(V::Null, |s| vm.new_str(s)); l.push(dom::mutation(vm, m.ty, m.n, &m.add, &m.del, m.around, &m.attr, old, &who)); } continue; }
        Mail::Event(c) => if !gone(vm, c.n) && !gone(vm, c.rel) { told(vm, &mut l); let a = cross_args(vm, &c); vm.hook("cross", a); }, Mail::Script(n) => if !gone(vm, n) { if let Err(e) = script(vm, n, false) { vm.uncaught(e); } }, Mail::Word(who, s, l) => words.push((who, s, l))
    } } told(vm, &mut l); let n = was.min(vm.d.tasks.len()); vm.d.tasks.rotate_left(n); vm.d.near += vm.d.tasks.len() - n;   // pasó antes que lo que ya estaba en cola
    for (who, s, l) in words { if vm.room(s.len()).and_then(|_| vm.room_buf(l.iter().map(Vec::len).sum::<usize>())).is_err() { return vm.say("Un mensaje de un trabajador no cabe en la memoria.".into()); } let l: Vec<V> = l.iter().map(|b| base::bytes(vm, b)).collect(); let (s, l) = (vm.new_str(&s), vm.array(l)); vm.hook("word", vec![V::from(who as usize), s, l]); }   // en el orden en que llegaron
    fn told(vm: &mut Vm, l: &mut Vec<V>) { if !l.is_empty() { let a = vm.array(std::mem::take(l)); vm.hook("mut", vec![a]); } }
}
/// Scripts de una extensión para esta página.
pub fn inject(vm: &mut Vm, l: Vec<Inject>) {
    for (when, url, src) in l { let id = vm.d.next_id(); vm.h.bytes += src.len(); let how = match when { When::Start => How::Block, When::Idle if vm.d.world => How::Async, _ => How::Defer }; let s = Scr { id, n: V::Null, sri: String::new(), how, src: Some(charset::utf8(src)), url, line: 1, bad: false, module: None, put: false }; let at = if how == How::Block { vm.d.scripts.iter().take_while(|s| s.n == V::Null && s.how == How::Block).count() } else { vm.d.scripts.len() }; vm.d.scripts.insert(at, s); }
}

// ---------- extensiones ----------
/// Lo que solo ve `extension.js`: pedir algo al navegador y leer un archivo de la extensión.
const EXTRA: &[(&str, u8, Nf)] = &[
    ("ask", 2, |vm, _, a| { let (op, l) = (text(vm, a, 0)?, vm.a(a, 1)); let mut args = vec![]; for v in vm.list(l)? { args.push(vm.text(v)?); } let n = args.iter().map(String::len).sum::<usize>() + 200; if vm.d.asked + n > 32 << 20 { return vm.te("Too many requests at once, or too large."); } vm.d.asked += n; vm.h.bytes += n; let id = vm.d.next_id(); vm.d.req.push(Req::Ext(id, op, args)); Ok(V::Num(id as f64)) }),
    ("file", 1, |vm, _, a| { let s = text(vm, a, 0)?; let Some(b) = vm.d.ext.as_ref().and_then(|e| e.read(&s)) else { return Ok(V::Null) }; vm.room(b.len())?; let b = charset::utf8(b); Ok(V::Str(vm.h.bstr(&b))) }),
    ("include", 1, |vm, _, a| { let s = text(vm, a, 0)?; let p = pg!(vm); let u = p.link(s.as_bytes()); let mine = net::origin(&u) == net::origin(&p.url); let Some(b) = vm.d.ext.as_ref().filter(|_| mine).and_then(|e| e.read(&net::parse(u.as_bytes())?.path)) else { return dex(vm, "NetworkError", &format!("Failed to execute 'importScripts': The script at '{s}' failed to load.")) }; let f = vm.compile_script(charset::utf8(b), &u, 1, false)?; vm.root(f); let g = V::Obj(vm.gl); vm.call(f, g, &[]) }),
];
/// Monta `chrome` y `browser`. Solo en el JavaScript de una extensión: las páginas no lo tienen.
fn api(vm: &mut Vm) {
    let Some(e) = vm.d.ext.clone() else { return }; let world = vm.d.world;
    let r = vm.native_top(|vm| -> R<()> {
        let (n, i, g) = (vm.obj(), vm.obj(), V::Obj(vm.gl)); vm.root(V::Obj(n)); vm.root(V::Obj(i)); vm.defs(n, NATIVE); vm.defs(n, EXTRA);
        for (k, v) in [("host", &e.host), ("manifest", &e.manifest), ("lang", &e.lang)] { let (k, v) = (vm.h.atom(k), vm.new_str(v)); vm.field(i, k, v); } let l: Vec<V> = e.perms.iter().chain(e.extra.borrow().iter()).map(|p| vm.new_str(p)).collect(); let (k, l) = (vm.h.atom("perms"), vm.array(l)); vm.field(i, k, l); let k = vm.h.atom("page"); vm.field(i, k, V::Bool(!world));
        let f = vm.compile_script(include_bytes!("../datos/extension.js").to_vec(), "about:extension", 1, true)?; vm.root(f); let f = vm.call(f, V::Undef, &[])?; vm.root(f); let h = vm.d.hooks; vm.call(f, V::Undef, &[V::Obj(n), g, V::Obj(i), h])?; Ok(())
    });
    if let Err(e) = r { let s = if e == V::Empty { vm.fatal.to_string() } else { vm.show(e) }; vm.say(format!("Fallo al preparar la extensión: {s}")); vm.kill(); }
}
/// Hay que avisar a los observadores: se ha pintado, movido o cambiado de tamaño.
pub fn looked(vm: &mut Vm) { if vm.d.looks { vm.d.look = true; } }
/// Lo que cuentan los eventos de ratón: posición en píxeles de CSS y teclas pulsadas (1 control, 2 mayúsculas, 4 alt).
pub fn mouse(vm: &mut Vm, name: &str, n: Id, x: f32, y: f32, rest: &[f64]) { let s = vm.d.pg.as_ref().map_or(1., |p| p.env.s); let v = if n == NONE { V::Null } else { node(vm, n) }; let mut l = vec![v, V::Num((x / s) as f64), V::Num((y / s) as f64)]; l.extend(rest.iter().map(|&v| V::Num(v))); if name == "move" { vm.hook_last(name, l) } else { vm.hook(name, l) } }
/// La dirección ha cambiado sin cargar otra página.
pub fn pop(vm: &mut Vm, token: i32, from: &str) { let f = vm.new_str(from); vm.hook("pop", vec![V::from(token), f]); }
/// Avisa de algo que le pasa a un elemento, con textos y números detrás.
pub fn tell(vm: &mut Vm, hook: &str, n: Option<Id>, strs: &[&str], nums: &[f64]) { let mut l = vec![]; if let Some(n) = n { l.push(if n == NONE { V::Null } else { node(vm, n) }); } for s in strs { l.push(vm.new_str(s)); } l.extend(nums.iter().map(|&v| V::Num(v))); vm.hook(hook, l); }
