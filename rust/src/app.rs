//! Pestañas, navegación, formularios e interfaz. No llama a la ventana: deja órdenes en `cmds` y cada sistema las ejecuta.
use crate::say::say as loc;
use crate::adblock::{Adblock, LISTS};
use crate::css::{Env, media_matches};
use crate::ext::{Exts, Extension, Script, When};
use crate::html::{DOC, FREE};
use crate::js::web::{self, Get, Req};
use crate::js::Vm;
use crate::layout::Ty;
use crate::net::{self, Kind, Net, Request, Response};
use crate::charset::{self, UTF8};
use crate::page::{Load, Page, img_src};
use crate::paint::{Canvas, Font, font, font_at, font_family, paint_page};
use crate::util::*;
use crate::wire::{self, In, Inject, Out, Pack, Veil, Trip, link};
use crate::{a, each, is, plat, sw};
mod bar;
mod bell;
mod bring;
mod ext_api;
mod ext_net;
mod ext_ui;
mod find;
mod full;
mod hint;
mod pick;
mod keys;
mod kids;
mod marks;
mod news;
mod past;
mod pdf;
mod phone; pub mod hands;
mod prefs;
mod print;
mod saves;
mod split;
mod talk;
#[cfg(test)] mod split_tests;
#[cfg(test)] mod webs_tests;
#[cfg(test)] mod ext_tests;
#[cfg(all(test, windows))]
mod ataques;
#[cfg(all(test, windows))]
mod fields_tests;
use crate::ext::MY_ID;
use ext_api::BACK;
use ext_ui::POP;
use split::{Away, Split};
pub use split::Nest;
pub use keys::Typed;
pub use saves::Filed;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const C_BG: u32 = 0xFF1B_1C1F; const C_TAB: u32 = 0xFF2C_2E33; const C_TXT: u32 = 0xFFE6_E6E6; const C_DIM: u32 = 0xFF9A_9DA3; const C_OFF: u32 = 0xFF5A_5D63; const C_ON: u32 = 0xFF6E_A8FE; const C_BAD: u32 = 0xFFFF_8A80;
const HOME: &str = "about:inicio";
/// Tiempo detrás de otra hasta que una pestaña suelta su página.
const NAP: Duration = Duration::from_secs(600);

pub struct EditBox { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub text: String, pub multi: bool, pub password: bool, pub max: u32, pub lock: bool, pub cue: (u32, String), pub font: Rc<Font>, pub fg: u32, pub bg: u32, pub login: u8 }
fn when(d: &crate::html::Dom, n: Id) -> Option<crate::dates::Kind> { if is!(d.n[n].tag, "input") { crate::dates::kind(atom(d.attr(n, a!("type")))) } else { None } }
/// Lo que la aplicación pide al sistema.
pub enum Cmd {
    /// Repintar la página, ahora mismo la página, o la barra.
    View, ViewNow, Chrome, /** repintar solo esas filas de la página */ Rows(i32, i32), /** cambiar de sitio lo de la barra */ Bar,
    Title(String), Addr(String), FocusAddr, FocusView, FocusEdit,
    /// Alto de la página, de la ventana, y posición.
    Scroll(i32, i32, i32),
    /** abrir el cuadro de texto, moverlo o cambiar lo escrito */ Edit(Option<Box<EditBox>>), Place(i32, i32), /** el cursor de escribir en la propia página: x, y y alto */ Caret(Option<(i32, i32, i32)>), /** lo mismo que Ctrl y esa letra (X, C, V o A) donde se está escribiendo */ Hand(char), Retype(String, (u32, u32)), /** al portapapeles; una contraseña, sin dejar rastro en su historial */ Copy(String), CopySecret(String), /** forma del puntero, si está sobre la página */ Shape(Cursor), Menu { items: Vec<Item>, x: i32, y: i32 }, /** que la ventana ocupe toda la pantalla, o vuelva a como estaba; y si es para una web, que no quiere su barra de desplazamiento */ Full(bool, bool), /** esconder el ratón y contar solo cuánto se mueve, o dejar de hacerlo */ Tie(bool), /** avisar en la barra del sistema si la ventana está detrás */ Flash, Quit,
}
/// Línea de un menú. Las que van detrás con más `depth` son su submenú; `on`, con marca; `off`, no se puede elegir; `sep`, una raya.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Item { pub text: String, pub depth: usize, pub on: bool, pub off: bool, pub sep: bool }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cursor { Auto, Arrow, Hand, Text, Gone, Cross, Move, No, Wait, Busy, Help, Wide, Tall, Rise, Fall }
/// Las que puede pedir una web.
pub const CURSORS: [(Cursor, &str); 14] = [(Cursor::Arrow, "default"), (Cursor::Hand, "pointer grab"), (Cursor::Text, "text vertical-text"), (Cursor::Gone, "none"), (Cursor::Cross, "crosshair cell zoom-in zoom-out"), (Cursor::Move, "move all-scroll grabbing"), (Cursor::No, "not-allowed no-drop"), (Cursor::Wait, "wait"), (Cursor::Busy, "progress"), (Cursor::Help, "help"), (Cursor::Wide, "ew-resize col-resize e-resize w-resize"), (Cursor::Tall, "ns-resize row-resize n-resize s-resize"), (Cursor::Rise, "nesw-resize ne-resize sw-resize"), (Cursor::Fall, "nwse-resize nw-resize se-resize")];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key { Up, Down, Left, Right, PageUp, PageDown, Home, End, Space, Back, Tab, F3, F4, F5, F6, F11, F12, Plus, Minus, Enter, Esc, Del, Shift, Ctrl, Char(char), /** un signo (el 0: un acento que aún espera su letra) y su tecla */ Sign(char, u8) }
#[derive(Clone, Copy, Default, Debug)]
pub struct Mods { pub ctrl: bool, pub alt: bool, pub shift: bool }

/// Nombre de cada tecla en JavaScript y su número.
const KEYS: [(Key, &str, i32); 21] = [(Key::Plus, "+", 187), (Key::Minus, "-", 189), (Key::F3, "F3", 114), (Key::F4, "F4", 115), (Key::F5, "F5", 116), (Key::F6, "F6", 117), (Key::Up, "ArrowUp", 38), (Key::Down, "ArrowDown", 40), (Key::Left, "ArrowLeft", 37), (Key::Right, "ArrowRight", 39), (Key::PageUp, "PageUp", 33), (Key::PageDown, "PageDown", 34), (Key::Home, "Home", 36), (Key::End, "End", 35), (Key::Back, "Backspace", 8), (Key::Tab, "Tab", 9), (Key::Enter, "Enter", 13), (Key::Esc, "Escape", 27), (Key::Del, "Delete", 46), (Key::Shift, "Shift", 16), (Key::Ctrl, "Control", 17)];
/// Una página del historial: `doc` es el documento al que pertenece (varias pueden ser el mismo) y `token`, su estado de `history`.
#[derive(Default)]
struct Entry { url: String, sy: f32, doc: u32, token: i32 }
#[derive(Default)]
pub struct Tab { id: u32, pub url: String, pub page: Option<Box<Page>>, next: Option<Box<Page>>, gen_: u32, page_gen: u32, next_gen: u32, css: i32, hist: Vec<Entry>, pos: usize, pub sx: f32, pub sy: f32, loading: bool, /** hasta cuándo se espera por el CSS */ due: Option<Instant>, title: String,
    /// Desde cuándo está detrás, si se ha soltado su página, si vino de enviar un formulario, y a qué altura volver mientras acaba de cargar.
    left: Option<Instant>, pub nap: bool, /** el icono de su web */ pub(crate) icon: Option<Vec<u32>>, posted: bool, keep: Option<(f32, Instant)>, /** extensiones a las que la persona ha dejado tocar esta web al usarlas aquí */ lent: Vec<(String, String)>, /** lo que está cargando lo ha pedido la propia página */ led: bool, /** en qué sitio ha hecho algo la persona: allí los vídeos ya pueden sonar solos */ hand: String, /** lo último ha llegado de este equipo o de la red de casa */ near: bool, /** lo que está cargando lo ha pedido la persona: si es un archivo, se guarda sin preguntar */ want: bool,
    /// Si su web vive en otro proceso: la que se ve, la que está cargando y la que se dejó de cargar.
    away: Option<Away>, coming: Option<Away>, stale: Option<Away> }
impl Tab {
    fn name(&self) -> &str { let s = self.page.as_ref().map_or(&self.title, |p| &p.title); if s.is_empty() { self.shown() } else { s } }
    /// La dirección que se enseña. Si es la página la que quiere ir a otra, sigue siendo la suya hasta que la otra llegue: no puede hacerse pasar por ella.
    fn shown(&self) -> &str { match self.here() { Some(u) if self.led && self.page_gen != self.gen_ => u, _ => &self.url } }
    /// La dirección de la página que hay, viva donde viva.
    fn here(&self) -> Option<&str> { self.page.as_ref().map(|p| &p.url[..]).or(self.away.as_ref().map(|a| &a.url[..])) }
    /// Lo que guarda ese enlace, si es para eso (`download`) y es de la propia página; lo que ha hecho ella (`blob:`) no se puede ver de otra forma.
    fn saves(p: &Page, a: Id) -> Option<String> { let h = p.dom.attr(a, a!("href")).trim_ascii(); if istarts(h, b"blob:") { return Some(h.text()); } if !p.dom.has(a, a!("download")) { return None; } if istarts(h, b"data:") { return Some(h.text()); } let u = p.link_of(a, h); (web(&u) && net::origin(&u) == net::origin(&p.url)).then_some(u) }
    /// Página nueva en el historial: lo que hubiera por delante se pierde.
    fn record(&mut self, e: Entry) { if !self.hist.is_empty() { self.hist.truncate(self.pos + 1); } self.hist.push(e); if self.hist.len() > 100 { self.hist.remove(0); } self.pos = self.hist.len() - 1; }
}
/// Lo que decide si algo se descarga. El escudo apagado en una web apaga allí también las extensiones que bloquean.
#[derive(Default)]
struct Guard { exts: Exts, adb: Adblock, job: Option<JoinHandle<Adblock>>, dir: PathBuf, asked: bool, /** en el proceso de una web, lo que ya ha dicho la ventana */ known: RefCell<HashMap<(bool, u8, String), bool>> }
impl Guard {
    /// Las listas se cargan en otro hilo cuando la ventana ya se ve; la primera página espera a que estén.
    fn start(&mut self) { if !self.asked { self.asked = true; let (l, d) = (self.dir.join("listas"), self.dir.join("datos")); self.job = Some(std::thread::spawn(move || Adblock::load(&l, &d))); } }
    fn ready(&mut self) { self.start(); if let Some(j) = self.job.take() { self.adb = j.join().unwrap_or_default(); } }
    fn blocked(&self, url: &str, host: &str, filter: bool, k: Kind) -> bool {
        if !url.starts_with("http") { return false; } if link().is_some() { self.learn(filter, [(url.into(), k)]); return self.known.borrow().get(&(filter, k as u8, url.into())) != Some(&false); }
        let Some(u) = net::parse(url.as_bytes()) else { return false }; !self.adb.is_off(host) && (self.exts.blocked(url, &u, host, k) || (filter && self.adb.blocked(url, &u, host, k)))
    }
    /// En el proceso de una web, qué está bloqueado lo sabe la ventana: se le pregunta de una vez por todo lo que falte.
    fn learn(&self, filter: bool, l: impl IntoIterator<Item = (String, Kind)>) {
        let Some(w) = link() else { return }; let mut m = self.known.borrow_mut(); let l: Vec<(String, Kind)> = l.into_iter().filter(|(u, k)| u.starts_with("http") && !m.contains_key(&(filter, *k as u8, u.clone()))).collect(); if l.is_empty() { return; } if m.len() > 5000 { m.clear(); }
        let r = w.ask(Out::Blocked((filter, l.clone()))).unwrap_or_default(); for (i, (u, k)) in l.into_iter().enumerate() { m.insert((filter, k as u8, u), r.get(i) != Some(&0)); }
    }
}
pub struct App {
    fresh: news::Fresh, pub tabs: Vec<Tab>, pub cur: usize, pub cmds: Vec<Cmd>, pub net: Net, guard: Guard, prefs: prefs::Prefs, bar: bar::Bar, talks: talk::Talk, next_id: u32, dpi: f32, zoom: f32, win_w: i32, vw: i32, vh: i32,
    hover: String, hint: hint::Hint, full_: full::Full, pick: Option<pick::Pick>, /** la pulsación ha sido en un recuadro que ya no está: soltar no hace nada */ ate: bool, hands: hands::Hands, /** lo seleccionado en el cuadro de escribir */ nib: (u32, u32), edit: Option<Id>, menu: Option<(u32, u32, Id)>, strip: Option<Canvas>, chrome: Option<Canvas>, headless: bool, blocked: usize, updating: usize, note: String,
    /// Consola que se enseña, última acción de la persona, cuándo se puede volver a pintar por un cambio de un script, y si ya se ha pedido.
    console: Vec<String>, /** lo que se acaba de hacer en una página propia, y el favorito que se está cambiando */ told: String, edit_star: String, acted: Option<Instant>, /** cuántas veces ha hecho algo */ acts: u64, printing: Option<print::Printing>, /** cuándo ha pedido la consola de una web */ peek: Option<Instant>, paint_at: Instant, asked: bool, /** hay que pintarlo todo o, si no, solo esa franja de la ventana, porque ha cambiado algo que se mueve */ full: bool, part: Option<[f32; 2]>, /** captura sin ventana: no se espera a lo que no acaba nunca */ once: bool, hidden: bool, /** dónde está el ratón, y dónde se ha movido con la página a medio cambiar */ mouse: Option<(i32, i32)>, late: Option<(i32, i32)>, /** el botón de la izquierda está apretado */ held: bool, /** el deslizador que lleva cogido el ratón: pestaña, página, cuál y a cuánto del centro del tirador */ grip: Option<(u32, u32, Id, f32)>, /** la barra de dentro de la página que se está arrastrando, y por dónde se ha cogido */ rail: Option<(u32, u32, Id, f32)>, /** y el texto que está seleccionando */ pull: marks::Pull, /** la barra de buscar, lo último que se buscó, y cuántas hay */ find: Option<find::Find>, sought: String, pub found: (u32, u32), /** historial, favoritos y sugerencias, y dónde está el ratón en la ventana */ log: past::Log, keys: keys::Keys, spot: Option<(i32, i32)>, /** cuándo recoger lo que sobra tras una carga */ tidy: Option<Instant>, pub nap: Duration, /** lo que guarda cada sitio mientras el navegador está abierto, y quien lo lleva al disco */ stores: HashMap<String, Rc<RefCell<crate::js::dom::Store>>>, kept: Option<crate::kept::Kept>, saves: saves::Saves, cursor: Cursor, typed: String, edit_was: String, edit_at: (i32, i32), /** el cursor de escribir en la propia página, de qué página es, y qué selección se le ha contado ya */ caret: Option<(i32, i32, i32)>, caret_by: Option<(u32, u32)>, stirred: (u32, u32), pub hub: ext_api::Hub, /** pestaña de delante, tamaño y ampliación que vuelven al dejar de trabajar con la ventanita de una extensión */ under: Option<(usize, i32, i32, f32)>, /** la página que pide la navegación que viene, y si viene de internet; vacía si es la persona */ asker: (String, bool), /** se avisa en la barra de que la web va sin cifrar */ seal: u8, /** las webs que viven en otros procesos, o la ventana, si este es uno de ellos */ split: Split,
}

const PAGE_CSS: &str = "<style>body{font:15px/1.5 system-ui;color:#222;background:#f6f7f9;margin:0}:root{color-scheme:light dark}main{max-width:640px;margin:12vh auto;padding:0 24px}h1{font-size:26px;font-weight:600;margin:0 0 16px}form{display:flex;gap:8px}.f{display:block}.f label{display:block;margin:12px 0}.f input,.f select{display:block;width:100%;box-sizing:border-box;font:15px system-ui;padding:8px 12px;margin-top:4px;border:1px solid #c5c9d0;border-radius:8px}h2{font-size:18px;margin:32px 0 8px}summary{cursor:pointer;padding:10px 0}input[name=q]{flex:1;font:16px system-ui;padding:10px 14px;border:1px solid #c5c9d0;border-radius:8px}button{font:15px system-ui;padding:10px 18px;border-radius:8px;background:#0b57d0;color:#fff;border:0}.e{background:#fff;border:1px solid #dcdfe4;border-radius:10px;padding:14px 18px;margin:12px 0;display:flex;gap:16px;align-items:center}.e div{flex:1}.g{color:#666;font-size:13px}a{color:#0b57d0}@media(prefers-color-scheme:dark){body{color:#e6e6e6;background:#1b1c1f}.e{background:#26282c;border-color:#3a3d43}.g{color:#9a9da3}a{color:#8ab4f8}input,select,.f input,.f select,input[name=q]{background:#26282c;color:#e6e6e6;border-color:#4a4d55}}</style>";
fn doc(title: &str, body: &str) -> Vec<u8> { crate::say::page(format!("<!doctype html><title>{title}</title>{PAGE_CSS}<main>{body}</main>")).into_bytes() }
/// Aviso de que una web no tiene conexión cifrada, y lo que hay que pulsar para verla igualmente: `about:sin-cifrar?dirección`.
const CLEAR: &str = "about:sin-cifrar"; /** lo mismo, cuando una web de internet lleva a la persona a su red de casa o a este equipo */ const INWARD: &str = "about:red-de-casa";
fn error_page(url: &str, msg: &str) -> Vec<u8> { doc("No se puede abrir", &format!("<h1>No se puede abrir la página</h1><p>{}</p><p class=g>{}</p>", escape_html(msg), escape_html(url))) }
fn enc(s: &str) -> String { let mut r = String::new(); for c in s.bytes() { if c.is_ascii_alphanumeric() || b"-_.*".contains(&c) { r.push(c as char); } else if c == b' ' { r.push('+'); } else { r += &format!("%{c:02X}"); } } r }
fn bits(m: Mods) -> f64 { (m.ctrl as u8 | (m.shift as u8) << 1 | (m.alt as u8) << 2) as f64 }
fn scheme(u: &str) -> &str { u.split(':').next().unwrap_or("") }
pub fn web(u: &str) -> bool { matches!(scheme(u), "http" | "https") }
/// ¿Es del mismo sitio que quien la abre, sin ser una web? Un archivo abre archivos, y una extensión, sus páginas.
fn same_house(u: &str, page: &str) -> bool { scheme(u) == scheme(page) && (scheme(u) == "file" || (scheme(u) == net::EXT && net::origin(u) == net::origin(page))) }
/// ¿Es un documento que se enseña tal cual, o un texto?
fn legible(ctype: &str) -> bool { crate::save::shown(ctype) && (!ctype.starts_with("image/") || crate::html::xmlish(ctype.split(';').next().unwrap_or("").trim())) && !crate::save::pdf(ctype) }
/// Uno de esos, en HTML y en UTF-8, y en qué estaba escrito. `up`: en qué lo está la página que lo contiene.
fn plain(body: Vec<u8>, ctype: &str, up: Option<charset::Charset>) -> (Vec<u8>, charset::Charset, String) {
    let short = ctype.split(';').next().unwrap_or("").trim().to_ascii_lowercase(); if matches!(&*short, "" | "text/html") { let cs = charset::of_page(&body, ctype, up); return (charset::to_utf8(body, "", cs), cs, "text/html".into()); }
    if crate::html::xmlish(&short) { let cs = charset::of_xml(&body, ctype); return (charset::to_utf8(body, "", cs), cs, short); } let cs = charset::of_text(&body, ctype); (as_text(&cs.text(&body)), cs, short)
}
/// Una página que enseña un texto tal cual.
pub fn as_text(s: &str) -> Vec<u8> { format!("<pre style='white-space:pre-wrap;font-size:13px'>{}</pre>", escape_html(s)).into_bytes() }
fn bare(u: &str) -> &str { u.split('#').next().unwrap_or("") }
/// En páginas seguras, lo que venga por http se pide por https.
pub(crate) fn upgrade(page: &str, url: String) -> String { if page.starts_with("https:") && (url.starts_with("http:") || url.starts_with("ws:")) { url.replacen(':', "s:", 1) } else { url } }

impl App {
    /// Sin carpeta es el proceso de una web: lo que tenga que saber se lo dice la ventana, y del disco no lee nada, tampoco lo que haya donde se ha arrancado.
    pub fn new(dir: &Path, headless: bool) -> App {
        let prefs = if dir.as_os_str().is_empty() { Default::default() } else { prefs::Prefs::load(dir) }; App { keys: Default::default(), fresh: Default::default(), hands: Default::default(), tabs: vec![], cur: 0, cmds: vec![], net: Net::new(), guard: Guard { exts: if dir.as_os_str().is_empty() { Exts::default() } else { Exts::load(&dir.join("extensiones")) }, dir: dir.into(), ..Default::default() }, next_id: 1, dpi: 1., zoom: prefs.zoom(), prefs, bar: Default::default(), hint: Default::default(), full_: full::Full::default(), pick: None, ate: false, nib: (0, 0), talks: Default::default(), win_w: 1280, vw: 1280, vh: 900, hover: String::new(), edit: None, menu: None, strip: None, chrome: None, headless, blocked: 0, updating: 0, note: String::new(), console: vec![], told: String::new(), edit_star: String::new(), acted: None, peek: None, acts: 0, printing: None, paint_at: Instant::now(), asked: false, full: true, part: None, once: false, hidden: false, mouse: None, late: None, held: false, grip: None, rail: None, pull: Default::default(), find: None, sought: String::new(), found: (0, 0), log: Default::default(), spot: None, tidy: None, nap: std::env::var("NAV_DORMIR").ok().and_then(|v| v.parse().ok()).map_or(NAP, Duration::from_secs_f32), stores: Default::default(), kept: None, saves: Default::default(), cursor: Cursor::Arrow, typed: String::new(), edit_was: String::new(), edit_at: (0, 0), caret: None, caret_by: None, stirred: (0, 0), hub: Default::default(), under: None, asker: Default::default(), seal: 0, split: Split::default() }.watching()
    }
    /// Si hay extensiones que vigilan la red, ninguna petición sale antes de que hayan arrancado.
    fn watching(self) -> App { if !self.headless && self.guard.exts.list.iter().any(|e| e.on && e.has("webRequest")) { self.net.watch(u32::MAX); } self }
    /// Lo que se deja para cuando la ventana ya se ve.
    pub fn warm(&mut self) { self.guard.start(); self.ext_start(); self.news_start(); }
    fn t(&mut self) -> &mut Tab { &mut self.tabs[self.cur] }
    fn cmd(&mut self, mut c: Cmd) {
        if self.under.is_some() { let (dx, dy) = self.pop_off(); match &mut c { Cmd::Title(_) | Cmd::Addr(_) | Cmd::FocusAddr | Cmd::Scroll(..) => return, Cmd::Edit(Some(e)) => { e.x += dx; e.y += dy; } Cmd::Place(x, y) | Cmd::Menu { x, y, .. } => { *x += dx; *y += dy; } _ => {} } }   // la ventanita no tiene nada de eso, y está en otro sitio
        if matches!(c, Cmd::View | Cmd::ViewNow) { self.full = true; self.part = None; } if !self.headless { self.cmds.push(c); }
    }
    fn p(&self, v: f32) -> i32 { round(v * self.dpi) }
    fn tab_h(&self) -> i32 { if self.phone() { 0 } else { self.p(36.) } }
    pub fn chrome_h(&self) -> i32 { if self.whole() { 0 } else if self.phone() { self.p(phone::ROW) } else { self.p(78.) + self.stars_h() } }
    fn env(&self) -> Env { Env { s: self.dpi * self.zoom, vw: self.vw as f32, vh: self.vh as f32, rem: 0., paper: false, cq: [0.; 2] } }

    // ---------- páginas propias ----------
    fn internal(&mut self, url: &str) -> Vec<u8> {
        if url.starts_with("about:extensiones") {
            let mut h = format!("<h1>Extensiones</h1>{}", self.say_told()); let l = &self.guard.exts.list; if bring::BY_FILE { h += "<p>Elige el archivo .zip o .crx de una extensión para añadirla.</p><p><a href=\"about:extensiones?traer\">Elegir el archivo</a></p>"; } else if l.is_empty() { h += &format!("<p>No hay ninguna. Copia una carpeta con su <code>manifest.json</code> en <code>{}</code>.</p>", escape_html(&self.guard.dir.join("extensiones").display().to_string())); }
            for e in l {
                let mut what = [(e.nrules, "regla de red", "reglas de red"), (e.ncss, "estilo", "estilos"), (e.scripts.len(), "guion para páginas", "guiones para páginas")].iter().filter(|x| x.0 > 0).map(|x| format!("{} {}", x.0, loc(if x.0 == 1 { x.1 } else { x.2 }))).collect::<Vec<_>>().join(", "); if !what.is_empty() { what.push('.'); } let state = self.ext_state(e); if !state.is_empty() { what += &format!(" {}", loc(state)); } if e.changed { what += &format!(" <b>{}</b>", loc("Ha cambiado desde que la activaste: mírala antes de volver a activarla.")); }
                let mut on: Vec<&str> = e.hosts.iter().map(|h| &h[..]).chain(e.places()).collect(); on.sort_unstable(); on.dedup(); if !on.is_empty() { what += " "; what += &loc(&format!("Puede ver y cambiar: {}.", if on.iter().any(|h| matches!(*h, "<all_urls>" | "*://*/*" | "https://*/*" | "http://*/*")) { "todas las webs".into() } else { escape_html(&on.join(", ")) })); } if !e.perms.is_empty() { what += " "; what += &loc(&format!("Permisos: {}.", escape_html(&e.perms.join(", ")))); } let x = e.extra.borrow(); if !x.is_empty() { what += " "; what += &loc(&format!("Le has dado además: {}.", escape_html(&x.join(", ")))); }
                let links: String = [(&e.popup, "Abrir"), (&e.options, "Opciones")].iter().filter(|x| e.on && !x.0.is_empty()).map(|x| format!("<a href=\"{}\">{}</a>", escape_html(&e.url(x.0)), x.1)).collect(); h += &format!("<div class=e><div><b>{}</b> <span class=g>{}</span><br><span class=g>{}</span><br><span class=g>{}</span></div>{}{}<a href=\"about:extensiones?{}\">{}</a></div>", escape_html(&e.name), escape_html(&e.version), escape_html(&e.desc), what, links, if bring::BY_FILE { format!("<a href=\"about:extensiones?quitar={}\">Quitar</a>", escape_html(&e.id)) } else { String::new() }, escape_html(&e.id), if e.on { "Desactivar" } else { "Activar" });
            }
            return doc("Extensiones", &(h + "<p class=g><a href=\"about:bloqueador\">Bloqueador de anuncios</a> · <a href=\"about:datos\">Sesiones y datos guardados</a> · <a href=\"about:claves\">Contraseñas</a> · <a href=\"about:descargas\">Descargas</a></p>"));
        }
        if url.starts_with("about:bloqueador") {
            self.guard.ready(); let b = &self.guard.adb; let mut h = format!("<h1>Bloqueador de anuncios</h1><div class=e><div><b>{} reglas</b><br><span class=g>EasyList y EasyList Spanish, versiones {}</span></div>{}</div>", b.total, escape_html(&b.versions.join(", ")), if self.updating > 0 { "<span class=g>Actualizando...</span>" } else { "<a href=\"about:bloqueador?actualizar\">Actualizar listas</a>" });
            if !self.note.is_empty() { h += &format!("<p>{}</p>", escape_html(&self.note)); } if b.total == 0 { h += "<p>No se encuentran las listas: deberían estar en la carpeta <code>listas</code>, junto al navegador.</p>"; }
            h += &format!("<p>Peticiones bloqueadas en esta sesión: {}</p>", self.blocked); if !b.sites_off().is_empty() { h += "<h2>Desactivado en</h2>"; } for s in b.sites_off() { let s = escape_html(s); h += &format!("<div class=e><div>{s}</div><a href=\"about:bloqueador?sitio={s}\">Volver a activar</a></div>"); }
            return doc("Bloqueador de anuncios", &(h + if self.phone() { "<p class=g>En el menú, «Bloquear anuncios aquí» lo desactiva o activa solo en la web que estés viendo.</p>" } else { "<p class=g>El escudo de la barra lo desactiva o activa solo en la web que estés viendo.</p>" }));
        }
        if url.starts_with("about:descargas") { return self.saves_doc(); } if url == "about:historial" { return self.past_doc(); } if url == "about:favoritos" { return self.stars_doc(); } if url == "about:claves" { return self.keys_doc(); } if url == "about:ajustes" { return self.prefs_doc(); }
        if url.starts_with("about:datos") {
            let n = self.jar().l.len(); let h = match &self.kept {
                Some(k) => { let (s, b) = k.size(); format!("<p>Las sesiones que abres siguen abiertas la próxima vez. Se guardan en este equipo, cifradas, y solo tu cuenta de Windows puede leerlas.</p><div class=e><div><b>{n} cookies</b><br><span class=g>y lo que {}: {:.1} MB</span></div><a href=\"about:datos?borrar\">Cerrar todas las sesiones y borrarlo todo</a></div>", if s == 1 { "ha guardado 1 sitio".into() } else { format!("han guardado {s} sitios") }, b as f64 / 1e6) }
                None => format!("<p>Ahora mismo no se guarda nada en el disco: al cerrar el navegador se cierran las sesiones.</p><div class=e><div><b>{n} cookies</b></div><a href=\"about:datos?borrar\">Cerrar todas las sesiones</a></div>") };
            return doc("Sesiones y datos guardados", &format!("<h1>Sesiones y datos guardados</h1>{h}<p class=g>Las contraseñas van aparte: aquí no se borran. <a href=\"about:claves\">Contraseñas</a></p>"));
        }
        if url == "about:consola" { let mut h = String::from("<h1>Consola</h1>"); if self.console.is_empty() { h += "<p>La página no ha escrito nada.</p>"; } for l in &self.console { h += &format!("<pre class=e style=\"display:block;white-space:pre-wrap;margin:4px 0;font-size:13px\">{}</pre>", escape_html(l)); } return doc("Consola", &h); }
        self.home_doc()
    }
    fn clear_page(&self, url: &str, why: &str) -> Vec<u8> {
        let h = net::host(url); let end = if self.net.strict(&h) { "<p>Este sitio ha pedido que nunca se abra sin cifrar, así que puede que alguien esté interfiriendo en tu conexión. Prueba más tarde o desde otra red.</p>".to_string() } else { format!("<p>Si solo vas a leer y te fías, puedes continuar. No escribas contraseñas ni datos personales.</p><p><a href=\"{CLEAR}?{}\">Continuar sin cifrar</a></p>", escape_html(url)) };
        doc("Conexión sin cifrar", &format!("<h1>{} no ofrece una conexión segura</h1><p>Cualquiera que esté en medio, como quien controle el wifi, podría ver lo que haces en esta web o cambiarla.</p>{end}<p class=g>{}</p>", escape_html(&h), escape_html(why)))
    }
    fn inward_page(&self, url: &str) -> Vec<u8> {
        doc("Red de casa", &format!("<h1>{} está en tu red</h1><p>Es un equipo de tu red o este mismo: el router, una impresora, un programa abierto… Quien te manda allí es una web de internet.</p><p>Si no lo esperabas, no sigas: con solo abrir la dirección podría cambiarte algo.</p><p><a href=\"{INWARD}?{}\">Continuar</a></p><p class=g>{}</p>", escape_html(&net::host(url)), escape_html(url), escape_html(url)))
    }
    fn update_lists(&mut self) { if self.updating > 0 { return; } self.note.clear(); for (i, (_, url)) in LISTS.iter().enumerate() { self.updating += 1; self.net.fetch(Request { url: url.to_string(), kind: Kind::List, idx: i, ..Default::default() }); } }
    fn list_done(&mut self, r: Response) {
        self.updating -= 1; if r.status != 200 || !self.guard.adb.save(r.req.idx, &r.body) { self.note = "No se ha podido actualizar alguna de las listas; se sigue usando la anterior.".into(); }
        if self.updating > 0 { return; } self.guard.adb = Adblock::load(&self.guard.dir.join("listas"), &self.guard.dir.join("datos")); if self.note.is_empty() { self.note = "Listas actualizadas.".into(); }
        for i in 0..self.tabs.len() { if self.tabs[i].url == "about:bloqueador" { self.navigate(i, "about:bloqueador", vec![], false); } }
    }

    // ---------- carga ----------
    /// Los caracteres que no se ven, o que dan la vuelta al texto, salen con su número.
    fn addr_all(&self) -> String {
        let u: String = self.tabs.get(self.cur).map_or("", |t| t.shown()).chars().map(|c| if c.is_control() || matches!(c as u32, 0xAD | 0x61C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF) { format!("%{:X}", c as u32) } else { c.to_string() }).collect(); if u == HOME { String::new() } else { u }
    }
    /// Esa dirección como cabe en su casilla: si el nombre del sitio es más largo que ella, lo que se ve es su final, que es el que dice de quién es.
    pub fn addr_fit(&self, u: &str) -> String {
        let ([_, _, w, _], f) = self.addr_box(); let Some(k) = u.find("://").map(|k| k + 3) else { return u.into() }; let e = u[k..].find(['/', '?', '#']).map_or(u.len(), |e| k + e); if f.width(&u[..e]) <= w as f32 { return u.into(); }
        let mut h = &u[k..e]; loop { let mut c = h.chars(); let s = format!("{}…{h}", &u[..k]); if c.next().is_none() || f.width(&s) <= w as f32 { return s + &u[e..]; } h = c.as_str(); }
    }
    /// Lo que tiene que poner la casilla al coger el teclado (`on`), entera, o al dejarlo. Nada: lo que hay lo ha escrito la persona, y se queda.
    pub fn addr_turn(&self, now: &str, on: bool) -> Option<String> { let u = self.addr_all(); let s = self.addr_fit(&u); let (from, to) = if on { (&s, &u) } else { (&u, &s) }; (s != u && now == from).then(|| to.clone()) }
    pub fn show_url(&mut self) {
        if self.under.is_some() { return; }   // la ventanita de una extensión no cambia lo que dice la barra
        let u = self.addr_all(); let t = self.t(); let (at, real) = (t.shown(), t.away.is_some() || t.page.as_ref().is_some_and(|p| p.public)); let seal = if at.starts_with("http:") && !net::near_host(&net::host(&u)) { 2 } else if real && at.starts_with("https:") && t.here().is_some_and(|h| net::origin(h) == net::origin(at)) { 1 } else { 0 }; if seal != self.seal { self.seal = seal; self.cmd(Cmd::Bar); self.cmd(Cmd::Chrome); } self.cmd(Cmd::Addr(u));
    }
    fn show_title(&mut self) { let private = self.bar.private; let s = format!("{} - Plume{}", self.t().name(), if private { format!(" ({})", loc("ventana privada")) } else { String::new() }); self.cmd(Cmd::Title(s)); self.cmd(Cmd::Chrome); }
    fn sync_scroll(&mut self) {
        let (vw, vh) = (self.vw, self.vh); let t = self.t(); let Some(p) = &t.page else { return }; if let Some((y, end)) = t.keep { if Instant::now() < end { t.sy = y; } else { t.keep = None; } } t.sy = t.sy.clamp(0., (p.lay.h - vh as f32).max(0.)); t.sx = t.sx.clamp(0., (p.lay.w - vw as f32).max(0.)); if p.pdf.is_some() { (t.sx, t.sy) = (t.sx.round(), t.sy.round()); }
        let c = Cmd::Scroll(p.lay.h as i32, vh, t.sy as i32); if let Some(p) = &mut t.page { p.scroll = (t.sx, t.sy); } self.cmd(c);
    }
    /// Deja la página de delante maquetada. Si una web provoca un fallo del motor, se cambia por un aviso.
    pub fn ensure(&mut self) -> bool {
        let env = self.env(); let Some(t) = self.tabs.get_mut(self.cur) else { return false }; let Some(p) = &mut t.page else { return false };
        if (p.env.s, p.env.vw, p.env.vh) != (env.s, env.vw, env.vh) { p.env = env; p.style_dirty = true; let c = self.cur; self.js_all(c, |v| { v.hook("resize", vec![]); web::looked(v); }); }
        let p = self.t().page.as_mut().unwrap(); match catch_unwind(AssertUnwindSafe(|| p.update())) { Ok(_) if p.fresh => { self.sync_scroll(); self.follow_edit(); } Ok(_) => {} Err(_) => { self.broken(); return self.ensure(); } } true
    }
    fn broken(&mut self) { let env = self.env(); let t = self.t(); let p = Page::new(&t.url, error_page(&t.url, "El motor ha fallado al mostrar esta página. El resto del navegador sigue funcionando."), env); t.page = Some(Box::new(p)); }
    fn scroll_to_frag(&mut self) {
        let dpi = self.dpi; let t = self.t(); let Some(u) = net::parse(t.url.as_bytes()).filter(|u| !u.frag.is_empty()) else { return }; let Some(p) = &t.page else { return }; if let Some(v) = &p.pdf { if let Some(y) = v.frag(p, &u.frag, dpi) { t.sy = y; t.keep = None; } return; } let (d, id) = (&p.dom, exact(u.frag.as_bytes()));
        if let Some([_, y, ..]) = d.all(DOC).find(|&n| d.n[n].id == id || (is!(d.n[n].tag, "a") && d.attr(n, a!("name")) == u.frag.as_bytes())).and_then(|n| p.lay.pos(n)) { t.sy = y; t.keep = None; }
    }
    /// La página nueva sustituye a la vieja cuando ya tiene su CSS.
    fn commit(&mut self, i: usize) {
        if self.tabs[i].next.is_none() { return; } if i == self.cur { self.end_edit(); } let t = &mut self.tabs[i]; (t.away, t.stale) = (None, None); t.page = t.next.take(); if let Some(p) = &mut t.page { p.acted = !t.hand.is_empty() && t.hand == net::origin(&p.url) && p.csp.may("autoplay", &p.url); } t.page_gen = t.next_gen; t.loading = false; t.due = None; let (g, n) = (t.page_gen, t.hist.len()); if let Some(h) = t.hist.get_mut(t.pos) { h.doc = g; h.token = 0; } t.sx = 0.; t.sy = t.hist.get(t.pos).map_or(0., |h| h.sy); t.keep = (t.sy > 0.).then(|| (t.sy, Instant::now() + Duration::from_secs(8))); if let Some(l) = link() { l.send(t.id, g, Out::Commit(t.page.as_ref().map_or(String::new(), |p| p.title.clone()))); }
        let front = i == self.cur; let see = front && !self.hidden; self.js_all(i, |v| { v.d.live = true; v.d.visible = see; v.d.hist = n; });
        if !front { self.cmd(Cmd::Chrome); return; } self.hover.clear(); self.asked = false; self.paint_at = Instant::now(); self.js(i, 50); if self.t().page_gen != g { return; }   // lo que haga el primer rato de JavaScript ya sale en el primer pintado
        self.ensure(); if self.t().sy == 0. { self.scroll_to_frag(); } self.sync_scroll(); self.show_url(); self.show_title(); self.cmd(Cmd::View);
    }
    fn want_css(&mut self, i: usize, next: bool) {
        let (net, g, t) = (&mut self.net, &self.guard, &mut self.tabs[i]); let (id, gen_) = (t.id, if next { t.next_gen } else { t.page_gen }); let Some(p) = (if next { &mut t.next } else { &mut t.page }) else { return }; let host = net::host(&p.url); let mut done = vec![]; g.learn(p.filter, p.sheets.iter().filter(|s| !s.ready && !s.asked).map(|s| (s.url.clone(), Kind::Css)));
        for s in p.sheets.iter_mut().filter(|s| !s.ready && !s.asked) {
            s.asked = true; if s.url.is_empty() || !(media_matches(&p.env, &s.media) || (self.printing.is_some() && media_matches(&Env { paper: true, ..p.env }, &s.media))) { s.ready = true; done.push((s.node, true)); continue; } if g.blocked(&s.url, &host, p.filter, Kind::Css) { s.ready = true; s.bad = true; done.push((s.node, false)); p.blocked += 1; self.blocked += 1; continue; }
            let key = p.dom.attr(s.node, a!("nonce")).text(); s.url = upgrade(&p.url, std::mem::take(&mut s.url)); t.css += 1; net.fetch(Request { url: s.url.clone(), page: p.url.clone(), public: p.public, csp: p.csp.rest("style", &key, false), kind: Kind::Css, file: g.exts.lend(&s.url, &p.url), tab: id, page_gen: gen_, alive: Some(p.alive.clone()), ..Default::default() });
        }
        if !next && !done.is_empty() { self.js_all(i, |v| for &(n, ok) in &done { web::sheet_done(v, n, ok); }); }
    }
    /// Lo que extensiones y bloqueador ponen en una página. `bad`: es un aviso del navegador, y en él no entra ningún guion.
    fn extras(&mut self, url: &str, bad: bool) -> (Pack, Vec<(Rc<Extension>, Vec<Inject>)>) {
        let host = net::host(url); if !host.is_empty() { self.guard.ready(); } let new = self.registered(url); let g = &self.guard; let mut p = Pack { css: g.exts.page_css(url, !g.adb.is_off(&host)), filter: web(url) && g.adb.active(url, &host), ..Default::default() }; if p.filter { p.hide = g.adb.rules(url); }
        for (e, _, css) in &new { for b in css.iter().filter_map(|f| e.read(f)) { p.css.extend((b.text().replace(MY_ID, &e.host) + "\n").into_bytes()); } } if bad { return (p, vec![]); }
        let mut l = g.exts.page_js(url); for (e, s, _) in new { if s.files.is_empty() { continue; } match l.iter_mut().find(|x| x.0.host == e.host) { Some(x) => x.1.push(Rc::new(s)), None => l.push((e, vec![Rc::new(s)])) } } let mut o = vec![];
        for (e, l) in l { let mut own = vec![]; for s in l { for f in &s.files { if let Some(b) = e.read(f) { (if s.main { &mut p.main } else { &mut own }).push((s.when, e.url(f), b)); } } } own.sort_by_key(|s| s.0 == When::Idle); if !own.is_empty() { o.push((e, own)); } } (p, o)
    }
    /// Lo pone, y quita las imágenes que no se van a pedir.
    fn prepare(&mut self, p: &mut Page, css: Vec<u8>, filter: bool, rules: Veil) {
        let host = net::host(&p.url); let g = &self.guard; p.injected = css; p.own_css = p.injected.len(); p.hide_ver = p.dom.ver; (p.filter, p.rules) = (filter, rules); if p.filter { let mut h = g.adb.hide(&p.rules, &host, &p.dom); h.names.sort_unstable(); p.injected.append(&mut h.css); p.hide = h.names; }
        if link().is_some() { let mut l = vec![]; for n in p.dom.page() { sw!(p.dom.n[n].tag; "img" => if let Some(i) = p.im.of(&p.dom, n) { l.push((p.im.v[i].url.clone(), Kind::Img)); }, "iframe" => l.push((p.link_of(n, p.dom.attr(n, a!("src"))), Kind::Frame)), _ => {}); } g.learn(p.filter, l); }
        if !host.is_empty() { for n in p.dom.page() {
            let hit = sw!(p.dom.n[n].tag; "img" => match p.im.of(&p.dom, n) { Some(i) => { let im = &mut p.im.v[i]; let b = im.failed() || g.blocked(&im.url, &host, p.filter, Kind::Img); if b { im.state = Load::Failed; } b } None => false }, "iframe" => g.blocked(&p.link_of(n, p.dom.attr(n, a!("src"))), &host, p.filter, Kind::Frame), _ => false);
            if hit { p.gone.insert(n); p.blocked += 1; self.blocked += 1; }
        } }
        for i in (0..p.sheets.len()).rev() { if p.sheets[i].ready { p.imports(i); } }
    }
    /// `bad`: es un aviso del navegador y no la página pedida.
    fn load(&mut self, i: usize, url: String, mut body: Vec<u8>, ctype: &str, csp: String, bad: bool) {
        let (mut pack, exts) = self.extras(&url, bad); if self.split.on() && (web(&url) || url.starts_with(net::EXT) || url.starts_with("file:") || url.starts_with("data:") || crate::save::pdf(ctype)) && !bad { match self.house(&url) { Some(id) => { let public = !self.tabs[i].near && (web(&url) || crate::plat::boxed() || crate::plat::caged()); return self.send_off(i, id, Trip { url, body, ctype: ctype.into(), csp, public, posted: false, hist: 0, sy: 0., pack, kin: None, own: None }, exts); } None => { body = error_page(&url, "No se ha podido crear el proceso en el que tenía que abrirse. Prueba a cerrar otras pestañas."); pack.main.clear(); return self.build(i, url, body, "text/html; charset=utf-8", String::new(), true, pack, vec![]); } } }
        self.build(i, url, body, ctype, csp, bad, pack, exts);
    }
    /// Construye la página en este mismo proceso.
    fn build(&mut self, i: usize, url: String, body: Vec<u8>, ctype: &str, csp: String, bad: bool, pack: Pack, exts: Vec<(Rc<Extension>, Vec<Inject>)>) {
        // Un PDF no lleva guiones ni pide nada: ni la web ni las extensiones tienen nada que decir de cómo se enseña.
        let name = crate::save::pdf(ctype).then(|| ctype.split_once("name=").map_or("documento.pdf", |n| n.1).to_string()); let (csp, pack, exts) = if name.is_some() { Default::default() } else { (csp, pack, exts) };
        let (mut image, mut file, mut cs, mut mime) = (None, None, UTF8, String::new()); let short = ctype.split(';').next().unwrap_or("");
        let src = if let Some(n) = &name { file = Some(body); crate::pdf::view::shell(n) } else if ctype.starts_with("image/") && !crate::html::xmlish(short) { image = Some(body); format!("<body style='margin:0;background:#222;text-align:center'><img style='max-width:100%' src=\"{}\">", escape_html(&url)).into_bytes() }
            else if legible(ctype) { let (b, c, m) = plain(body, ctype, None); (cs, mime) = (c, m); b }
            else { error_page(&url, &format!("Este tipo de archivo ({short}) no se puede abrir.")) };
        let env = self.env(); let r = catch_unwind(AssertUnwindSafe(|| { let mut p = Page::of(crate::html::parse_as(src, &url, &mime), &url, env); p.written(cs); if let (Some(b), Some(n)) = (file, name) { p.pdf = crate::pdf::view::View::new(&p, b, n).map(Box::new); } if let (Some(b), Some(im)) = (image, p.im.get(url.as_bytes())) { im.open(b); } let o = net::origin(&url); if o != "null" { p.store = self.stores.entry(o).or_default().clone(); } p.jar = self.net.jar.clone(); p.kin.clone_from(&self.split.kin); p.back = self.split.back(); p.public = web(&url) && !bad && !self.tabs[i].near; if web(&url) && !bad { p.confine(&url, &csp); } self.prepare(&mut p, pack.css, pack.filter, pack.hide); if !bad { p.ext = self.guard.exts.owner(&url).cloned(); } p }));
        let p = r.unwrap_or_else(|_| Page::new(&url, error_page(&url, "El motor ha fallado al leer esta página."), env));
        let t = &mut self.tabs[i]; let run = p.wants_js() || !exts.is_empty() || !pack.main.is_empty(); let (mut p, tag) = (p, (t.id, t.gen_)); p.tag = tag; t.next = Some(Box::new(p)); t.next_gen = t.gen_; t.css = 0; t.due = Some(Instant::now() + Duration::from_millis(2500)); self.want_css(i, true);
        if run { let slot = &mut self.tabs[i].next; Page::boot(slot, pack.main); for (e, l) in exts { Page::enter(slot, e, l); } self.gets(i, true); }   // el JavaScript de la página y, cada uno aparte, el de las extensiones
        if self.tabs[i].css == 0 { self.commit(i); }
        let t = &self.tabs[i]; let Some(p) = t.page.as_ref().filter(|_| t.page_gen == t.gen_) else { return };   // <meta http-equiv=refresh>
        let to = p.dom.all(p.dom.head).filter(|&n| is!(p.dom.n[n].tag, "meta") && ieq(p.dom.attr(n, a!("http-equiv")), b"refresh")).find_map(|n| { let v = p.dom.attr(n, a!("content")); let u = v.ifind(b"url=", 0)?; (numd(v, 99.) <= 5.).then(|| p.link(v[u + 4..].trim_ascii().unquote())) });
        if let Some(to) = to.filter(|x| web(x) && *x != t.url) { self.asks(i); self.navigate(i, &to, vec![], false); }
    }
    /// Recoge las descargas terminadas.
    pub fn on_net(&mut self) { while let Ok(r) = self.net.rx.try_recv() { self.net.inflight -= (r.part < 2) as usize; self.on_response(r); } self.split_in(); }
    fn on_response(&mut self, mut r: Response) {
        #[cfg(test)] if option_env!("PLUME_EXAM").is_some() && !r.error.is_empty() { crate::js::HEARD.lock().unwrap().push(format!("\u{2}{} {}", r.req.url, r.error)); }
        if let Some((_, ok)) = r.req.save { return self.keep_it(r, ok); }
        if r.body.len() > 32 << 10 { self.tidy = Some(Instant::now() + Duration::from_secs(2)); }
        if r.req.kind == Kind::List { return if r.req.idx >= news::PAPER { self.news_got(r) } else { self.list_done(r) }; } if r.req.kind == Kind::Frame { return self.kid_got(r); } if r.req.tab >= kids::KID { let (tab, g) = (r.req.tab, r.req.page_gen); if let Some(k) = self.split.kids.get(tab).filter(|k| k.away.as_ref().is_some_and(|a| a.gen_ == g)) { let to = k.away.as_ref().map_or(0, |a| a.proc_); r.shield(); self.split.send(to, tab, g, In::Got(Box::new(r))); return; } if link().is_none() { return; } } let Some(i) = self.find(r.req.tab) else { return }; if i == POP { self.in_pop(|a| a.on_response(r)); return; } let (front, apart) = (i == self.cur, self.split.on()); let Some(t) = self.at(i) else { return };
        if r.req.kind == Kind::Doc { if r.req.page_gen != t.gen_ { return; } t.near = r.near;
            if r.raised && !r.error.is_empty() { r.url = r.url.replacen("https:", "http:", 1); } t.url = r.url.clone(); if let Some(h) = t.hist.get_mut(t.pos) { h.url = r.url.clone(); } if r.raised && !r.error.is_empty() { let b = self.clear_page(&r.url, &r.error); return self.load(i, CLEAR.into(), b, "text/html; charset=utf-8", String::new(), true); }
            if r.error == net::INSIDE && !t.posted { let b = self.inward_page(&r.url); return self.load(i, INWARD.into(), b, "text/html; charset=utf-8", String::new(), true); }
            if r.error.is_empty() && (r.flow.is_some() || crate::save::keeps(&r)) { if !apart { r.error = "Es un archivo para descargar, y aquí no se puede guardar.".into(); } else { let ok = t.want; t.want = false; self.back_off(i); return self.keep_it(r, ok); } } if r.ctype.is_empty() && r.head("x-content-type-options").trim().eq_ignore_ascii_case("nosniff") { r.ctype = "text/plain".into(); }
            crate::save::label(&mut r); let csp = crate::csp::heads(&r.heads); if r.error.is_empty() { self.load(i, r.url, r.body, &r.ctype, csp, false); } else { let b = error_page(&r.url, &r.error); self.load(i, r.url, b, "text/html; charset=utf-8", String::new(), true); } return; }
        let (tab, g) = (t.id, r.req.page_gen); if let Some(to) = self.away_at(i, g) { r.shield(); self.split.send(to, tab, g, In::Got(Box::new(r))); return; } let Some(t) = self.at(i) else { return };
        let next = t.next.is_some() && r.req.page_gen == t.next_gen; if !next && r.req.page_gen != t.page_gen { return; }
        if matches!(r.req.kind, Kind::Script | Kind::Xhr) { if r.error == net::STOPPED && link().is_some() { let p = if next { &mut t.next } else { &mut t.page }; if let Some(p) = p { p.blocked += 1; } } let id = r.req.idx as u32; Page::vm(if next { &mut t.next } else { &mut t.page }, r.req.who, |v| v.native_top(|v| web::arrived(v, id, r))); self.gets(i, next); return; } let Some(p) = (if next { &mut t.next } else { &mut t.page }) else { return };
        if r.req.kind == Kind::Media { let span = r.head("content-range").to_string(); let clean = r.req.cors || crate::page::mine(&p.url, &r.url); if let Some(m) = p.im.av.values_mut().find(|m| m.no as usize == r.req.idx) { if !clean { m.clear(false); } m.got(r.status, &span, r.body); } return; }
        if r.req.kind == Kind::Css {
            let mut done = None; t.css -= 1; if let Some(k) = p.sheets.iter().position(|s| s.asked && !s.ready && s.url == r.req.url) { p.sheets[k].ready = true; let n = p.sheets[k].node; let d = &p.dom; let main = is!(d.n[n].tag, "link") && upgrade(&p.url, p.link(d.attr(n, a!("href")))) == r.req.url; let ok = r.status == 200 && !r.ctype.contains("html") && (!main || crate::csp::intact(&d.attr(n, a!("integrity")).text(), &r.body)); p.sheets[k].bad = !ok; if p.sheets.iter().rposition(|s| s.node == n) == Some(k) { done = Some((n, ok)); } if ok { let cs = charset::of_sheet(&r.body, p.cs); p.sheets[k].text = charset::to_utf8(std::mem::take(&mut r.body), &r.ctype, cs); p.imports(k); } } p.style_dirty = true;
            self.want_css(i, next); if next { if self.tabs[i].css <= 0 { self.commit(i); } } else { if let Some((n, ok)) = done { self.js_all(i, |v| web::sheet_done(v, n, ok)); } if front { self.cmd(Cmd::View); } }
        } else if r.req.kind == Kind::Font { let u = p.url.clone(); if p.webs.arrived(&r.req.url, |x| upgrade(&u, x.into()), (r.status == 200).then_some(&r.body[..])) { p.layout_dirty = true; if front { self.cmd(Cmd::View); } }
        } else if r.req.idx < p.im.v.len() { let full = p.im.bytes() > crate::page::PIXELS_MAX; let clean = r.req.cors || crate::page::mine(&p.url, &r.url); let im = &mut p.im.v[r.req.idx]; im.clean = clean; im.open(if r.status == 200 && !full { r.body } else { vec![] }); let ok = !im.failed(); p.layout_dirty = true; if !next { self.js_all(i, |v| web::image_done(v, r.req.idx, ok)); } if front { self.cmd(Cmd::View); } }
    }
    #[cfg(test)]
    pub fn test_response(&mut self, r: Response) { self.on_response(r); }
    /// Se acabó esperar al CSS.
    pub fn hurry(&mut self) { for i in 0..self.tabs.len() { self.commit(i); } }

    // ---------- JavaScript ----------
    /// Cuenta algo al JavaScript de una pestaña, sin ejecutar nada todavía. Si la página no tiene, al de la primera extensión que haya en ella.
    fn js_do(&mut self, i: usize, f: impl FnOnce(&mut Vm)) -> bool { let t = &mut self.tabs[i]; let Some(who) = t.page.as_ref().and_then(|p| p.vms().next().map(|x| x.0)) else { return false }; Page::vm(&mut t.page, who, |v| v.native_top(f)).is_some() }
    /// Lo mismo, a la página y a todas las extensiones que hay en ella.
    fn js_all(&mut self, i: usize, f: impl Fn(&mut Vm)) { let t = &mut self.tabs[i]; let l: Vec<u32> = t.page.iter().flat_map(|p| p.all()).filter(|(_, v)| v.d.job.as_ref().is_none_or(|j| j.booted)).map(|x| x.0).collect(); for who in l { Page::vm(&mut t.page, who, |v| v.native_top(&f)); } }
    /// Un rato de JavaScript en una pestaña y, después, lo que haya pedido.
    fn js(&mut self, i: usize, ms: u64) {
        let Some(t) = self.at(i) else { return }; let (id, g) = (t.id, t.page_gen); let Some(n) = t.page.as_ref().filter(|p| p.has_js()).map(|p| p.worlds.len() as u32) else { return }; let (mut req, mut fresh) = (vec![], vec![]);
        let t0 = Instant::now(); loop { for who in (1..=n).chain([0]) { if who == 0 && t.page.as_ref().is_some_and(|p| p.starting()) { break; } Page::vm(&mut t.page, who, |v| v.pump(Duration::from_millis(ms))); }
            if n == 0 || t0.elapsed() >= Duration::from_millis(ms) || t.page.as_ref().is_none_or(|p| !p.vms().any(|(who, v)| who > 0 && v.busy())) { break; } }   // los scripts de extensiones que van primero, antes que los de la página
        // los trabajadores se reparten otro rato igual
        crate::js::crew::turn(&mut t.page, ms, &mut req, &mut fresh);
        for who in 0..=n { Page::vm(&mut t.page, who, |v| { v.d.asked = 0; req.extend(std::mem::take(&mut v.d.req).into_iter().map(|r| (who, r))); fresh.append(&mut v.d.fresh); }); }
        if i >= BACK { for (who, r) in req { if self.at(i).is_some_and(|t| t.id == id && t.page_gen == g) { self.serve(i, who, r); } } return; } let t = &mut self.tabs[i];
        if let Some(p) = &mut t.page { if p.title != t.title { t.title = p.title.clone(); if i == self.cur { self.show_title(); } else { self.cmd(Cmd::Chrome); } } }
        if let Some(p) = &mut self.tabs[i].page { if p.sheets_dirty && catch_unwind(AssertUnwindSafe(|| p.sync_sheets())).is_err() { self.broken(); return; } if p.sheets.iter().any(|s| !s.asked && !s.ready) { self.want_css(i, false); } } self.screen(i, fresh);
        for (who, r) in req { let Some(i) = self.tabs.iter().position(|t| t.id == id && t.page_gen == g) else { return }; self.serve(i, who, r); } if i == self.cur { self.follow_edit(); } self.pass_on();
    }
    /// Pide lo que haga falta para los scripts, sin ejecutar nada.
    fn gets(&mut self, i: usize, next: bool) {
        let Some(t) = self.at(i) else { return }; let Some(p) = (if next { &mut t.next } else { &mut t.page }) else { return }; let mut l = vec![]; for who in 0..=p.worlds.len() as u32 { if let Some(Some(v)) = p.seat(who) { l.extend(v.d.req.extract_if(.., |r| matches!(r, Req::Get(_))).map(|r| (who, r))); } } for (who, r) in l { if let Req::Get(g) = r { self.get(i, next, who, *g); } }
    }
    /// Una petición de un script, si el bloqueador la deja pasar. Las extensiones solo ejecutan código suyo, y en las webs que declaran leen sin el permiso de la web.
    fn get(&mut self, i: usize, next: bool, who: u32, g: Get) {
        let t = if i >= BACK { self.hub.tab(i) } else { &mut self.tabs[i] }; let (tab, page_gen) = (t.id, if next { t.next_gen } else { t.page_gen }); let slot = if next { &mut t.next } else { &mut t.page }; let Some(p) = slot else { return }; let url = upgrade(&p.url, g.url); let ext = if who == 0 { p.ext.as_ref() } else { p.worlds.get(who as usize - 1).map(|w| &w.ext) }; let alien = g.kind == Kind::Script && ext.is_some_and(|e| net::origin(&url) != net::origin(&e.url(""))); let free = who == 0 && web(&url) && ext.is_some_and(|e| e.may(&url));
        let req = Request { save: None, top: String::new(), file: self.guard.exts.lend(&url, &p.url), free, who, page: p.url.clone(), public: p.public, csp: if (1..crate::page::CREW).contains(&who) { Default::default() } else if g.kind == Kind::Script { g.csp } else { p.csp.clone() }, kind: g.kind, tab, page_gen, idx: g.id as usize, alive: Some(p.alive.clone()), method: g.method, heads: g.heads, post: g.body, cors: g.cors, same: g.same, creds: g.creds, whole: g.whole, num: 0, url };
        if link().is_some() && !alien { self.net.fetch(req); }   // ya lo mira la ventana
        else if alien || self.guard.blocked(&req.url, &net::host(&p.url), p.filter, g.kind) { p.blocked += 1; self.blocked += 1; Page::vm(slot, who, |v| v.native_top(|v| web::arrived(v, g.id, Response { url: req.url.clone(), error: net::STOPPED.into(), req, ..Default::default() }))); } else { self.net.fetch(req); }
    }
    /// Imágenes y marcos que ha metido un script: pasan por el bloqueador, y las que no están en la página se piden ya.
    fn screen(&mut self, i: usize, l: Vec<Id>) {
        if l.is_empty() { return; } let (net, g, t) = (&mut self.net, &self.guard, &mut self.tabs[i]); let Some(p) = &mut t.page else { return }; let host = net::host(&p.url); let mut done = vec![]; if link().is_some() { let mut q = vec![]; for &n in &l { if is!(p.dom.n[n].tag, "img") { if let Some(k) = p.im.of(&p.dom, n) { q.push((p.im.v[k].url.clone(), Kind::Img)); } } } g.learn(p.filter, q); }
        for n in l {
            if p.dom.n[n].fl & FREE != 0 { continue; } let on = p.dom.attached(n);
            let bad = sw!(p.dom.n[n].tag; "iframe" => { if let Some(x) = p.nest.get_mut(&n) { x.csp.push('\0'); p.nest_ver = !p.dom.ver; } g.blocked(&p.link_of(n, p.dom.attr(n, a!("src"))), &host, p.filter, Kind::Frame) }, "img" => match p.im.ask(&p.dom, n) { None => false, Some(k) => {
                let im = &mut p.im.v[k]; if im.state == Load::Idle && g.blocked(&im.url, &host, p.filter, Kind::Img) { im.state = Load::Failed; } if im.state == Load::Idle && (!on || im.now) { im.state = Load::Asked; net.fetch(Request { url: upgrade(&p.url, im.url.clone()), file: g.exts.lend(&im.url, &p.url), page: p.url.clone(), public: p.public, csp: p.csp.clone(), kind: Kind::Img, cors: im.cors, creds: 1, tab: t.id, page_gen: t.page_gen, idx: k, alive: Some(p.alive.clone()), ..Default::default() }); }
                if matches!(im.state, Load::Ready | Load::Failed) { done.push((n, !im.failed())); } im.failed() && g.blocked(&im.url, &host, p.filter, Kind::Img) } }, _ => false);
            if bad { p.blocked += 1; self.blocked += 1; p.due.remove(&n); } if on && if bad { p.gone.insert(n) } else { p.gone.remove(&n) } { p.layout_dirty = true; }
        }
        if !done.is_empty() { self.js_all(i, |v| for &(n, ok) in &done { web::image_fire(v, n, ok); }); }
    }
    /// Lo ha hecho la persona hace nada: solo entonces se pueden abrir pestañas.
    fn gesture(&self) -> bool { self.acted.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) }
    fn serve(&mut self, i: usize, who: u32, r: Req) {
        let front = i == self.cur;
        match r {
            Req::Get(g) => { if who == 0 && !g.body.is_empty() { self.sent(i); } self.get(i, false, who, *g) } Req::Say(n, op, b) => { let t = if i >= BACK { self.hub.tab(i) } else { &mut self.tabs[i] }; self.net.say((t.id, t.page_gen, who, n as usize), op, b); } Req::Ext(id, op, l) => if self.leave_pop() { self.ext_ask(POP, who, id, &op, &l); self.enter_pop(); } else { self.ext_ask(i, who, id, &op, &l) }, Req::Done(id, how, s) => { let i = if self.leave_pop() { POP } else { i }; self.ext_done(i, who, id, how, &s); if i == POP { self.enter_pop(); } } _ if i >= BACK => {}   // un guion de fondo no tiene página que mover
            Req::Go(u, how) => { if how != 3 { self.signs(i, true); } let t = &self.tabs[i]; if !web(&u) && !t.page.as_ref().is_some_and(|p| same_house(&u, &p.url)) { return; } let early = t.page.as_ref().and_then(|p| p.js.as_ref()).is_some_and(|v| v.d.phase < 3) && !self.gesture(); match how { 3 => if front && self.gesture() { self.acted = None; self.asks(i); self.open(&u, true); }, 2 => { self.asks(i); self.navigate(i, &u, vec![], false); } _ => { let push = how == 0 && !early; if !self.hop(i, &u, push) { self.asks(i); self.navigate(i, &u, vec![], push); } } } }
            Req::Mail(to, n, want, s) => self.tell_out(i, Out::Mail((to, n, want, s))), Req::Steer(0, n, u) if n != NONE => self.herd(i, n, &u, &[]), Req::Steer(to, n, u) => self.tell_out(i, Out::Steer((to, n, u, vec![]))), Req::Finger(how, d, m) => if front && !d.is_nan() { self.fingered(how, d.clamp(-1e5, 1e5), Mods { shift: m & 2 != 0, ..Default::default() }); }, Req::Wheel(d, m) => if front && !d.is_nan() { self.wheel_on(d.clamp(-1e5, 1e5), Mods { shift: m & 2 != 0, ..Default::default() }); },
            Req::Move(0) => { self.signs(i, true); self.asks(i); let u = self.asker.0.clone(); self.navigate(i, &u, vec![], false); } Req::Move(n) => { self.asks(i); self.travel(i, n); self.asker = Default::default(); }
            Req::Push(u, token, over) => { let t = &self.tabs[i]; if !net::twin(&u, &t.url) { return; } if let Some(l) = link() { l.send(t.id, t.page_gen, Out::Push((u.clone(), token, over, t.sy))); } self.pushed(i, u, token, over); }
            Req::Send(f, by) => self.submit(i, f, by), Req::Nag(n) => if front { self.nag(n); }, Req::Full(n) => self.full_want(i, n), Req::Tie(on) => { let me = (self.tabs[i].id, self.tabs[i].page_gen); if let Some(l) = link() { l.send(me.0, me.1, Out::Tie(on)); } } Req::Note(q) => { let me = (self.tabs[i].id, self.tabs[i].page_gen); if let Some(l) = link() { l.send(me.0, me.1, Out::Note(q)); } } Req::Act(n, tab) => if front { self.click_node(n, tab); }, Req::Save(name, u, kind, b) => self.wants_save(i, name, u, Some((kind, b))), Req::Menu(n) => if front && self.gesture() { self.ext_menu(n); }, Req::Grip(n) => if front { self.grab(n); }, Req::Pass(k) => if front { self.scroll_key(k); }, Req::Mark(n, more) => if front { self.mark(n, more); }, Req::Copy(s) => if self.gesture() { self.clip(s); }, Req::Print(n) => self.wants_print(i, n),
            Req::Roll(n) => { self.rolled(i, n); if front { self.cmd(Cmd::View); } }
            Req::Scroll => { let t = &mut self.tabs[i]; t.keep = None; if let Some(p) = &t.page { (t.sx, t.sy) = p.scroll; } self.js_all(i, |v| if v.hears(&["scroll"]) { v.hook_last("scroll", vec![]) } else { web::looked(v) }); if front { self.sync_scroll(); self.cmd(Cmd::View); } }
            Req::See => if front && self.ensure() { self.see_caret(); }, Req::Focus(n) => if front && self.edit != Some(n) { self.end_edit(); if self.ensure() { if let Some(p) = &mut self.t().page { p.recaret(); } } let text = self.t().page.as_ref().is_some_and(|p| n != NONE && p.dom.attached(n) && p.dom.is_text(n)); if text && self.ensure() { self.begin_edit(n); } }
        }
    }
    /// `history.pushState` y `replaceState`.
    fn pushed(&mut self, i: usize, u: String, token: i32, over: bool) { let t = &mut self.tabs[i]; if let Some(h) = t.hist.get_mut(t.pos) { h.sy = t.sy; } t.url = u.clone(); let e = Entry { url: u, sy: t.sy, doc: t.page_gen, token }; if over { if let Some(h) = t.hist.get_mut(t.pos) { *h = e; } } else { t.record(e); } if i == self.cur { self.show_url(); self.cmd(Cmd::Chrome); } }
    /// Lo que se usó para cargar una página ya no hace falta: se recoge y se devuelve al sistema.
    fn tidy(&mut self) { self.tidy = None; let clean = |v: &mut Vm| { v.shed(); v.gc(); }; for i in 0..self.tabs.len() { self.js_all(i, clean); if (self.hidden || i != self.cur) && let Some(p) = &mut self.tabs[i].page && let Some(mut v) = p.pdf.take() { v.shed(p, 1..=0); p.pdf = Some(v); } } for i in self.backs() { if let Some(t) = self.at(i) { Page::js(&mut t.page, clean); } } self.ext_save(); plat::trim(); }
    /// Suelta las páginas que llevan mucho rato detrás, salvo las que se quedarían a medias. Dice cuánto falta para la siguiente.
    fn doze(&mut self) -> Option<Duration> {
        let (mut next, mut any) = (None::<Duration>, false);
        for i in 0..self.tabs.len() {
            let t = &mut self.tabs[i]; if i == self.cur { t.left = None; continue; } let away = t.left.get_or_insert_with(Instant::now).elapsed(); let Some(p) = &t.page else { continue }; if t.posted || matches!(scheme(&t.url), "about" | net::EXT) { continue; }
            let wait = if away < self.nap { self.nap - away } else if t.loading || t.next.is_some() || p.unsaved() || p.im.av.values().any(|m| !m.paused) || p.vms().any(|(_, v)| v.d.tunes.loud() || v.d.rings) || (away < self.nap * 3 && p.vms().any(|(_, v)| v.d.asking())) { Duration::from_secs(60) } else { t.title = p.title.clone(); t.page = None; t.nap = true; any = true; continue };
            next = Some(next.map_or(wait, |n| n.min(wait)));
        }
        if any { self.cmd(Cmd::Chrome); plat::trim(); } next
    }
    /// Trabajo pendiente: un rato de JavaScript o pintar lo que ha cambiado. Dice cuánto falta para lo siguiente (nada: no hay).
    pub fn run(&mut self) -> Option<Duration> {
        let now = Instant::now(); for i in 0..self.tabs.len() { if self.tabs[i].due.is_some_and(|d| d <= now) { self.commit(i); } } let mut next = self.tabs.iter().filter_map(|t| t.due).min().map(|d| d.saturating_duration_since(now)); self.drawn(); let av = self.play(); let reels = self.reels(); let doc = self.pdf_tick(); let full = self.full_tick(); let mut soon = |d: Duration| next = Some(next.map_or(d, |n| n.min(d))); if let Some(d) = av { soon(d); } if let Some(d) = reels { soon(d); } if let Some(d) = doc { soon(d); } if let Some(d) = full { soon(d); }
        if let Some(w) = self.at(POP).and_then(|t| t.page.as_ref()?.all().filter_map(|(_, v)| web::wake(v)).min()) { if w.is_zero() { self.in_pop(|a| a.js(a.cur, 8)); soon(Duration::ZERO); } else { soon(w); } } if let Some(d) = self.at(POP).and_then(|t| t.due) { let d = d.saturating_duration_since(now); if d.is_zero() { self.in_pop(|a| a.commit(a.cur)); } else { soon(d); } }
        let cur = self.cur; let mut did = false;   // la de delante y un guion de fondo; si no hay nada en ellos, alguna de las demás
        for i in std::iter::once(cur).chain(self.backs()).chain((0..self.tabs.len()).filter(|&i| i != cur)) {
            let Some(w) = self.at(i).and_then(|t| t.page.as_ref()?.all().filter_map(|(_, v)| web::wake(v)).min()) else { continue }; if !w.is_zero() { soon(w); continue; } if did && i < BACK { break; } did = true;
            self.js(i, 8); if i != self.cur { if let Some(p) = self.at(i).and_then(|t| t.page.as_mut()) { if p.fresh { p.sleep(); } } } soon(Duration::ZERO); if i != cur { break; }
        }
        if let Some(d) = self.print_tick() { soon(d); } if let Some(d) = self.ext_tick() { soon(d); } if let Some(d) = self.split_tick() { soon(d); } if let Some(d) = self.pull_tick() { soon(d); } if let Some(d) = self.hint_tick() { soon(d); } if link().is_none() { if let Some(d) = self.bar_tick() { soon(d); } } self.find_tick(); self.talk_tick(); self.past_tick(); self.news_tick(); if let Some(d) = self.doze() { soon(d); } if let Some(d) = self.tidy { let d = d.saturating_duration_since(Instant::now()); if d.is_zero() { self.tidy(); } else { soon(d); } }
        if let Some(d) = self.animate() { soon(d); } if let Some(d) = self.in_pop(App::animate).flatten() { soon(d); }
        if !self.hidden && !self.asked && (self.tabs.get(self.cur).and_then(|t| t.page.as_ref()).is_some_and(|p| p.has_js() && p.dirty()) || self.hub.pop.as_ref().and_then(|p| p.tab.page.as_ref()).is_some_and(|p| p.dirty())) { let d = self.paint_at.saturating_duration_since(Instant::now()); if d.is_zero() { self.asked = true; self.rehide(); self.cmd(Cmd::View); } else { soon(d); } } next
    }
    /// Las fotos que se mueven y se están viendo. Dice cuánto falta para la siguiente.
    fn reels(&mut self) -> Option<Duration> {
        if self.hidden { return None; } let t = &mut self.tabs.get_mut(self.cur)?; let p = t.page.as_mut()?; if !p.im.v.iter().any(|m| m.reel.is_some()) { return None; } p.tick(); let now = p.moves.now; let mut new = vec![];
        for (i, m) in p.im.v.iter_mut().enumerate() { if m.reel.as_ref().and_then(|r| r.wait(now)) == Some(0.) && m.step(now) { new.push(i); } } let next = p.im.v.iter().filter_map(|m| m.reel.as_ref()?.wait(now)).filter(|&w| w > 0.).min_by(f64::total_cmp).map(|w| Duration::from_secs_f64(w.min(1e7) / 1000.)); if new.is_empty() { return next; }
        let (mut rows, mut found) = (None, vec![]); for (b, k) in p.lay.b.0.iter().enumerate().filter(|(_, k)| k.ty == Ty::Img && is!(p.dom.n[k.node].tag, "img")) { if let Some(i) = p.im.of(&p.dom, k.node).filter(|i| new.contains(i)) { found.push(i); rows = crate::moves::join(rows, Some(p.lay.rows(&p.sty.v, b as Id, true, 0.))); } }
        let back = p.sty.v.iter().flat_map(|s| &s.back).any(|b| !b.grad && !b.url.is_empty() && p.im.id(p.sty.strs.get(b.url)).is_some_and(|i| new.contains(&i))); if !back && new.iter().all(|i| found.contains(i)) { if let Some(r) = rows { self.rub(r); } } else { self.cmd(Cmd::View); } next   // si no es de un `<img>`, es un fondo: se pinta todo
    }
    /// Vuelve a pintar los lienzos en los que se ha dibujado.
    fn drawn(&mut self) {
        if self.hidden { return; } let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()) else { return }; if p.drawing() { return; } let (mut rows, mut gone) = (None, vec![]);
        for (&n, b) in &mut p.im.boards { let x = p.lay.box_of(n); if x.is_some() { b.present(); if b.gone() { gone.push(n); } } if b.rows.take().is_some() { if let Some(x) = x { rows = crate::moves::join(rows, Some(p.lay.rows(&p.sty.v, x, true, 0.))); } } } if let Some(r) = rows { self.rub(r); } if !gone.is_empty() { self.js_do(self.cur, |v| for n in gone { let c = crate::js::dom::node(v, n); v.hook("gldead", vec![c]); }); }
    }
    /// Vídeos y sonidos: pone en marcha los nuevos, pide lo que les falta y cuenta a la página lo que les pasa. Dice cuánto falta para lo siguiente.
    fn play(&mut self) -> Option<Duration> {
        let (mut next, cur, hidden) = (None::<Duration>, self.cur, self.hidden);
        for i in 0..self.tabs.len() {
            let (net, g) = (&mut self.net, &self.guard); let t = &mut self.tabs[i]; let Some(p) = &mut t.page else { continue }; if !p.avs() { continue; } let front = i == cur && !hidden; /* los que no se ven, solo si hay dónde dibujarlos */ let drawn = front && !p.im.boards.is_empty(); let (host, vh, sy) = (net::host(&p.url), p.env.vh, t.sy); let (mut news, mut rows) = (vec![], None); let ids: Vec<Id> = p.im.av.keys().copied().collect();
            for n in ids {
                let at = p.lay.box_of(n).map(|b| p.lay.rows(&p.sty.v, b, true, 0.)); let near = |by: f32| front && at.is_some_and(|r| r[1] > sy - by && r[0] < sy + vh + by); let d = &p.dom; let (auto, pre) = (d.has(n, a!("autoplay")), d.attr(n, a!("preload")) != b"none"); let cors = d.has(n, a!("crossorigin")); let (away, again, acted, src) = (!d.attached(n), d.has(n, a!("loop")), p.acted, p.av_src(n)); let m = p.im.av.get_mut(&n).unwrap(); m.again = again;
                match src { Some(Ok(u)) if u != m.src && !u.starts_with("blob:") && (!m.paused || away && pre || near(vh) && (auto || pre)) => { m.load(&u, 1); if g.blocked(&upgrade(&p.url, u), &host, p.filter, Kind::Media) { p.blocked += 1; self.blocked += 1; m.fail(); } } Some(Ok(u)) if u != m.src && u.starts_with("blob:") => { m.load(&u, 0); m.news.push("blob"); } Some(Err(())) if m.src != "-" => { m.load("-", 0); m.fail(); } _ => {} }
                if let Some((a, b)) = m.want() { net.fetch(Request { url: upgrade(&p.url, m.src.clone()), heads: vec![("Range".into(), format!("bytes={a}-{b}"))], page: p.url.clone(), public: p.public, csp: p.csp.clone(), kind: Kind::Media, cors, creds: 1, tab: t.id, page_gen: t.page_gen, idx: m.no as usize, alive: Some(p.alive.clone()), ..Default::default() }); }
                m.seen(near(0.) || drawn && (at.is_none() || !m.pictured() || m.used.is_some_and(|t| t.elapsed() < Duration::from_secs(3)))); if auto && m.paused && !m.touched && m.ready >= 3 && (acted || m.silent()) && (near(0.) || away) { m.play(); } let (new, wake) = m.tick(); if let Some(w) = wake { next = Some(next.map_or(w, |n| n.min(w))); } if m.news.contains(&"resize") { p.layout_dirty = true; } if new || !m.news.is_empty() && p.dom.has(n, a!("controls")) { rows = crate::moves::join(rows, at); } news.extend(m.news.drain(..).map(|s| (n, s)));
            }
            if !news.is_empty() { self.js_do(i, |v| for (n, s) in news { web::av_news(v, n, s); }); } if let Some(r) = rows.filter(|_| front) { self.rub(r); }
        } next
    }
    /// Hay que volver a pintar esas alturas de la página.
    fn rub(&mut self, r: [f32; 2]) { let (sy, vh) = (self.t().sy, self.vh as f32); let r = [r[0] - sy - 2., r[1] - sy + 2.]; if r[1] < 0. || r[0] > vh { return; } let (was, part) = (self.full, self.part.take()); self.cmd(Cmd::View); if !was { (self.full, self.part) = (false, crate::moves::join(part, Some(r))); } self.asked = true; }
    /// Mueve lo que toque en la página que se ve y avisa a sus scripts. Dice cuánto falta para lo siguiente.
    fn animate(&mut self) -> Option<Duration> {
        if self.hidden { return None; } let cur = self.cur; let p = self.tabs.get_mut(cur)?.page.as_mut()?; let now = Instant::now(); let d = p.due()?.max(self.paint_at.saturating_duration_since(now)); let busy = !self.once || p.moves.busy(); if self.asked || !d.is_zero() { return busy.then_some(d.max(Duration::from_millis(1))); }
        let r = catch_unwind(AssertUnwindSafe(|| p.animate())); let news = std::mem::take(&mut p.moves.news); let Ok(rows) = r else { self.broken(); return None }; if !news.is_empty() { self.js_do(cur, |v| web::moved(v, news)); }
        if let Some(r) = rows { self.rub(r); }
        self.paint_at = self.paint_at.max(now + Duration::from_millis(15)); busy.then(|| self.paint_at - now)
    }
    /// Lo que oculta el bloqueador depende de lo que haya en la página: si un script la cambia, se vuelve a mirar.
    fn rehide(&mut self) {
        let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()) else { return }; if !p.filter || p.hide_ver == p.dom.ver { return; } p.hide_ver = p.dom.ver; let mut h = self.guard.adb.hide(&p.rules, &net::host(&p.url), &p.dom); h.names.sort_unstable();
        if h.names != p.hide || h.css != p.injected[p.own_css..] { p.injected.truncate(p.own_css); p.injected.append(&mut h.css); p.hide = h.names; p.style_dirty = true; }
    }
    /// La ventana se minimiza o vuelve.
    pub fn show(&mut self, on: bool) { if !on { self.close_pop(); self.tidy = Some(Instant::now() + Duration::from_secs(10)); } self.hidden = !on; self.asked = false; self.seen(self.cur, on); }
    fn seen(&mut self, i: usize, on: bool) { if i < self.tabs.len() { self.js_all(i, |v| if v.d.live && v.d.visible != on { v.d.visible = on; v.hook("seen", vec![]); if !on { v.shed(); v.gc(); } }); } }
    fn open_console(&mut self) { if self.t().url == "about:consola" { return; } if self.relay(In::Log(())) { self.peek = Some(Instant::now()); return; } self.console = self.t().page.as_ref().map_or(vec![], |p| p.js.as_ref().map_or(&p.log, |v| &v.log).clone()); let l = self.ext_log(); self.console.extend(l); self.open_own("about:consola"); }
    /// Pide las letras de la web que hagan falta para lo que hay escrito.
    fn want_fonts(&mut self) {
        let (net, g) = (&mut self.net, &self.guard); let Some(t) = self.tabs.get_mut(self.cur) else { return }; let Some(p) = &mut t.page else { return }; let l: Vec<String> = p.webs.wanted(|u| upgrade(&p.url, u.into())); if l.is_empty() { return; } let host = net::host(&p.url); g.learn(p.filter, l.iter().map(|u| (u.clone(), Kind::Font)));
        for u in l { if g.blocked(&u, &host, p.filter, Kind::Font) { p.webs.arrived(&u, |u| upgrade(&p.url, u.into()), None); p.blocked += 1; self.blocked += 1; continue; } net.fetch(Request { file: g.exts.lend(&u, &p.url), url: u, page: p.url.clone(), public: p.public, csp: p.csp.clone(), kind: Kind::Font, cors: true, creds: 1, tab: t.id, page_gen: t.page_gen, alive: Some(p.alive.clone()), ..Default::default() }); }
    }
    /// Pide solo las imágenes cercanas a lo visible.
    fn want_images(&mut self) { self.want_fonts(); let i = self.cur; let Some((y, h)) = self.tabs.get(i).and_then(|t| Some((t.sy, t.page.as_ref()?.env.vh))) else { return }; self.want_images_in(i, y - h, y + 2. * h); }
    /// O las que hay de una altura a otra.
    fn want_images_in(&mut self, i: usize, lo: f32, hi: f32) {
        let Some(t) = self.tabs.get_mut(i) else { return }; let Some(p) = &mut t.page else { return }; if p.lay.b.0.is_empty() { return; } let mut ids = vec![];
        fn go(p: &mut Page, b: Id, y: f32, lo: f32, hi: f32, ids: &mut Vec<usize>) {
            let k = &p.lay.b[b]; let y = y + k.y + p.lay.fx.get(&b).and_then(|f| f.slide()).map_or(0., |s| s.1) + p.lay.shift(b)[1]; if y + k.ov_t > hi || y + k.ov_b < lo { return; } let mut add = |i: Option<usize>, im: &crate::page::Images| if let Some(i) = i.filter(|&i| im.v[i].state == Load::Idle) { ids.push(i); };
            if k.ty == Ty::Img && is!(p.dom.n[k.node].tag, "video") { let i = p.im.id(p.dom.attr(k.node, a!("poster"))); add(i, &p.im); }
            if k.ty == Ty::Img && is!(p.dom.n[k.node].tag, "img") { let i = p.im.ask(&p.dom, k.node); add(i, &p.im); } let s = &p.sty.v[k.st as usize]; if !k.anon && k.ty != Ty::Text { for l in s.back.iter().chain([&s.mask]).filter(|l| !l.grad) { let u = l.url; if !u.is_empty() { let i = p.im.id(p.sty.strs.get(u)); add(i, &p.im); } } }
            each!(p.lay.b, b, c, { if p.lay.b[c].ty != Ty::Text { go(p, c, y, lo, hi, ids); } });
        }
        go(p, 0, 0., lo, hi, &mut ids); self.fetch_pics(i, ids);
    }
    /// Pide esas fotos, si nadie las ha pedido ya.
    fn fetch_pics(&mut self, i: usize, ids: Vec<usize>) {
        let (net, g) = (&mut self.net, &self.guard); let Some(t) = self.tabs.get_mut(i) else { return }; let Some(p) = &mut t.page else { return }; if ids.is_empty() { return; } let host = net::host(&p.url); g.learn(p.filter, ids.iter().map(|&i| (p.im.v[i].url.clone(), Kind::Img)));
        for i in ids { let im = &mut p.im.v[i]; if im.state != Load::Idle { continue; } if g.blocked(&im.url, &host, p.filter, Kind::Img) { im.state = Load::Failed; p.blocked += 1; self.blocked += 1; continue; }
            im.state = Load::Asked; net.fetch(Request { url: upgrade(&p.url, im.url.clone()), file: g.exts.lend(&im.url, &p.url), page: p.url.clone(), public: p.public, csp: p.csp.clone(), kind: Kind::Img, cors: im.cors, creds: 1, tab: t.id, page_gen: t.page_gen, idx: i, alive: Some(p.alive.clone()), ..Default::default() }); }
    }

    // ---------- navegación ----------
    /// Lo siguiente que se abra lo pide esa pestaña, no la persona: las cookies que no quieren viajar desde otros sitios se quedan.
    fn asks(&mut self, i: usize) { let t = &self.tabs[i]; self.asker = t.page.as_ref().map(|p| (p.url.clone(), p.public)).or(t.away.as_ref().map(|a| (a.url.clone(), a.public))).unwrap_or_default(); }
    pub fn navigate(&mut self, i: usize, url: &str, post: Vec<u8>, push: bool) {
        if let Some(l) = link() { let t = &self.tabs[i]; self.asker = Default::default(); return l.send(t.id, t.page_gen, Out::Nav((url.into(), post, push))); }   // quien navega es la ventana
        if let Some(to) = url.strip_prefix(CLEAR).and_then(|u| u.strip_prefix('?')) { self.asker = Default::default(); if self.net.allow_clear(&net::host(to)) { self.navigate(i, to, vec![], false); } return; } if let Some(to) = url.strip_prefix(INWARD).and_then(|u| u.strip_prefix('?')).filter(|u| web(u)) { self.asker = Default::default(); return self.navigate(i, to, vec![], false); }
        let (page, public) = std::mem::take(&mut self.asker); let Some(u) = net::parse(url.as_bytes()) else { return }; if matches!(&u.scheme[..], "javascript" | "mailto" | "tel") { return; } let about = u.scheme == "about"; let mut url = if about { url.to_string() } else { net::resolve(url, url.as_bytes()) }; if url.is_empty() { return; }
        let front = i == self.cur; let lately = self.lately(); let t = &mut self.tabs[i]; if let Some(h) = t.hist.get_mut(t.pos) { h.sy = t.sy; } if post.is_empty() && push && self.hop(i, &url, true) { return; }
        self.cancel(i); let t = &mut self.tabs[i]; if push { t.record(Entry { url: url.clone(), ..Default::default() }); } t.url = url.clone(); t.gen_ += 1; t.next = None; t.due = None; t.nap = false; t.led = !page.is_empty() && web(&page); t.want = page.is_empty() || lately; t.near = false; t.posted = !post.is_empty(); let id = t.id; self.hub.looks.leave(id); let t = &mut self.tabs[i];
        if about {
            if !post.is_empty() && url == "about:claves" && page == url { self.keys_post(&post); }
            if let Some((page, arg)) = url.clone().split_once('?') {
                match page { "about:extensiones" => self.exts_go(arg), "about:bloqueador" => if arg == "actualizar" { self.update_lists(); } else if let Some(s) = arg.strip_prefix("sitio=") { if self.guard.adb.is_off(s) { self.guard.adb.toggle(s, !self.bar.private); } }, "about:datos" if arg == "borrar" => self.forget(), "about:descargas" => self.saves_go(arg), "about:historial" => self.past_go(arg), "about:favoritos" => self.stars_go(arg), "about:claves" => self.keys_go(arg), "about:ajustes" => self.prefs_go(arg), HOME => if let Some((_, q)) = bring::args(arg).into_iter().find(|a| a.0 == "q" && !a.1.trim().is_empty()) { let u = self.prefs.search(q.trim()); return self.navigate(i, &u, vec![], false); }, _ => {} }
                url = page.into(); let t = &mut self.tabs[i]; t.url = url.clone(); if let Some(h) = t.hist.get_mut(t.pos) { h.url = url.clone(); }
            }
            let b = self.internal(&url); self.load(i, url, b, "text/html; charset=utf-8", String::new(), false); return;
        }
        t.loading = true; self.net.fetch(Request { file: self.guard.exts.lend(&url, &url), page, public, url, post, tab: t.id, page_gen: t.gen_, ..Default::default() }); if front { self.show_url(); } self.cmd(Cmd::Chrome); let u = self.tabs[i].url.clone(); self.warm_for(&u);
    }
    /// Salto dentro de la misma página (solo cambia lo de detrás de la almohadilla). Falso: hay que cargarla.
    fn hop(&mut self, i: usize, url: &str, push: bool) -> bool {
        let t = &mut self.tabs[i]; if t.loading || !url.contains('#') || t.here().is_none_or(|u| bare(url) != bare(u)) { return false; } if let Some(a) = &t.away { let (id, g, to) = (t.id, a.gen_, a.proc_); self.split.send(to, id, g, In::Hop((url.into(), push))); return true; }
        if let Some(l) = link() { l.send(t.id, t.page_gen, Out::Hop((url.into(), push, t.sy))); } let from = std::mem::replace(&mut t.url, url.into()); let doc = t.page_gen; if let Some(h) = t.hist.get_mut(t.pos) { h.sy = t.sy; if !push { h.url = url.into(); } }
        if push && from != url { t.record(Entry { url: url.into(), sy: 0., doc, token: 0 }); } self.moved(i, -1, from); if i == self.cur && self.ensure() { self.scroll_to_frag(); self.sync_scroll(); self.show_url(); self.cmd(Cmd::View); self.cmd(Cmd::Chrome); } true
    }
    /// La página sigue siendo la misma, pero su dirección ha cambiado.
    fn moved(&mut self, i: usize, token: i32, from: String) { let t = &mut self.tabs[i]; if let Some(p) = &mut t.page { p.set_url(&t.url); } let n = t.hist.len(); self.js_all(i, |v| { v.d.hist = n; if !v.d.world { web::pop(v, token, &from); } }); }
    /// Texto escrito en la barra: dirección o búsqueda.
    pub fn go(&mut self, s: &str) {
        self.acts += 1; let s = s.trim(); self.tips_shut(); if s.is_empty() { return; } self.close_pop(); let local = s.starts_with("localhost") || s.starts_with("127.0.0.1"); let b = s.as_bytes();
        let url = if b.len() > 2 && b[1] == b':' && b[0].is_ascii_alphabetic() { format!("file:///{}", s.replace('%', "%25").replace('#', "%23").replace('?', "%3F")) } else if s.starts_with('/') { format!("file://{s}") } else if net::parse(b).is_some_and(|u| u.web() || matches!(&u.scheme[..], "file" | "about" | net::EXT)) { s.into() } else if !s.contains(' ') && (s.contains('.') || local) { format!("{}://{s}", if local { "http" } else { "https" }) } else { self.prefs.search(s) };
        let url = if cfg!(windows) && url.starts_with("file:") { url.replace('\\', "/") } else { url };   // si no, lo que cuelga de la página se busca en la raíz del disco
        self.navigate(self.cur, &url, vec![], true); self.cmd(Cmd::FocusView);
    }
    pub fn reload(&mut self) { let u = self.t().url.clone(); self.navigate(self.cur, &u, vec![], false); }
    pub fn hist_go(&mut self, back: bool) { self.travel(self.cur, if back { -1 } else { 1 }); }
    /// Atrás o adelante en el historial de una pestaña.
    fn travel(&mut self, i: usize, by: i32) {
        if let Some(l) = link() { let t = &self.tabs[i]; return l.send(t.id, t.page_gen, Out::Travel(by)); } let t = &mut self.tabs[i]; let to = t.pos as i64 + by as i64; if by == 0 || to < 0 || to >= t.hist.len() as i64 { return; } let (sy, q) = (t.sy, t.pos); t.hist[q].sy = sy; t.pos = to as usize; let Entry { url, sy, doc, token } = &t.hist[t.pos]; let (url, sy, doc, token) = (url.clone(), *sy, *doc, *token); t.sy = sy; t.keep = None;
        if doc != t.page_gen || t.here().is_none() || t.loading || doc == 0 { self.navigate(i, &url, vec![], false); return; } let from = std::mem::replace(&mut t.url, url);
        if let Some(a) = &mut t.away { a.url.clone_from(&t.url); let (id, g, to, m) = (t.id, a.gen_, a.proc_, In::Moved((t.url.clone(), token, from, sy))); self.split.send(to, id, g, m); if i == self.cur { self.show_url(); self.cmd(Cmd::Chrome); } return; } self.moved(i, token, from); if i == self.cur { self.js(i, 30); self.sync_scroll(); self.show_url(); self.cmd(Cmd::View); self.cmd(Cmd::Chrome); }
    }

    // ---------- pestañas ----------
    fn sleep(&mut self) { self.seen(self.cur, false); if let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()) { p.sleep(); } }
    pub fn select(&mut self, i: usize) {
        self.close_pop(); if i >= self.tabs.len() { return; } self.end_edit(); if self.cur != i { self.sleep(); } self.cur = i; self.hover.clear(); self.asked = false; if self.tabs[i].nap { let u = self.tabs[i].url.clone(); self.navigate(i, &u, vec![], false); } self.seen(i, !self.hidden); if self.ensure() { self.sync_scroll(); } self.show_url(); self.show_title(); self.cmd(Cmd::View); let home = self.t().url == HOME && !hands::touch(); self.cmd(if home { Cmd::FocusAddr } else { Cmd::FocusView });
    }
    /// Abre una página del propio navegador. Si ya está en una pestaña, va a ella y la pone al día.
    fn open_own(&mut self, url: &str) { match self.tabs.iter().position(|t| t.url == url) { Some(i) => { if i != self.cur { self.select(i); } self.navigate(i, url, vec![], false); } None => self.open(url, true) } }
    pub fn open(&mut self, url: &str, front: bool) {
        if let Some(l) = link() { let t = &self.tabs[self.cur]; self.asker = Default::default(); return l.send(t.id, t.page_gen, Out::Open((url.into(), front))); }
        if front { self.close_pop(); } let inside = self.leave_pop(); let at = (self.cur + 1).min(self.tabs.len()); let t = Tab { id: self.next_id, ..Default::default() }; self.next_id += 1; let first = self.tabs.is_empty(); if front && !first { self.end_edit(); self.sleep(); }
        self.tabs.insert(at, t); if front { self.cur = at; } self.navigate(at, url, vec![], true); if front || first { self.select(at); } self.cmd(Cmd::Chrome); if inside { self.enter_pop(); }
    }
    pub fn close(&mut self, i: usize) {
        if i == self.cur { self.close_pop(); } if i >= self.tabs.len() { return; } if self.tabs.len() == 1 { if !self.stay() { self.cmd(Cmd::Quit); } return; } self.end_edit(); self.shut_tab(i); let was = i == self.cur; self.tabs.remove(i); if i < self.cur || self.cur >= self.tabs.len() { self.cur -= 1; } if was { self.select(self.cur); } self.cmd(Cmd::Chrome); plat::trim();
    }

    // ---------- formularios ----------
    /// Lo que ha pulsado la persona, sin JavaScript de por medio: si falta algo, se le dice en vez de enviarlo.
    fn try_submit(&mut self, f: Id, by: Id) { if let Some(n) = self.t().page.as_mut().filter(|p| p.pdf.is_none()).and_then(|p| crate::check::first(p, f, by)) { return self.nag(n); } self.submit(self.cur, f, by); }
    fn submit(&mut self, i: usize, form: Id, by: Id) {
        if form == NONE { return; } let Some(p) = self.tabs.get_mut(i).and_then(|t| t.page.as_mut()) else { return }; if p.pdf.is_some() { return self.pdf_do(by); } self.signed(i, form); let Some(p) = self.tabs[i].page.as_mut() else { return }; let (cs, l) = (p.form_set(form), p.form_data(form, by)); let d = &p.dom; let said = |k: Atom, b: Atom| if by != NONE && d.has(by, b) { d.attr(by, b) } else { d.attr(form, k) }; let way = said(a!("enctype"), a!("formenctype")); let (post, parts) = (ieq(said(a!("method"), a!("formmethod")), b"post"), ieq(way, b"multipart/form-data"));
        // cada salto de línea, entero, lo haya escrito quien lo haya escrito
        let nl = |s: &str| if s.contains(['\r', '\n']) { s.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n") } else { s.to_string() }; let q = if post && ieq(way, b"text/plain") { l.iter().flat_map(|(k, v, _)| cs.bytes(&format!("{}={}\r\n", nl(k), nl(v)))).collect() } else { let mut q = String::new(); for (k, v, _) in &l { if !q.is_empty() { q.push('&'); } cs.percent(&nl(k), crate::url::in_form, true, &mut q); q.push('='); cs.percent(&nl(v), crate::url::in_form, true, &mut q); } q.into_bytes() };
        let home = d.doc_of(form); let mut act = p.link_of(form, said(a!("action"), a!("formaction"))); if act.is_empty() { act = p.url_of(home).into(); } let own = scheme(&p.url) == "about" && istarts(d.attr(form, a!("action")), b"about:"); if own { act = d.attr(form, a!("action")).text(); } if !own && !web(&act) { return; } if !p.csp_of(home).url("form-action", &act, false) { p.note("Formulario bloqueado: la propia web lo prohíbe (CSP).".into()); return; } let act = bare(&act).to_string(); let mut to = if by == NONE { String::new() } else { d.attr(by, a!("formtarget")).text() }; if to.is_empty() { to = d.attr(form, a!("target")).text(); } self.asks(i);
        if post { let mut q = if q.is_empty() { b" ".to_vec() } else { q }; if parts { self.js_do(i, |v| if let Some(b) = web::pack(v, form, by, cs) { q = b; }); } if q.len() > wire::FIT { if let Some(p) = &mut self.tabs[i].page { p.note("Formulario demasiado grande para mandarlo de una vez.".into()); } return; } if !self.aimed(i, form, &to, &act, &q) { self.navigate(i, &act, q, true); } } else { let u = format!("{}?{}", act.split('?').next().unwrap_or(""), q.text()); if !self.aimed(i, form, &to, &u, &[]) { self.navigate(i, &u, vec![], true); } }
    }
    /// El cuadro nativo se ha quedado sin el teclado.
    pub fn edit_blur(&mut self) { if self.talk_typing() { return; } if self.spot.is_some_and(|(x, y)| self.offer_at(x, y).is_some()) { return; }   /* va a elegir de la lista */ if !self.find_rest() { self.end_edit(); } }
    pub fn end_edit(&mut self) { if self.find_typing() || self.talk_typing() { return; } if let Some((to, id, g, n)) = self.split.edit.take() { self.offer_shut(); self.split.send(to, id, g, In::End(n)); self.cmd(Cmd::Edit(None)); return; } if self.edit.is_some() && self.behind() { self.in_pop(App::end_edit); return; } let Some(n) = self.edit.take() else { return }; if let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()) { if !p.has_js() { p.active = NONE; } } let was = std::mem::take(&mut self.edit_was); if was != self.typed { if let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()) { p.dom.used.insert(n, ()); p.layout_dirty = true; } self.js_do(self.cur, |v| web::tell(v, "change", Some(n), &[], &[])); } self.cmd(Cmd::Edit(None)); self.cmd(Cmd::View); }
    /// El cuadro nativo avisa de cada cambio de texto.
    // límite: el texto va derecho al marco y el clic pasa antes por la página de fuera, que dice dónde cae: a milisegundos uno de otro, el texto puede adelantarlo. Si se notara, que espere a que esa página conteste.
    #[cfg(test)] pub fn edit_text(&mut self, s: String) { let n = s.encode_utf16().count() as u32; self.edit_put(s, (n, n)); }
    /// ¿Se escribe en un campo de la página, y no en uno del navegador?
    pub fn page_typing(&self) -> bool { !self.find_typing() && !self.talk_typing() }
    /// Ha cambiado lo seleccionado en el cuadro.
    pub fn edit_sel(&mut self, at: (u32, u32)) { if !self.page_typing() { return; } if let Some((to, id, g, n)) = self.split.edit { return self.split.send(to, id, g, In::Nib((n, at))); } if self.behind() { self.in_pop(|a| a.edit_sel(at)); return; } if let (Some(n), Some(p)) = (self.edit, self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut())) { self.nib = at; p.ctl(n).at = [at.0, at.1]; } }
    /// Lo que hay ahora en un campo, puesto por la persona: el JavaScript, si lo hay, lo ve antes y puede no dejarlo. `keys`: con el teclado.
    pub(super) fn put(&mut self, n: Id, s: String, at: (u32, u32), keys: bool) {
        let i = self.cur; let Some(p) = self.t().page.as_mut() else { return }; p.touch(n); p.owed += 1; let stuck = Page::js(&mut self.t().page, |v| v.stuck()) == Some(true); if !stuck && self.js_do(i, |v| web::tell(v, "text", Some(n), &[&s], &[at.0 as f64, at.1 as f64, keys as u8 as f64])) { self.js(i, 30); } else if let Some(p) = self.t().page.as_mut() { p.owed = 0; p.put(n, s, [at.0, at.1]); } self.wrote(n);
    }
    pub fn edit_put(&mut self, s: String, at: (u32, u32)) {
        if self.talk_typing() { return self.talk_text(s); } if self.find_typing() { return self.find_text(s); }
        if let Some((to, id, g, n)) = self.split.edit { if s != self.typed { self.offer_shut(); if self.keys.field { self.keys.typed = Some((to, id, Instant::now())); } self.typed.clone_from(&s); self.acted = Some(Instant::now()); self.split.send(to, id, g, In::Text((n, s, at))); } return; } if self.behind() { self.in_pop(|a| a.edit_put(s, at)); return; } let (Some(n), Some(p)) = (self.edit, self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut())) else { return }; if s == self.typed { return; }
        self.typed.clone_from(&s); let s = if ieq(p.dom.attr(n, a!("type")), b"number") { s.replace(',', ".") } else if let Some(k) = when(&p.dom, n) { let v = crate::dates::guess(k, &s); if v == p.ctl(n).value { return; } v } else { s }; let list = p.dom.has(n, a!("list")); self.nib = at; self.hint_off(); self.acted = Some(Instant::now()); self.put(n, s, at, true); self.edit_seen(); if list || self.pick.is_some() { self.pick_open(n); }
    }
    pub fn edit_enter(&mut self) {
        if self.talk_typing() { self.talk_key(Key::Enter, 0); return; } if self.offer_take() { return; }
        if let Some((to, id, g, n)) = self.split.edit { self.acted = Some(Instant::now()); return self.split.send(to, id, g, In::Enter(n)); } if self.behind() { self.in_pop(App::edit_enter); return; } let Some(n) = self.edit else { return }; self.acted = Some(Instant::now()); if self.js_do(self.cur, |v| web::tell(v, "enter_key", Some(n), &[], &[])) { self.js(self.cur, 50); return; }
        self.end_edit(); self.cmd(Cmd::FocusView); if let Some(p) = &self.t().page { let f = p.dom.n[n].form; self.try_submit(f, NONE); }
    }
    /// Si un script ha movido, quitado o cambiado el campo en el que se escribe, el cuadro nativo va detrás.
    fn follow_edit(&mut self) {
        if self.behind() { return; } self.follow_caret(); let Some(n) = self.edit else { return }; let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()) else { return }; if !p.dom.attached(n) { self.edit = None; self.cmd(Cmd::Edit(None)); return; } if p.owed > 0 { return; } let day = when(&p.dom, n); let c = p.ctl(n); let mut at = (c.at[0], c.at[1]); let v = match day { None => c.value.clone(), Some(k) => { let same = crate::dates::guess(k, &self.typed) == c.value; let v = if same { self.typed.clone() } else { crate::dates::show(k, &c.value) }; at = if same { self.nib } else { (v.len() as u32, v.len() as u32) }; v } }; if v != self.typed || at != self.nib { self.typed.clone_from(&v); self.nib = at; self.cmd(Cmd::Retype(v, at)); }
        if let Some((x, y, ..)) = self.edit_box(n) { if (x, y) != self.edit_at { self.edit_at = (x, y); self.cmd(Cmd::Place(x, y)); } }
    }
    /// Edición con el control del sistema: portapapeles, teclados de otros idiomas y accesibilidad gratis.
    fn begin_edit(&mut self, n: Id) {
        if self.edit == Some(n) || self.behind() { return; } self.find_rest(); self.end_edit(); let Some((x, y, w, h)) = self.edit_box(n) else { return }; let t = self.t(); let Some(p) = &t.page else { return }; let d = &p.dom; if crate::dial::off(d, n) { return; } let text = p.ctls.get(&n).map_or(String::new(), |c| c.value.clone()); let text = when(d, n).map_or(text.clone(), |k| crate::dates::show(k, &text)); if self.pick.as_ref().is_some_and(|k| !k.is(n)) { self.pick_shut(); }
        let t = self.t(); let Some(p) = &t.page else { return }; let d = &p.dom; let st = &p.sty.v[p.sty.of[n as usize][0] as usize];
        let e = EditBox { x, y, w, h, text: text.clone(), multi: is!(d.n[n].tag, "textarea"), password: ieq(d.attr(n, a!("type")), b"password"), max: d.attr(n, a!("maxlength")).text().trim().parse().unwrap_or(0), lock: d.has(n, a!("readonly")), cue: (if st.hint != 0 { st.hint & 0xFF_FFFF } else { 0x75_7575 }, when(d, n).map_or_else(|| d.attr(n, a!("placeholder")).text().chars().take(300).collect(), |k| crate::dates::model(k).into())), font: font(st), fg: st.i.color & 0xFF_FFFF, bg: if st.bg >> 24 == 255 { st.bg & 0xFF_FFFF } else { 0xFF_FFFF }, login: keys::role(p, n) };
        if let Some(p) = &mut self.t().page { if !p.has_js() { p.active = n; } } self.edit = Some(n); self.edit_was = text.clone(); self.typed = text; if let Some(p) = &mut self.t().page { let c = p.ctl(n); self.nib = (c.at[0], c.at[1]); } self.edit_at = (x, y); self.cmd(Cmd::Edit(Some(Box::new(e))));
    }
    /// La página se mueve mientras se escribe. Con los dedos, el cuadro va detrás: cerrarlo escondería el teclado.
    fn edit_rolls(&mut self) { if !hands::touch() { self.end_edit(); } }
    /// Que se vea lo que se escribe: el teclado de la pantalla puede haberlo tapado.
    fn edit_seen(&mut self) {
        if self.edit.is_none() || self.behind() || !hands::touch() || !self.ensure() { return; } let Some((_, y, _, h)) = self.edit.and_then(|n| self.edit_box(n)) else { return };
        let (gap, vh) = (self.p(12.), self.vh); let by = if y < gap { y - gap } else { (y + h.min(vh / 2) + gap - vh).max(0) }; if by != 0 { let to = self.t().sy + by as f32; self.scroll_to(to.max(0.)); }
    }
    /// Dónde va el cuadro de un campo de texto.
    fn edit_box(&mut self, n: Id) -> Option<(i32, i32, i32, i32)> {
        let pad = self.p(4.); let t = self.t(); let p = t.page.as_ref()?; if p.style_dirty || p.layout_dirty { return None; } let [x, y, w, h] = p.lay.shown(&p.sty.v, n, [t.sx, t.sy], p.env.vh)?; let st = p.sty.v.get(p.sty.of.get(n as usize)?[0] as usize)?; let f = font(st); let eh = if is!(p.dom.n[n].tag, "textarea") { h as i32 - 2 * pad } else { f.asc + f.desc + 2 }; let left = (st.p[3].at(w) + st.bw[3]) as i32; let icon = if when(&p.dom, n).is_some() { pad * 5 } else { 0 };
        Some(((x - t.sx) as i32 + left, (y - t.sy + (h - eh as f32) / 2.) as i32, (w as i32 - 2 * left - icon).max(20), eh))
    }
    pub fn menu_pick(&mut self, k: usize) { if let Some(m) = self.hub.menu.take() { return self.ext_picked(m, k); } if self.behind() { self.in_pop(|a| a.menu_pick(k)); return; } if self.relay(In::Pick(k)) { return; } let Some((id, g, n)) = self.menu.take() else { return }; let t = self.t(); if t.id == id && t.page_gen == g { if let Some(o) = t.page.as_ref().and_then(|p| p.dom.options(n).get(k).copied()) { self.choose(n, vec![o]); } } self.cmd(Cmd::View); }
    /// La persona deja elegidas esas opciones de una lista.
    fn choose(&mut self, n: Id, l: Vec<Id>) { let Some(p) = self.t().page.as_mut().filter(|p| p.ticks(n) != l) else { return }; p.touch(n); p.choose(n, l); let i = self.cur; if self.js_do(i, |v| web::tell(v, "change", Some(n), &[], &[])) { self.js(i, 50); } self.cmd(Cmd::View); }
    /// Con las flechas: la siguiente o la anterior de la lista que tiene el foco. Dice si había una.
    fn next_option(&mut self, down: bool) -> bool {
        let Some(p) = &self.t().page else { return false }; let (d, n) = (&p.dom, p.active); if n == NONE || !d.attached(n) || !is!(d.n[n].tag, "select") || d.has(n, a!("disabled")) { return false; } let mut l: Vec<Id> = d.options(n).into_iter().filter(|&o| !d.has(o, a!("disabled"))).collect(); if !down { l.reverse(); }
        let at = p.ticks(n).first().and_then(|o| l.iter().position(|x| x == o)); let to = match at { Some(k) => l.get(k + 1), None => l.first() }; if let Some(&o) = to { let on = d.listy(n); self.choose(n, vec![o]); let i = self.cur; if on { self.js_do(i, |v| web::tell(v, "nearby", Some(o), &[], &[])); self.js(i, 20); } } true
    }
    pub fn click_node(&mut self, mut n: Id, new_tab: bool) {
        while n != NONE && n != DOC {
            let t = &mut self.tabs[self.cur]; let Some(p) = &mut t.page else { return }; let d = &p.dom; let ty = atom(d.attr(n, a!("type"))); let off = d.has(n, a!("disabled"));
            sw!(d.n[n].tag;
                "video" | "audio" => if d.has(n, a!("controls")) { let (x, y) = self.hub.spot; if let Some([bx, by, w, h]) = p.lay.shown(&p.sty.v, n, [t.sx, t.sy], p.env.vh) { let s = p.env.s; let (x, y) = (x as f32 + t.sx - bx, y as f32 + t.sy - by); let full = is!(d.n[n].tag, "video") && y > h - crate::media::BAR * s; if full && x > w - 34. * s { let to = if d.full == n { NONE } else { n }; let i = self.cur; self.full_want(i, to); } else { let w = if is!(d.n[n].tag, "video") { w - 32. * s } else { w }; p.player(n).tap(x, y, w, h, s); } } return; },
                "a" => if d.has(n, a!("href")) {
                    let h = d.attr(n, a!("href")).trim_ascii(); if let Some(u) = Tab::saves(p, n) { let name = p.dom.attr(n, a!("download")).text(); let i = self.cur; if u.starts_with("blob:") { if self.js_do(i, |v| web::save(v, &u, &name)) { self.js(i, 30); } } else { self.wants_save(i, name, u, None); } return; }
                    let own = scheme(&p.url) == "about" && (istarts(h, b"about:") || scheme(&h.text()) == net::EXT); let u = if own { h.text() } else { p.link_of(n, h) }; if p.pdf.is_some() && bare(&u) == bare(&p.url) { self.hop(self.cur, &u, true); return; } if !own && !web(&u) && !same_house(&u, &p.url) { return; }   // una web no puede abrir archivos ni páginas internas
                    let to = d.attr(n, a!("target")).text(); let blank = to == "_blank"; if (new_tab || blank) && !self.gesture() && self.tabs[self.cur].page.as_ref().is_some_and(|p| p.has_js()) { return; } self.asks(self.cur); if new_tab { self.open(&u, false); } else if blank { self.open(&u, true); } else if !self.aimed(self.cur, n, &to, &u, &[]) { self.navigate(self.cur, &u, vec![], true); } return;
                },
                "summary" => { let q = d.n[n].parent; if is!(d.n[q].tag, "details") { p.dom.toggle(q, a!("open")); p.style_dirty = true; self.cmd(Cmd::View); return; } },
                "input" => {
                    if off { return; }
                    sw!(ty; "checkbox" => { let on = p.ctl(n).checked; p.check(n, !on); },
                        "radio" => { p.pick_radio(n); },
                        "submit" | "image" => { let f = d.n[n].form; self.try_submit(f, n); return; }, "button" | "reset" | "range" => {}, "color" => { self.pick_open(n); return; }, "file" => { let (s, many, i) = (d.attr(n, a!("accept")).text(), d.has(n, a!("multiple")), self.cur); return self.wants_files(i, n, s, many); }, _ => { self.begin_edit(n); self.pick_open(n); }); self.cmd(Cmd::View); return;
                },
                "textarea" => { self.begin_edit(n); return; },
                "button" => { if !off && !is!(ty, "button" | "reset") { let f = d.n[n].form; self.try_submit(f, n); } return; },
                "option" => { let s = d.list_of(n); if s != NONE && d.listy(s) { if off || d.has(s, a!("disabled")) { return; } let mut l = vec![n]; if new_tab && d.has(s, a!("multiple")) { l = p.ticks(s); match l.iter().position(|&o| o == n) { Some(k) => { l.remove(k); } None => l.push(n) } } return self.choose(s, l); } },
                "select" => { if off || d.listy(n) { return; } let Some([x, y, _, h]) = p.lay.shown(&p.sty.v, n, [t.sx, t.sy], p.env.vh) else { return }; let sel = p.ticks(n); let items = d.options(n).iter().take(1000).map(|o| Item { text: d.text_of(*o).text().trim().to_string(), on: sel.contains(o), off: d.has(*o, a!("disabled")), ..Default::default() }).collect(); let c = Cmd::Menu { items, x: (x - t.sx) as i32, y: (y - t.sy + h) as i32 }; self.menu = Some((t.id, t.page_gen, n)); self.hub.menu = None; self.cmd(c); return; },
                "label" => { let f = match d.attr_opt(n, a!("for")) { Some(id) => { let id = exact(id); d.all(DOC).find(|&k| d.n[k].id == id) } None => d.all(n).find(|&k| is!(d.n[k].tag, "input" | "select" | "textarea")) }; if let Some(f) = f.filter(|&f| !is!(d.n[f].tag, "label")) { if is!(d.n[f].tag, "input" | "select" | "textarea" | "button") { self.click_node(f, false); } } return; },
                _ => {});
            n = self.t().page.as_ref().map_or(NONE, |p| p.dom.n[n].parent);
        }
    }

    /// Se ha pulsado un campo de archivos.
    fn wants_files(&mut self, i: usize, n: Id, accept: String, many: bool) { let t = &self.tabs[i]; if let Some(l) = link() { return l.send(t.id, t.page_gen, Out::Files((n, accept, many))); } let (to, url) = ((0, t.id, t.page_gen), t.url.clone()); self.page_picks(to, n, &accept, many, &url); }
    /// Los que ha elegido la persona llegan a su página. Si ya no es la que los pidió, se cierran.
    fn files_in(&mut self, i: Option<usize>, n: Id, l: Vec<wire::Chosen>) { let l = l.into_iter().filter_map(|(h, name, len, date)| Some((plat::given(h)?, name, len, date))).collect(); if let Some(i) = i { if self.js_do(i, |v| web::chosen(v, n, l)) { self.js(i, 50); } self.cmd(Cmd::View); } }
    /// La página de una pestaña quiere guardar algo.
    fn wants_save(&mut self, i: usize, name: String, url: String, made: Option<(String, Vec<u8>)>) { let t = &self.tabs[i]; if let Some(l) = link() { return l.send(t.id, t.page_gen, Out::Save((name, url, made))); } if let Some(p) = &t.page { let (u, public) = (p.url.clone(), p.public); self.page_saves((name, url, made), u, public); } }

    // ---------- ratón y teclado ----------
    fn node_at(&self, x: i32, y: i32) -> Id { let Some(t) = self.tabs.get(self.cur) else { return NONE }; match &t.page { Some(p) if !p.style_dirty && !p.layout_dirty => p.lay.hit(&p.sty.v, x as f32 + t.sx, y as f32 + t.sy, [t.sx, t.sy], p.env.vh), _ => NONE } }
    /// Botón del ratón hacia abajo: solo le interesa a los scripts.
    /// La persona acaba de hacer algo en la página de delante.
    fn met(&mut self) { self.acts += 1; self.acted = Some(Instant::now()); if let Some(t) = self.tabs.get_mut(self.cur) { if let Some(p) = &mut t.page { p.acted = true; t.hand = net::origin(&p.url); } } }
    pub fn press(&mut self, x: i32, y: i32, button: u8, m: Mods) {
        self.net.warm(); self.ate = false; if let Some((k, h)) = self.card_at(x, y) { if k == pick::PICK { self.ate = true; if button == 0 { self.pick_click(h); } } return; } self.pick_shut(); self.find_rest(); if self.behind() { if let Some((x, y)) = self.pop_at(x, y) { self.in_pop(|a| a.press(x, y, button, m)); return; } self.close_pop(); } if self.tabs.get(self.cur).is_some_and(|t| t.away.is_some()) { self.acted = Some(Instant::now()); self.act(1, x, y, button, m, 0.); return; } if self.cur >= self.tabs.len() || !self.ensure() { return; } let (n, i) = (self.node_at(x, y), self.cur); if self.inside(n, 1, x, y) { return; } if button == 0 && let Some((b, off)) = self.rail_at(n, x, y) { let t = self.t(); self.rail = Some((t.id, t.page_gen, b, off)); return; } self.met(); if let Some(p) = &mut self.t().page { p.dom.keyed = false; } if button == 0 { self.point(1, n); self.held = true; self.grip = None; self.hub.spot = (x, y); self.pull_at(x, y); }
        if self.js_do(i, |v| web::mouse(v, "down", n, x as f32, y as f32, &[button as f64, bits(m)])) { self.js(i, 50); } else if button == 0 { if let Some(p) = &mut self.t().page { let on = crate::dial::is(&p.dom, n); if on || crate::dial::is(&p.dom, p.active) { p.active = if on { n } else { NONE }; } } self.grab(n); if self.grip.is_none() { self.mark(n, m.shift); } }
    }
    /// El ratón, con el botón apretado, puede salirse de la página: ahí no hay nada debajo.
    fn under(&self, x: i32, y: i32) -> Id { if let Some(g) = self.grip { g.2 } else if self.held && (x < 0 || y < 0 || x >= self.vw || y >= self.vh) { NONE } else { self.node_at(x, y) } }
    /// Coge un deslizador por donde se acaba de pulsar.
    fn grab(&mut self, n: Id) {
        if !self.ensure() { return; } let (x, y) = self.hub.spot; let t = self.t(); let Some(off) = t.page.as_ref().and_then(|p| p.hold(n, (x as f32 + t.sx, y as f32 + t.sy), [t.sx, t.sy])) else { return };
        self.grip = Some((t.id, t.page_gen, n, off)); self.drag(x, y); if !self.held { self.grip = None; }   // si el guion ha tardado, puede que ya lo haya soltado
    }
    fn drag(&mut self, x: i32, y: i32) {
        let Some((id, g, n, off)) = self.grip else { return }; let t = self.t(); if (t.id, t.page_gen) != (id, g) { self.grip = None; return; }
        let (at, from) = ((x as f32 + t.sx, y as f32 + t.sy), [t.sx, t.sy]); if t.page.as_mut().is_some_and(|p| p.slide(n, at, from, off)) { self.slid(n, false); }
    }
    /// La persona ha movido un deslizador. `end`: y ya lo ha dejado ahí.
    fn slid(&mut self, n: Id, end: bool) { self.cmd(Cmd::View); let i = self.cur; if self.js_do(i, |v| web::tell(v, "slid", Some(n), &[], &[end as u8 as f64])) { self.js(i, 30); } }
    pub fn click(&mut self, x: i32, y: i32, button: u8, m: Mods) {
        if std::mem::take(&mut self.ate) { return; } let hit = self.card_at(x, y); if hit.is_none_or(|h| h.0 != past::TIPS) { self.tips_shut(); } if self.offers() && hit.is_none_or(|h| h.0 != keys::KEYS) { self.end_edit(); } if let Some((k, h)) = hit { if button == 0 { self.card_click(k, h); } return; } if self.behind() { if let Some((x, y)) = self.pop_at(x, y) { self.in_pop(|a| a.click(x, y, button, m)); } return; } if self.tabs.get(self.cur).is_some_and(|t| t.away.is_some()) { self.hub.spot = (x, y); self.acted = Some(Instant::now()); self.act(2, x, y, button, m, 0.); return; } if button == 0 && self.rail.take().is_some() { return; } self.point(1, NONE); if !self.ensure() { return; } let n = self.under(x, y); if self.inside(n, 2, x, y) { return; } let drag = button == 0 && self.pull_end(); if button == 0 { self.held = false; self.grip = None; } self.hub.spot = (x, y); self.met(); let tab = button == 1 || m.ctrl; let i = self.cur; if let Some(p) = &mut self.tabs[i].page { p.touch_boxes(n); } let stuck = Page::js(&mut self.tabs[i].page, |v| v.stuck()) == Some(true); if !stuck && self.js_do(i, |v| web::mouse(v, "click", n, x as f32, y as f32, &[button as f64, bits(m), if drag { 2. } else { tab as u8 as f64 }])) { self.js(i, 50); } else if drag {} else if button < 2 { self.click_node(n, tab); } else { self.ext_menu(n); }
    }
    pub fn mouse_move(&mut self, x: i32, y: i32) -> Cursor {
        self.spot = Some((x, y)); if let Some((k, h)) = self.card_at(x, y) { self.tips_over((k == past::TIPS).then_some(h)); self.offer_over((k == keys::KEYS).then_some(h)); if k == pick::PICK { if self.mouse != Some((x, y)) { self.mouse = Some((x, y)); self.cmd(Cmd::View); } return Cursor::Hand; } return Cursor::Arrow; } if self.behind() { return match self.pop_at(x, y) { Some((x, y)) => self.in_pop(|a| a.mouse_move(x, y)).unwrap_or(Cursor::Arrow), None => Cursor::Arrow }; } if self.act(0, x, y, 0, Mods::default(), 0.) { return self.cursor; } if self.rail.is_some() { self.rail_to(y); return Cursor::Arrow; } if self.tabs.get(self.cur).and_then(|t| t.page.as_ref()).is_some_and(|p| p.style_dirty || p.layout_dirty) { self.late = Some((x, y)); return self.cursor; } let n = self.under(x, y); self.late = None; self.mouse = Some((x, y)); self.hint_over(n, (x, y)); self.point(0, n); if self.inside(n, 0, x, y) { return Cursor::Arrow; } if self.cur < self.tabs.len() { self.js_do(self.cur, |v| if v.hears(&web::NOISY[..10]) { web::mouse(v, "move", n, x as f32, y as f32, &[0.]); }); } self.drag(x, y); self.pull_to(x, y);
        self.cursor = self.shape(n); self.cursor
    }
    /// El ratón (0) o la pulsación (1) están en otro elemento: lo que cambie por eso se vuelve a pintar.
    fn point(&mut self, k: usize, n: Id) { if self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()).is_some_and(|p| p.point(k, n)) { self.cmd(Cmd::View); } }
    /// Forma del puntero y dirección del enlace que hay debajo.
    fn shape(&mut self, n: Id) -> Cursor {
        let on = self.mouse.is_some_and(|(x, y)| self.rail_at(n, x, y).is_some()); let Some(p) = self.tabs.get(self.cur).and_then(|t| t.page.as_ref()).filter(|_| n != NONE && !on) else { return Cursor::Arrow }; let d = &p.dom; let own = p.sty.v.get(p.sty.of[n as usize][0] as usize).map_or(0, |s| s.i.cursor); let (mut u, mut hand) = (String::new(), own == Cursor::Hand as u8);
        for k in d.way(n) { if is!(d.n[k].tag, "a") && d.has(k, a!("href")) { u = p.link_of(k, d.attr(k, a!("href"))); hand = true; break; } hand |= is!(d.n[k].tag, "button" | "summary" | "label"); }
        let text = d.is_text(n) || (!hand && self.mouse.is_some_and(|(x, y)| { let t = &self.tabs[self.cur]; p.lay.over(&p.sty.v, x as f32 + t.sx, y as f32 + t.sy, [t.sx, t.sy], p.env.vh).1 })); if u != self.hover && !hands::touch() { self.hover = u; self.cmd(Cmd::View); } if own > Cursor::Text as u8 { CURSORS.iter().find(|c| c.0 as u8 == own).map_or(Cursor::Arrow, |c| c.0) } else if text { Cursor::Text } else if hand { Cursor::Hand } else { Cursor::Arrow }
    }
    pub fn mouse_leave(&mut self) { if self.relay(In::Leave(())) { let me = self.tabs[self.cur].id; self.into((me, 0), NONE, 0, 0, 0); return; } (self.mouse, self.late) = (None, None); self.hint_left(); self.point(0, NONE); self.point(1, NONE); if !self.hover.is_empty() { self.hover.clear(); self.cmd(Cmd::View); } }
    pub fn scroll_to(&mut self, y: f32) { if self.tabs.is_empty() || self.relay(In::ScrollTo(y)) { return; } let o = self.t().sy; self.hint_off(); self.pick_shut(); self.edit_rolls(); let t = self.t(); t.sy = y; t.keep = None; self.sync_scroll(); if self.t().sy != o { self.late = self.mouse; self.js_all(self.cur, |v| if v.hears(&["scroll"]) { v.hook_last("scroll", vec![]); } else { web::looked(v); }); self.follow_edit(); self.cmd(Cmd::ViewNow); } }
    pub fn wheel(&mut self, d: f32, m: Mods) { if self.talking() { return; } if self.behind() { self.in_pop(|a| a.wheel(d, Mods { ctrl: false, ..m })); return; } if self.tabs.is_empty() { return; } if m.ctrl { self.zoom_to(if d > 0. { self.zoom * 1.1 } else { self.zoom / 1.1 }); } else if self.act(3, 0, 0, 0, m, d) || self.late.or(self.mouse).is_some_and(|(x, y)| { let n = self.node_at(x, y); self.inside(n, 3, x, y) }) || self.turned(d, m) {} else { self.wheel_on(d, m); } }
    /// Se lo cuenta a la página, si le interesa. Si no se lo queda, lo dice (`Req::Wheel`).
    fn turned(&mut self, d: f32, m: Mods) -> bool { let Some((x, y)) = self.late.or(self.mouse) else { return false }; let i = self.cur; let n = self.node_at(x, y); if self.js_do_if(i, |v| v.hears(&["wheel"]), |v| web::mouse(v, "wheel", n, x as f32, y as f32, &[d as f64, bits(m)])) { self.js(i, 30); true } else { false } }
    fn wheel_on(&mut self, d: f32, m: Mods) { if self.roll(if m.shift { [-d * self.dpi * 0.9, 0.] } else { [0., -d * self.dpi * 0.9] }) {} else if m.shift { self.t().sx -= d; self.sync_scroll(); self.cmd(Cmd::View); } else { let was = self.t().sy; self.scroll_to(was - d * self.dpi * 0.9); self.spare(was, d, m); } }
    /// Desplaza lo que hay bajo el ratón, si tiene su propia barra.
    fn roll(&mut self, by: [f32; 2]) -> bool {
        self.ensure(); let Some((x, y)) = self.late.or(self.mouse) else { return false }; let vh = self.vh as f32; let t = self.t(); let (sx, sy) = (t.sx, t.sy); let Some(p) = &mut t.page else { return false }; if p.lay.rolls.is_empty() { return false; } let n = p.lay.hit(&p.sty.v, x as f32 + sx, y as f32 + sy, [sx, sy], vh); if n == NONE { return false; }
        let l: Vec<Id> = p.dom.way(n).collect(); let Some(n) = p.nudge(&l, by) else { return false }; self.edit_rolls(); self.late = self.mouse; self.rolled(self.cur, n); self.follow_edit(); self.cmd(Cmd::ViewNow); true
    }
    /// La caja que se desplaza por dentro y tiene ahí su barra, y a qué distancia de su principio se ha cogido.
    fn rail_at(&self, n: Id, x: i32, y: i32) -> Option<(Id, f32)> {
        let t = self.tabs.get(self.cur)?; let p = t.page.as_ref().filter(|p| n != NONE && !p.lay.rolls.is_empty())?; let s = p.env.s;
        p.dom.way(n).find_map(|n| { let b = p.lay.box_of(n)?; let (r, k) = (p.lay.rolls.get(&b)?, &p.lay.b[b]); if p.sty.v[k.st as usize].roll >> 6 != 0 { return None; } let (top, long) = r.thumb(s)?; let q = p.lay.shown(&p.sty.v, n, [t.sx, t.sy], p.env.vh)?;
            let (a, b) = (q[0] + k.bd[3] + r.size[0] - t.sx - x as f32, y as f32 + t.sy - q[1] - k.bd[0] - top); (a > 0. && a <= 10. * s && b >= 0. && b < long).then_some((n, b)) })
    }
    fn rail_to(&mut self, y: i32) {
        let Some((id, g, n, off)) = self.rail else { return }; if !self.ensure() { return; } let i = self.cur; let t = self.t(); if (t.id, t.page_gen) != (id, g) { self.rail = None; return; } let from = [t.sx, t.sy]; let Some(p) = &mut t.page else { return };
        let to = p.lay.box_of(n).and_then(|b| { let r = p.lay.rolls.get(&b)?; let (_, long) = r.thumb(p.env.s)?; let q = p.lay.shown(&p.sty.v, n, from, p.env.vh)?; Some((y as f32 + from[1] - q[1] - p.lay.b[b].bd[0] - off) / (r.size[1] - long).max(1.) * (r.full[1] - r.size[1])) });
        if to.is_some_and(|to| p.roll(n, [f32::NAN, to])) { self.end_edit(); self.rolled(i, n); self.cmd(Cmd::ViewNow); }
    }
    /// Avisa a los scripts de que se ha desplazado lo de dentro de un elemento.
    fn rolled(&mut self, i: usize, n: Id) { self.js_all(i, |v| if v.hears(&["scroll"]) { let e = crate::js::dom::node(v, n); v.hook("scroll", vec![e]); } else { web::looked(v); }); }
    pub fn set_zoom(&mut self, z: f32) {
        self.zoom = z.clamp(0.02, 40.); self.end_edit(); let t = self.t(); t.keep = None; if let Some(p) = &t.page { let k = if p.lay.h > 0. { t.sy / p.lay.h } else { 0. }; self.ensure(); let t = self.t(); t.sy = k * t.page.as_ref().map_or(0., |p| p.lay.h); self.sync_scroll(); } self.cmd(Cmd::View);
    }
    /// Teclas de la página, cuando no se está escribiendo. Si la página las escucha, decide ella.
    pub fn key(&mut self, k: Key, m: Mods) { self.stroke(k, m, 0); }
    /// `how`: 0 al pulsar, 1 si se repite por seguir pulsada, 2 al soltar.
    pub fn stroke(&mut self, k: Key, m: Mods, how: u8) {
        if self.talk_key(k, how) || (how == 0 && matches!(k, Key::Esc | Key::Tab) && self.pick_shut() && k == Key::Esc) { return; }
        if self.behind() { if k != Key::Esc { self.in_pop(|a| a.stroke(k, m, how)); } else if how == 0 { self.close_pop(); } return; } if self.tabs.is_empty() { return; } if how < 2 { self.acted = Some(Instant::now()); } if self.relay(In::Key((k, m, how))) { return; } self.hint_off(); self.met(); let ix = KEYS.iter().position(|e| e.0 == k); let (name, code, kc) = match (ix, k) { (Some(i), _) => (KEYS[i].1.to_string(), format!("{}{}", KEYS[i].1, if matches!(k, Key::Shift | Key::Ctrl) { "Left" } else { "" }), KEYS[i].2), (_, Key::Space) => (" ".into(), "Space".into(), 32), (_, Key::Char(c)) => (if m.shift { c.to_string() } else { c.to_ascii_lowercase().to_string() }, format!("{}{c}", if c.is_ascii_digit() { "Digit" } else { "Key" }), c as i32), (_, Key::Sign(c, vk)) => (if c == '\0' { "Dead".into() } else { c.to_string() }, match vk { 0x30..=0x39 => format!("Digit{}", vk as char), 0xBA => "Semicolon".into(), 0xBC => "Comma".into(), 0xBE => "Period".into(), 0xBF => "Slash".into(), 0xC0 => "Backquote".into(), 0xDB => "BracketLeft".into(), 0xDC => "Backslash".into(), 0xDD => "BracketRight".into(), 0xDE => "Quote".into(), 0xE2 => "IntlBackslash".into(), _ => String::new() }, vk as i32), _ => return };
        let pass = ix.unwrap_or(match k { Key::Space => KEYS.len(), Key::Char(c) => 100 + (c.to_ascii_uppercase() as usize).min(155), _ => 99 }) as i32 | (m.shift as i32) << 8 | (m.ctrl as i32) << 9; let i = self.cur; let here = self.t().page.as_ref().is_some_and(|p| p.active != NONE && p.dom.writing(p.active) != NONE); let tops = k == Key::Esc && self.t().page.as_ref().is_some_and(|p| !p.dom.tops.is_empty()); if self.js_do_if(i, |v| here || tops || v.hears(&["keydown", "keyup", "keypress"]), |v| web::tell(v, "key", None, &[&name, &code], &[kc as f64, bits(m), pass as f64, how as f64])) { self.js(i, 50); } else if how < 2 { self.scroll_key(pass); }
    }
    /// Lo que ha escrito la persona, letra a letra, cuando no hay ningún cuadro de texto abierto; o lo que ha pegado.
    pub fn typed(&mut self, s: String, paste: bool) { if self.talking() { return; }
        if s.is_empty() || s.len() > 1 << 20 { return; } if self.behind() { return self.in_pop(|a| a.typed(s, paste)).unwrap_or(()); } if self.tabs.is_empty() { return; } self.acted = Some(Instant::now()); if self.away() { self.relay(if paste { In::Paste(s) } else { In::Typed(s) }); return; }
        self.met(); let i = self.cur; let here = self.t().page.as_ref().is_some_and(|p| p.active != NONE && p.dom.writing(p.active) != NONE); if self.js_do_if(i, |v| here || (paste && v.hears(&["paste"])), |v| web::tell(v, if paste { "paste" } else { "typed" }, None, &[&s], &[])) { self.js(i, 50); }
    }
    /// Pega una imagen: un PNG, o un BMP tal como lo da Windows.
    pub fn pasted_pic(&mut self, b: Vec<u8>) {
        if self.talking() || self.tabs.is_empty() || b.is_empty() || b.len() > crate::net::BIG_MAX { return; } if self.behind() { return self.in_pop(|a| a.pasted_pic(b)).unwrap_or(()); } self.acted = Some(Instant::now()); if self.away() { self.relay(In::Pic(b)); return; }
        let i = self.cur; let here = self.t().page.as_ref().is_some_and(|p| p.active != NONE && p.dom.writing(p.active) != NONE); if !here && !self.t().page.as_mut().is_some_and(|p| p.vms().any(|(_, v)| v.hears(&["paste"]))) { return; } self.met();
        let b = if b.starts_with(b"BM") { let Some((w, h)) = crate::pics::size(&b) else { return }; let Some(px) = crate::pics::decode(&b, w as i32, h as i32) else { return }; let px: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect(); crate::board::png(w as usize, h as usize, &px) } else { b };
        if self.js_do(i, |v| { let b = crate::js::base::bytes_of(v, 1, &b); v.hook("pic", vec![b]); }) { self.js(i, 50); }
    }
    /// Guarda la página que se ve, tal como la da su sitio.
    fn save_page(&mut self) { let t = &self.tabs[self.cur]; let Some(u) = t.here().filter(|u| web(u)).map(String::from) else { return }; let public = !net::near_host(&net::host(&u)); self.fetch_save(u.clone(), u, public, String::new(), true); }
    /// Lo que una página dice a las otras de su sitio.
    fn pass_on(&mut self) {
        use crate::js::dom::{SAID, Said}; let l = SAID.take(); if l.is_empty() { return; } let of = |t: &Tab| t.page.as_ref().map(|p| (net::origin(&p.url), p.url.clone(), Rc::as_ptr(&p.store)));
        for (me, s) in l { let Some(from) = self.tabs.iter().find(|t| (t.id, t.page_gen) == me).and_then(of).filter(|f| f.0 != "null") else { continue }; for i in 0..self.tabs.len() {
            let t = &self.tabs[i]; if (t.id, t.page_gen) == me || of(t).is_none_or(|o| (&o.0, o.2) != (&from.0, from.2)) { continue; }
            self.js_do(i, |v| match &s { Said::Room(s) => { let s = v.new_str(s); v.hook("room", vec![s]); } Said::Kept(k, a, b) => if v.hears(&["storage"]) { let mut l: Vec<_> = [k, a, b].map(|s| s.as_ref().map_or(crate::js::heap::V::Null, |s| v.new_str(s))).to_vec(); l.push(v.new_str(&from.1)); v.hook("stored", l); } });
        } }
    }
    fn away(&self) -> bool { self.tabs.get(self.cur).is_some_and(|t| t.away.is_some()) }
    /// El cursor de escribir en la propia página, que lo dibuja la ventana.
    fn follow_caret(&mut self) {
        if self.away() || self.behind() { if self.caret.is_some() && (self.behind() || self.caret_by != self.aim()) { self.caret_to(None); } return; }
        let i = self.cur; if let Some((g, p)) = self.tabs.get(i).and_then(|t| Some((t.page_gen, t.page.as_ref()?))) { let now = (g, p.stir); if self.stirred != now { let told = self.stirred.0 == g || p.stir > 0; self.stirred = now; if told && self.js_do_if(i, |v| v.hears(&["selectionchange"]), |v| web::tell(v, "stirred", None, &[], &[])) { self.js(i, 10); } } }
        let (vw, vh) = (self.vw as f32, self.vh as f32); let now = self.tabs.get(self.cur).and_then(|t| t.page.as_ref().and_then(|p| p.caret).map(|[x, y, h]| (x - t.sx, y - t.sy, h))).filter(|c| c.0 >= 0. && c.0 <= vw && c.1 + c.2 > 0. && c.1 < vh).map(|c| (c.0 as i32, c.1 as i32, c.2.max(1.) as i32)); self.caret_to(now);
    }
    fn caret_to(&mut self, c: Option<(i32, i32, i32)>) { let c = c.map(|(x, y, h)| (x, y, h.clamp(1, 1 << 12))); if self.caret != c { self.caret = c; self.cmd(Cmd::Caret(c)); } }
    /// Con el tabulador, al siguiente (o al anterior) de los elementos que se pueden usar con el teclado.
    fn tab_to(&mut self, back: bool) {
        if !self.ensure() { return; } let t = self.t(); let Some(p) = &t.page else { return }; let d = &p.dom; let order = |n: Id| d.attr_opt(n, a!("tabindex")).and_then(|v| v.text().trim().parse::<i32>().ok());
        let modal = d.tops.iter().rev().find(|t| t.1 == 1).map(|t| t.0); let mut l: Vec<(i32, Id)> = d.every(DOC).filter(|&n| { let t = d.n[n].tag; let own = (is!(t, "a" | "area") && d.has(n, a!("href"))) || is!(t, "button" | "input" | "select" | "textarea" | "summary") || order(n).is_some() || (d.has(n, a!("contenteditable")) && d.writing(n) == n); own && modal.is_none_or(|m| d.up(n).any(|p| p == m)) && !d.has(n, a!("disabled")) && !ieq(d.attr(n, a!("type")), b"hidden") && order(n).is_none_or(|o| o >= 0) && p.lay.box_of(n).is_some_and(|b| p.sty.v[p.lay.b[b].st as usize].i.visible) }).map(|n| (order(n).filter(|&o| o > 0).unwrap_or(i32::MAX), n)).collect(); l.sort_by_key(|x| x.0); if l.is_empty() { return; }
        let i = l.iter().position(|x| x.1 == p.active); let n = l[match (i, back) { (Some(i), false) => (i + 1) % l.len(), (Some(0) | None, true) => l.len() - 1, (Some(i), true) => i - 1, _ => 0 }].1;
        let i = self.cur; if self.js_do(i, |v| web::tell(v, "tabbed", Some(n), &[], &[])) { self.js(i, 50); } else if let Some(p) = &mut self.t().page { p.active = n; p.dom.keyed = true; p.style_dirty = true; let text = p.dom.is_text(n); self.show_node(n); if text { self.begin_edit(n); } self.cmd(Cmd::View); }
    }
    /// Que se vea un elemento: si no está en pantalla, la página va hasta él.
    fn show_node(&mut self, n: Id) { if !self.ensure() { return; } let vh = self.vh as f32; let t = self.t(); let Some([_, y, _, h]) = t.page.as_ref().and_then(|p| p.lay.shown(&p.sty.v, n, [t.sx, t.sy], p.env.vh)) else { return }; if y < t.sy || y + h.min(vh) > t.sy + vh { let to = y - (vh - h.min(vh)) / 2.; self.scroll_to(to); } }
    fn js_do_if(&mut self, i: usize, when: impl FnOnce(&mut Vm) -> bool, f: impl FnOnce(&mut Vm)) -> bool { let mut did = false; self.js_do(i, |v| if when(v) { did = true; f(v); }); did }
    /// Lo que hace una tecla si la página no se la queda. `k`: cuál es, y 256 más con mayúsculas y 512 más con control.
    fn scroll_key(&mut self, k: i32) {
        let (k, shift, ctrl) = (k & 255, k & 256 != 0, k & 512 != 0); if self.edit.is_some() && k != KEYS.iter().position(|e| e.0 == Key::Tab).unwrap_or(0) as i32 { return; } if k > 100 { return match k as u8 - 100 { b'A' if ctrl => self.select_all(), b'C' if ctrl => self.copy(), _ => {} }; }
        let (y, line, page) = (self.t().sy, 40. * self.dpi, self.vh as f32 * 0.9); let k = KEYS.get(k as usize).map(|e| e.0).or((k as usize == KEYS.len()).then_some(Key::Space)); if k == Some(Key::Tab) { return if ctrl { } else { self.tab_to(shift) }; }
        if matches!(k, Some(Key::Up | Key::Down)) && !ctrl && self.next_option(k == Some(Key::Down)) { return; }
        if matches!(k, Some(Key::Enter | Key::Space)) && !ctrl { if let Some(p) = &self.t().page { let (d, n) = (&p.dom, p.active); if n != NONE && d.attached(n) { let t = d.n[n].tag; let ty = atom(d.attr(n, a!("type"))); let tick = is!(t, "input") && is!(ty, "checkbox" | "radio"); if is!(t, "button" | "summary") || (is!(t, "a") && k == Some(Key::Enter)) || (is!(t, "input") && is!(ty, "submit" | "button" | "reset" | "image" | "file" | "color")) || (tick && k == Some(Key::Space)) || (is!(t, "select") && k == Some(Key::Space)) { let i = self.cur; if self.js_do(i, |v| web::tell(v, "tap", Some(n), &[], &[])) { self.js(i, 50); } else { self.click_node(n, false); } return; } } } if k == Some(Key::Enter) { return; } }
        if let (Some(k), Some(p)) = (k, &mut self.t().page) { let n = p.active; if let Some(did) = p.dial_key(n, k) { if did { self.slid(n, true); } return; } }
        let vh = self.vh as f32; if let Some(p) = self.t().page.as_mut().filter(|p| p.lay.h < vh + 1.) {   // si la página no se mueve pero tiene dentro algo que sí, se mueve eso
            let by = match k { Some(Key::Up) => -line, Some(Key::Down) => line, Some(Key::PageUp) => -page, Some(Key::PageDown) => page, Some(Key::Space) => if shift { -page } else { page }, Some(Key::Home) => -1e9, Some(Key::End) => 1e9, _ => 0. };
            let big = p.lay.rolls.iter().filter(|r| r.1.can[1]).max_by(|a, b| (a.1.size[0] * a.1.size[1]).total_cmp(&(b.1.size[0] * b.1.size[1]))).map(|r| p.lay.b[*r.0].node); if let Some(n) = big.filter(|_| by != 0.) { if p.nudge(&[n], [0., by]).is_some() { self.rolled(self.cur, n); self.cmd(Cmd::ViewNow); } return; }
        }
        let to = match k { Some(Key::Up) => y - line, Some(Key::Down) => y + line, Some(Key::PageUp) => y - page, Some(Key::PageDown) => y + page, Some(Key::Space) => if shift { y - page } else { y + page }, Some(Key::Home) => 0., Some(Key::End) => 1e9, _ => return }; self.scroll_to(to); self.spare(y, ((y - to) / (self.dpi * 0.9)).clamp(-page, page), Mods::default());
    }
    /// Atajos generales; dice si la tecla ya está atendida.
    pub fn shortcut(&mut self, k: Key, m: Mods) -> bool {
        if self.tabs.is_empty() { return false; } let n = self.tabs.len();
        match (k, m.ctrl, m.alt) {
            (Key::Esc, ..) if self.talking() => { self.talk_key(k, 0); } (Key::Esc, ..) if self.is_tied() => self.untie(), (Key::Esc, ..) if self.full_.by() => self.full_off(), (Key::F11, ..) => self.full_key(),
            (Key::Left, false, true) => self.hist_go(true), (Key::Right, false, true) => self.hist_go(false), (Key::Char('D'), false, true) | (Key::F6, ..) | (Key::Char('L'), true, false) => { if self.whole() { self.full_key(); } self.cmd(Cmd::FocusAddr); } (Key::F12, ..) => self.open_console(), (Key::Char('F'), true, false) => self.find_open(), (Key::Char('P'), true, false) => self.print(), (Key::F3, ..) | (Key::Char('G'), true, false) => self.find_go(m.shift), (Key::Enter, ..) if self.find_typing() => self.find_go(m.shift), (Key::Esc, ..) if self.find.is_some() => { self.find_shut(); self.cmd(Cmd::FocusView); }, (Key::F5, ..) | (Key::Char('R'), true, false) => self.reload(),
            (Key::Char('T'), true, false) if m.shift => self.reopen(), (Key::Char('N'), true, false) => self.setup(if m.shift { 5 } else { 4 }), (Key::Char('B'), true, false) if m.shift => self.shelf_flip(), (Key::Char('S'), true, false) => self.save_page(), (Key::Char('M'), true, false) => self.hush_tab(self.cur), (Key::Char('T'), true, false) => self.blank(), (Key::Char('D'), true, false) => self.star(), (Key::Char('H'), true, false) => self.open_own("about:historial"), (Key::Char('J'), true, false) => self.open_own("about:descargas"), (Key::Char('W') | Key::F4, true, false) => self.close(self.cur), (Key::Tab, true, false) => self.select((self.cur + if m.shift { n - 1 } else { 1 }) % n),
            (Key::Plus, true, false) => self.zoom_to(self.zoom * 1.1), (Key::Minus, true, false) => self.zoom_to(self.zoom / 1.1), (Key::Char('0'), true, false) => self.zoom_to(1.), (Key::Char('9'), true, false) => self.select(n - 1), (Key::Char(c @ '1'..='8'), true, false) => self.select((c as usize - '1' as usize).min(n - 1)), _ => return false,
        }
        true
    }
    pub fn resize(&mut self, win_w: i32, vw: i32, vh: i32) { self.win_w = win_w; self.full_sized(); if (vw, vh) != (self.vw, self.vh) { self.close_pop(); let keys = vw == self.vw && hands::touch(); self.vw = vw; self.vh = vh; if keys { self.edit_seen(); } else { self.end_edit(); } self.cmd(Cmd::View); } self.cmd(Cmd::Chrome); }
    pub fn set_dpi(&mut self, d: f32) { self.dpi = d; }

    // ---------- barra ----------
    /// Lo que queda de barra a la izquierda del botón del menú.
    pub fn bar_w(&self) -> i32 { self.win_w - self.p(36.) }
    /// Sitio del cuadro de la dirección y su fuente.
    pub fn addr_box(&self) -> ([i32; 4], Rc<Font>) { let f = font_at(font_family(b"system-ui"), self.p(14.), 400, false); let h = f.asc + f.desc; if self.phone() { return (self.phone_addr(h), f); } let x = self.p([128., 146., 212.][self.seal as usize]); ([x, self.tab_h() + self.p(6.) + (self.p(30.) - h) / 2, (self.bar_w() - x - self.p(132.) - self.btns_w()).max(10), h], f) }
    pub fn chrome_click(&mut self, x: i32, y: i32, middle: bool) {
        let had = self.hub.pop.as_ref().map(|p| p.host.clone()); self.close_pop(); self.bar_hush(); if self.tabs.is_empty() { return; } if self.phone() { return self.phone_click(x); } let (p, xf) = (|v: f32| self.p(v), x as f32);
        if y < self.tab_h() { let (tw, x0) = (self.tab_w(), p(6.) as f32); let i = ((xf - x0) / tw).floor().max(0.) as usize; if i < self.tabs.len() { if middle || self.crossed(i) && xf > x0 + (i + 1) as f32 * tw - p(28.) as f32 { self.close(i); } else if self.hush_at(i, xf) { self.hush_tab(i); } else { self.select(i); self.tab_grab(i, x); } } else if xf < x0 + self.tabs.len() as f32 * tw + p(36.) as f32 { self.blank(); } return; } if y >= p(78.) { return self.shelf_click(x, y, middle); } if middle { return; }
        let (w, right) = (self.bar_w(), |v: f32| self.p(v));
        if x >= w { self.main_menu(); } else if x < p(40.) { self.hist_go(true); } else if x < p(74.) { self.hist_go(false); } else if x < p(108.) { if self.t().loading { self.stop(); } else { self.reload(); } } else if x > w - right(40.) { self.open_own("about:extensiones"); } else if x > w - right(92.) { self.shield(); } else if self.star_at().is_some_and(|s| x >= s[0] && x < s[1]) { self.star(); } else if let Some((e, edge)) = self.btn_at(x) { if had.as_ref() != Some(&e.host) { self.ext_press(&e, edge); } }
    }
    /// Deja de cargar: la pestaña vuelve a ser, en todo, la página que se está viendo.
    fn stop(&mut self) { self.halt(self.cur); }
    fn halt(&mut self, i: usize) { self.cancel(i); let t = &mut self.tabs[i]; t.gen_ += 1; t.loading = false; t.next = None; t.due = None; if let Some(u) = t.here() { t.url = u.into(); let g = t.page_gen; if let Some(k) = t.hist.iter().rposition(|h| h.doc == g && h.url == t.url) { t.pos = k; } } if i == self.cur { self.show_url(); } self.cmd(Cmd::Chrome); }
    /// Lo que iba a ser una página era un archivo: la pestaña se queda como estaba. Si era nueva y no tenía nada, sobra.
    fn back_off(&mut self, i: usize) {
        let k = self.tabs[i].pos; self.halt(i); let n = self.tabs.len(); let t = &mut self.tabs[i]; if t.here().is_some() { if k > t.pos && k + 1 == t.hist.len() { t.hist.pop(); } } else if n > 1 { self.close(i); } else { self.navigate(i, HOME, vec![], false); }
    }
    /// Activa o desactiva el bloqueador en la web que se está viendo.
    pub fn shield(&mut self) { let h = net::host(&self.t().url); if h.is_empty() { self.open_own("about:bloqueador"); return; } self.guard.ready(); self.guard.adb.toggle(&h, !self.bar.private); self.reload(); }
    pub fn paint_chrome(&mut self) -> Option<&Canvas> {
        let (w, ch, h, tw) = (self.win_w.max(1), self.chrome_h(), self.tab_h(), self.tab_w()); if self.chrome.as_ref().is_none_or(|c| c.w != w || c.h != ch) { self.chrome = None; self.chrome = Canvas::new(w, ch); } let mut c = self.chrome.take()?; if self.phone() { self.paint_phone(&mut c); self.chrome = Some(c); return self.chrome.as_ref(); } let p = |v: f32| self.p(v) as f32; let (wf, bf) = (w as f32, self.bar_w() as f32);
        let (ui, ic) = (font_family(b"system-ui"), font_family(plat::ICONS)); let (f, fi) = (font_at(ui, self.p(12.), 400, false), font_at(ic, self.p(14.), 400, false)); let hf = h as f32; c.no_clip(); c.fill(0., 0., wf, hf, C_BG); c.fill(0., hf, wf, ch as f32, C_TAB);
        self.paint_tabs(&mut c); self.paint_spots(&mut c);
        c.text(&fi, p(14.) + self.tabs.len() as f32 * tw, p(6.) + (hf - p(6.) - p(14.)) / 2., "\u{E710}", C_DIM, 0.); let by = hf + p(14.); let t = self.tabs.get(self.cur); let (bk, fw, ld) = t.map_or((false, false, false), |t| (t.pos > 0, t.pos + 1 < t.hist.len(), t.loading));
        c.text(&fi, p(14.), by, "\u{E72B}", if bk { C_TXT } else { C_OFF }, 0.); c.text(&fi, p(48.), by, "\u{E72A}", if fw { C_TXT } else { C_OFF }, 0.); c.text(&fi, p(82.), by, if ld { "\u{E711}" } else { "\u{E72C}" }, C_TXT, 0.); c.text(&fi, bf - p(30.), by, "\u{EA86}", C_TXT, 0.); c.text(&fi, bf + p(6.), by, "\u{E712}", C_TXT, 0.);
        let (on, n) = t.and_then(|t| t.page.as_ref().map(|p| (p.filter, p.blocked)).or(t.away.as_ref().map(|a| (a.filter, a.blocked)))).unwrap_or_default(); c.text(&fi, bf - p(84.), by, "\u{EA18}", if on { C_ON } else { C_OFF }, 0.); if on && n > 0 { c.text(&f, bf - p(66.), hf + (p(42.) - (f.asc + f.desc) as f32) / 2., &n.min(999).to_string(), C_DIM, 0.); }
        c.rrect(p(114.), hf + p(6.), bf - p(114.) - p(94.) - self.btns_w() as f32, p(30.), &[p(14.); 4], C_BG, None); if self.seal == 2 { c.text(&f, p(128.), hf + (p(42.) - (f.asc + f.desc) as f32) / 2., &loc("No es segura"), C_BAD, 0.); } else if self.seal == 1 { c.text(&fi, p(125.), by, "\u{E72E}", C_DIM, 0.); } if let Some([x, _]) = self.star_at() { let on = self.starred(); c.text(&fi, x as f32 + p(8.), by, if on { "\u{E735}" } else { "\u{E734}" }, if on { C_ON } else { C_DIM }, 0.); } self.paint_btns(&mut c); self.chrome = Some(c); self.chrome.as_ref()
    }
    /// Pinta por franjas: 1-2 MB de lienzo en lugar de una pantalla entera (hasta 30 MB en 4K).
    #[cfg(test)] pub fn paint_view(&mut self, blit: &mut dyn FnMut(&Canvas, i32, i32)) { self.paint_rows([0, i32::MAX], blit); }
    /// Las filas de la ventana donde hay cajas de cristal (`backdrop-filter`).
    fn panes(&self) -> Option<[i32; 2]> {
        let t = self.tabs.get(self.cur)?; let p = t.page.as_ref().filter(|p| p.sty.glassy)?; let vh = self.vh as f32;
        p.lay.b.0.iter().filter(|k| k.node != NONE && { let s = &p.sty.v[k.st as usize]; !s.glass.is_empty() && s.i.alpha > 0. }).filter_map(|k| p.lay.shown(&p.sty.v, k.node, [t.sx, t.sy], p.env.vh)).map(|[_, y, _, h]| [y - t.sy, y - t.sy + h]).filter(|r| r[0] < vh && r[1] > 0. && r[1] > r[0]).map(|r| [r[0].floor() as i32, r[1].ceil() as i32]).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }
    /// Pinta la página en tiras; solo las que tocan esas filas.
    pub fn paint_rows(&mut self, on: [i32; 2], blit: &mut dyn FnMut(&Canvas, i32, i32)) {
        const SH: i32 = 192; let t0 = Instant::now(); self.asked = false; let full = std::mem::take(&mut self.full); let (w, h) = (self.vw.max(1), self.vh); let mut ok = self.ensure(); let part = self.part.take().filter(|_| !full && self.split.part); let fresh = self.tabs.get(self.cur).and_then(|t| t.page.as_ref()).is_none_or(|p| p.fresh); let pic = self.picture(); self.fit_pop(); if self.strip.as_ref().is_none_or(|c| c.w != w) { self.strip = None; self.strip = Canvas::new(w, SH); } let Some(mut c) = self.strip.take() else { return }; let f = font_at(font_family(b"system-ui"), self.p(12.), 400, false);
        let tip: String = if self.hover.chars().count() > 120 { self.hover.chars().take(117).chain("...".chars()).collect() } else { self.hover.clone() }; let all = [on[0].max(0), on[1].min(h)]; let [mut y, mut end] = part.filter(|_| ok && !fresh && pic.is_none()).map_or(all, |r| [all[0].max(r[0].floor() as i32), all[1].min(r[1].ceil() as i32)]);   // en las demás filas sigue lo de antes
        // Una caja de cristal necesita tener ya pintado todo lo que lleva debajo: esas filas van de una vez.
        let glass = if ok && pic.is_none() { self.panes() } else { None }; let glass = glass.filter(|g| g[0] < end && g[1] > y); let mut sh = SH; if let Some(g) = glass { y = y.min(g[0]).max(all[0]); end = end.max(g[1]).min(all[1]); if let Some(b) = Canvas::new(w, (end - y).max(SH)) { sh = end - y; self.strip = Some(c); c = b; } }
        // Lo dibujado en 3D se trae antes de pintar: una web que cambia el tamaño del lienzo en cada imagen lo deja en blanco hasta entonces.
        if let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()).filter(|p| ok && !p.drawing()) { for (n, b) in &mut p.im.boards { if p.lay.box_of(*n).is_some() { b.present(); if [y, end] == [0, h] { b.rows = None; } } } }
        while y < end {
            let n = sh.min(end - y); c.h = n;
            if let Some(f) = &pic { f(&mut c, y); } else if ok { let t = &mut self.tabs[self.cur]; if let Some(p) = &mut t.page { if catch_unwind(AssertUnwindSafe(|| { paint_page(p, &mut c, t.sx, t.sy, y as f32); if !p.nest.is_empty() { App::carve(p, &mut c, t.sx, t.sy, y); } })).is_err() { self.broken(); ok = self.ensure(); [y, end] = all; continue; } } } else { c.no_clip(); c.fill(0., 0., w as f32, n as f32, 0xFFFF_FFFF); }
            if !tip.is_empty() && y + n > h - self.p(24.) { c.no_clip(); let tw = f.width(&tip) + self.p(16.) as f32; let t = (h - self.p(22.) - y) as f32; c.fill(0., t, tw, t + self.p(22.) as f32, C_BG); c.text(&f, self.p(8.) as f32, t + self.p(3.) as f32, &tip, C_TXT, 0.); for y in t.max(0.) as i32..n { for q in c.row(y, 0, (tw as i32 + 1).min(w)) { *q &= 0xFF_FFFF; } } }   // encima de esto no se ve ningún marco
            self.paint_hint(&mut c, y, n); self.paint_bar_tip(&mut c, y, n); self.paint_pick(&mut c, y, n); self.paint_pop(&mut c, y, n); self.paint_cards(&mut c, y, n); self.paint_find(&mut c, y, n); self.paint_offer(&mut c, y, n); self.paint_talk(&mut c, y, n); self.paint_tips(&mut c, y, n); self.paint_full(&mut c, y, n); blit(&c, y, n); y += n;
        } c.h = SH; self.painted();
        self.in_pop(|a| { a.want_images(); if let Some(p) = &mut a.t().page { p.fresh = false; } }); if self.strip.is_none() { self.strip = Some(c); } if ok { self.want_images(); let much = crate::page::PIXELS.load(std::sync::atomic::Ordering::Relaxed) > crate::page::PIXELS_MAX / 3; if let Some(p) = &mut self.t().page { p.fresh &= on[0] > 0 || on[1] < h; if much { p.im.shed(); } } self.js_all(self.cur, web::looked); }
        if let Some((x, y)) = self.late.take() { let c = self.mouse_move(x, y); self.cmd(Cmd::Shape(c)); } self.paint_at = Instant::now() + (t0.elapsed() * 3).max(Duration::from_millis(12));   // los cambios de un script no ocupan más de una cuarta parte del tiempo en pintar
    }

    /// navegador --shot <url> <salida.bmp> [ancho] [alto] [desplazamiento]: captura sin ventana, para pruebas.
    pub fn shot(&mut self, url: &str, file: &str, at: f32) -> i32 {
        let t0 = Instant::now(); let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.; self.once = true; self.guard.ready(); let lists = ms(t0); let t0 = Instant::now(); self.open(url, true); let mut quiet = 0;
        while t0.elapsed() < Duration::from_secs(20) {
            if let Ok(r) = self.net.rx.recv_timeout(Duration::from_millis(5)) { self.net.inflight -= (r.part < 2) as usize; if std::env::var_os("NAV_RED").is_some() { eprintln!("{:.0} ms {:?} {} {} {} B {}", ms(t0), r.req.kind, r.req.url, r.status, r.body.len(), r.error); } self.on_response(r); } let t = self.t(); if t.next.is_some() && t0.elapsed() > Duration::from_secs(4) { self.hurry(); } let idle = self.run().is_none_or(|d| d > Duration::from_millis(300)); if let Some(p) = &mut self.t().page { p.fresh = false; } self.asked = false;
            let t = self.t(); if t.page.is_some() && !t.loading { self.rehide(); self.ensure(); if at > 0. { self.t().sy = at; self.sync_scroll(); } if self.t().css <= 0 { self.want_images(); } if self.net.inflight == 0 && idle { quiet += 1; if quiet > 2 { break; } } else { quiet = 0; } }
        }
        let load = ms(t0); let x = Instant::now(); self.tidy(); let tidy = ms(x); let (w, h) = (self.vw, self.vh); let rules = self.guard.adb.bytes(); let t = self.t(); let sy = t.sy; let Some(p) = &mut t.page else { return 1 }; p.style_dirty = true; let x = Instant::now(); p.update(); let both = ms(x); p.layout_dirty = true; let x = Instant::now(); p.update(); let lay = ms(x);
        let Some(mut c) = Canvas::new(w, h) else { return 1 }; paint_page(p, &mut c, 0., sy, 0.); let x = Instant::now(); paint_page(p, &mut c, 0., sy, 0.); let paint = ms(x); let px = &c.px; let size = px.len() as u32 * 4;
        let mut b = vec![]; b.extend(b"BM"); for v in [54 + size, 0, 54, 40, w as u32, (-h) as u32, 1 | 32 << 16, 0, size, 0, 0, 0, 0] { b.extend(v.to_le_bytes()); } for v in px { b.extend((*v | 0xFF00_0000).to_le_bytes()); } if std::fs::write(file, b).is_err() { return 1; } let mb = |v: usize| v as f64 / 1048576.;
        plat::print(&format!("titulo: {}\nalto: {:.0}  listas: {lists:.0} ms  carga: {load:.0} ms  estilos: {:.1} ms  maquetacion: {lay:.1} ms  pintado: {paint:.1} ms  limpieza: {tidy:.1} ms\nbloqueadas: {}  ocultaciones: {} nombres, {} B de CSS\nmemoria privada: {:.1} MB (DOM {:.1}, estilos {:.1}, cajas {:.1}, reglas {:.1}, JavaScript {:.1})\n",
            p.title.chars().take(100).collect::<String>(), p.lay.h, both - lay, p.blocked, p.hide.len(), p.injected.len(), mb(plat::private_bytes()), mb(p.dom.bytes()), mb(p.sty.bytes()), mb(p.lay.bytes()), mb(rules), mb(p.js.as_ref().map_or(0, |v| v.h.bytes)))); if self.verbose() { let i = self.cur; if let Some(s) = Page::js(&mut self.tabs[i].page, |v| v.sizes()) { plat::print(&format!("  {s}\n")); } let p = self.tabs[self.cur].page.as_ref().unwrap(); plat::print(&format!("  imágenes {:.1} MB, privada tras recoger {:.1} MB\n", mb(p.im.bytes()), mb(plat::private_bytes()))); if let Some(v) = &p.js { plat::print(&format!("  fase {}, {} objetos, en espera: {}\n", v.d.phase, v.h.objs.len(), v.d.pending())); } for l in p.js.as_ref().map_or(&p.log, |v| &v.log).iter().chain(&self.ext_log()) { plat::print(&format!("  > {}\n", l.replace('\n', " ").chars().take(300).collect::<String>())); } } 0
    }
    /// En las capturas la red va en otro hilo, igual que en la ventana va en otro proceso: sin eso no hay conexiones abiertas.
    pub fn net_near(&mut self) { self.net.far(Box::new(|| { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); std::thread::spawn(move || crate::net::serve((Box::new(r1), Box::new(w2)))); Some((Box::new(r2), Box::new(w1))) })); }
    /// En las capturas, enseñar también lo que escriben los scripts en la consola.
    fn verbose(&self) -> bool { std::env::var_os("NAV_CONSOLA").is_some() }
    /// Tamaño de la ventana en las capturas y pruebas.
    pub fn set_size(&mut self, w: i32, h: i32) { self.win_w = w; self.vw = w; self.vh = h; }
}
