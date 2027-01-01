//! Donde la ventana la pone el sistema (Android, Mac y iPhone). Su lado, en el idioma de cada uno, cuenta lo que pasa y hace lo que se le pide; aquí, el resto.
use super::desk::{Desk, Ev, Glass};
use super::nest;
use crate::app::{App, CURSORS, Cursor, Key, Mods};
use crate::paint::Canvas;
use crate::plat::lent;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Lo que se le pide al sistema: qué, un número y un texto. Los mismos números están en `Nexo.java` y en `Comun.swift`.
pub mod ask {
    pub const TITLE: i32 = 1; /** qué cursor: su puesto en `CURSORS` */ pub const CURSOR: i32 = 2; pub const COPY: i32 = 3; /** sin que quede en el historial del portapapeles */ pub const SECRET: i32 = 4; pub const PASTE: i32 = 5; pub const FULL: i32 = 6; pub const TIE: i32 = 7; pub const FLASH: i32 = 8;
    /** el teclado de la pantalla: 0 fuera, 1 dentro y 2 para algo secreto */ pub const KEYS: i32 = 9; /** dónde se está escribiendo */ pub const CARET: i32 = 10; pub const QUIT: i32 = 11; /** a un lado, sin cerrarse */ pub const LEAVE: i32 = 12; /** elegir archivos: el texto, si pueden ser varios, de qué tipo y para quién */ pub const PICK: i32 = 13; pub const PROVE: i32 = 14; pub const VIEW: i32 = 15; pub const REVEAL: i32 = 16; pub const SETUP: i32 = 17; /** poner la versión nueva: dónde empieza dentro del archivo, y cuál es */ pub const RENEW: i32 = 18;
}
static EVS: Mutex<Option<Sender<Ev>>> = Mutex::new(None);
/// Lo que mide la ventana.
static SIZE: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];
fn tell(e: Ev) { if let Some(t) = &*EVS.lock().unwrap_or_else(|e| e.into_inner()) { let _ = t.send(e); super::wake(); } }
type Done = Box<dyn FnOnce(String) + Send>;
/// Lo preguntado a la persona que aún no ha contestado.
static JOBS: Mutex<Vec<(i32, Done)>> = Mutex::new(vec![]);
fn job(what: i32, text: &str, done: Done) -> bool { static LAST: AtomicI32 = AtomicI32::new(0); let n = LAST.fetch_add(1, Relaxed) + 1; JOBS.lock().unwrap_or_else(|e| e.into_inner()).push((n, done)); super::ask(what, n, text); true }
/// Lo elegido llega luego, separado por ceros.
pub fn choose(many: bool, kinds: &str, who: &str, done: Done) -> bool { job(ask::PICK, &format!("{}\n{kinds}\n{who}", many as u8), done) }
pub fn prove(done: Box<dyn FnOnce(bool) + Send>) -> bool { job(ask::PROVE, &crate::say::say("Abrir mis contraseñas"), Box::new(move |s| done(s == "1"))) }
/// La versión nueva, que la ponga el sistema. Contesta algo solo si no ha podido.
#[cfg(target_os = "android")] pub fn install(at: usize, f: &std::path::Path, done: Done) { job(ask::RENEW, &format!("{at}\n{}", f.to_string_lossy()), done); }
pub fn reveal(f: &std::path::Path) { super::ask(ask::REVEAL, 0, &f.to_string_lossy()); }
/// Un documento nuestro, con lo que tenga el sistema para eso.
pub fn view(f: &std::path::Path) { super::ask(ask::VIEW, 0, &f.to_string_lossy()); }

/// Lo que cuenta el sistema: qué ha pasado, tres números, otro con decimales y un texto. Se apunta y se vuelve enseguida.
pub fn heard(what: i32, a: i32, b: i32, c: i32, d: f32, text: &[u8]) {
    let s = || String::from_utf8_lossy(text).into_owned(); let m = |n: i32| Mods { ctrl: n & 1 > 0, alt: n & 2 > 0, shift: n & 4 > 0 };
    tell(match what {
        1 => { SIZE[0].store(a, Relaxed); SIZE[1].store(b, Relaxed); Ev::Size(a, b, d) } 2 => Ev::Move(a, b), 3 => Ev::Leave, 4 => Ev::Down(a, b, (c & 255) as u8, m(c >> 8)), 5 => Ev::Up(a, b, (c & 255) as u8, m(c >> 8)), 6 => Ev::Wheel(d, m(c)), 7 => Ev::Key(key(a, &s()), m(c), b as u8, (!text.is_empty()).then(s)), 8 => Ev::Text(s(), a != 0), 9 => Ev::Rub(a.max(0) as u32), 10 => Ev::Paste(s()), 11 => Ev::Pic(text.into()), 12 => Ev::Focus(a != 0), 13 => Ev::Shown(a != 0), 14 => Ev::Close, 15 => Ev::Shove(a, b), 16 => Ev::Go(a != 0), 17 => Ev::Touch((c & 255) as u8, c >> 8, a, b),
        18 => { super::NIGHT.store(a != 0, Relaxed); Ev::Night } 19 => Ev::Open(s()), 20 => Ev::Back, 21 => { let mut l = JOBS.lock().unwrap_or_else(|e| e.into_inner()); let Some(k) = l.iter().position(|j| j.0 == a) else { return }; let j = l.swap_remove(k).1; drop(l); return j(s()); } _ => return,
    });
}
/// Las teclas, numeradas como en la web (`keyCode`): cada sistema las pone así.
fn key(n: i32, text: &str) -> Option<Key> {
    Some(match n { 8 => Key::Back, 9 => Key::Tab, 13 => Key::Enter, 16 => Key::Shift, 17 => Key::Ctrl, 27 => Key::Esc, 32 => Key::Space, 33 => Key::PageUp, 34 => Key::PageDown, 35 => Key::End, 36 => Key::Home, 37 => Key::Left, 38 => Key::Up, 39 => Key::Right, 40 => Key::Down, 46 => Key::Del, 114 => Key::F3, 115 => Key::F4, 116 => Key::F5, 117 => Key::F6, 122 => Key::F11, 123 => Key::F12, 187 => Key::Plus, 189 => Key::Minus, 48..=57 | 65..=90 => match text.chars().next() { Some(c) if !c.is_alphanumeric() && !c.is_control() => Key::Sign(c, n as u8), _ => Key::Char(n as u8 as char) }, _ => Key::Sign(text.chars().next()?, n.clamp(0, 255) as u8) })
}

/// Lo que se ve, entero: el sistema cambia de lienzo cuando quiere y hay que poder darle lo que le falte.
#[derive(Default)] struct View { px: Vec<u32>, w: i32, h: i32, new: Option<[i32; 4]>, shape: Option<Cursor> }
impl Glass for View {
    fn put(&mut self, c: &Canvas, [fx, fy]: [i32; 2], [x, y, w, h]: [i32; 4]) {
        let s = [SIZE[0].load(Relaxed), SIZE[1].load(Relaxed)]; if s != [self.w, self.h] { [self.w, self.h] = s; self.px = vec![]; self.px = vec![0xFF1B_1C1F; s[0].max(0) as usize * s[1].max(0) as usize]; self.new = None; }
        let (fx, fy) = (fx - x.min(0), fy - y.min(0)); let (w, h) = ((w + x.min(0)).min(c.w - fx).min(self.w - x.max(0)), (h + y.min(0)).min(c.h - fy).min(self.h - y.max(0))); let (x, y) = (x.max(0), y.max(0)); if w < 1 || h < 1 { return; }
        for r in 0..h { let (o, t) = (((fy + r) * c.w + fx) as usize, ((y + r) * self.w + x) as usize); self.px[t..t + w as usize].copy_from_slice(&c.px[o..o + w as usize]); } let n = [x, y, x + w, y + h]; self.new = Some(self.new.map_or(n, |o| [o[0].min(n[0]), o[1].min(n[1]), o[2].max(n[2]), o[3].max(n[3])]));
    }
    fn flush(&mut self) { if let Some(r) = self.new.take() { super::show(&self.px, self.w, self.h, r); } }
    fn title(&mut self, t: &str) { super::ask(ask::TITLE, 0, t); } fn cursor(&mut self, c: Cursor) { if self.shape.replace(c) != Some(c) { super::ask(ask::CURSOR, CURSORS.iter().position(|k| k.0 == c).unwrap_or(0) as i32, ""); } }
    fn copy(&mut self, t: &str, secret: bool) { super::ask(if secret { ask::SECRET } else { ask::COPY }, 0, t); } fn paste(&mut self) { super::ask(ask::PASTE, 0, ""); } fn full(&mut self, on: bool) { super::ask(ask::FULL, on as i32, ""); } fn tie(&mut self, on: bool) { super::ask(ask::TIE, on as i32, ""); } fn flash(&mut self) { super::ask(ask::FLASH, 0, ""); }
    fn keyboard(&mut self, k: Option<bool>) { super::ask(ask::KEYS, k.map_or(0, |s| 1 + s as i32), ""); } fn caret(&mut self, [x, y, w, h]: [i32; 4]) { super::ask(ask::CARET, 0, &format!("{x} {y} {w} {h}")); } fn leave(&mut self) { super::ask(ask::LEAVE, 0, ""); }
}
/// ¿Viene detrás otro igual, más al día? Si la ventana va con retraso, de los pasos de un dedo o del ratón solo importa dónde están ahora: dichos todos de golpe, parecería que van rapidísimo.
fn late(e: &Ev, next: Option<&Ev>) -> bool { match (e, next) { (Ev::Move(..), Some(Ev::Move(..))) => true, (Ev::Touch(1, a, ..), Some(Ev::Touch(1, b, ..))) => a == b, _ => false } }
/// Arranca el navegador en su hilo, aparte del que atiende a la persona, y vuelve.
pub fn start(dir: PathBuf, touch: bool, private: bool, open: Option<String>) -> bool { let (tx, rx) = channel(); *EVS.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx); std::thread::Builder::new().name("plume".into()).stack_size(16 << 20).spawn(move || live(dir, touch, private, open, rx)).is_ok() }
fn live(dir: PathBuf, touch: bool, private: bool, open: Option<String>, rx: Receiver<Ev>) -> Option<()> {
    let mac = cfg!(target_os = "macos"); if mac && !crate::renew::start(&dir) { crate::renew::redo(); super::ask(ask::QUIT, 0, ""); return None; }
    let bell = super::bell()?; let ring = bell.as_raw_fd(); let _ = std::fs::create_dir_all(&dir); let (a, b) = std::os::unix::net::UnixStream::pair().ok()?; let (at, loan) = (dir.clone(), open.as_deref().and_then(lent::Loan::new));
    std::thread::Builder::new().stack_size(1 << 20).spawn(move || nest::attend(&at, a, loan)).ok()?; let mut hand = nest::Hand::new(b)?; crate::kept::by(hand.scribe(&dir)); *crate::net::LENDER.lock().unwrap() = Some(hand.lender()); crate::paint::keep_index(&dir);
    let mut app = App::new(&dir, false); if private { app.go_private(); } app.split_by(Box::new(hand)); let first = loop { match rx.recv().ok()? { Ev::Size(w, h, d) if w > 0 && h > 0 => break Ev::Size(w, h, d), _ => {} } };
    let mut d = Desk::new(app, Box::new(View::default()), touch); d.on(first); d.act(|a| a.begin(open.as_deref())); let mut next = d.run(); d.act(App::warm);
    while !d.gone { let on = super::wait(&[ring], next); let mut m = rx.try_recv().ok(); while let Some(e) = m { m = rx.try_recv().ok(); if !late(&e, m.as_ref()) { d.on(e); if d.gone { break; } } } if on[0] && super::rung(&bell) { d.on(Ev::Net); } next = d.run().map(|t| t.min(Duration::from_secs(3600))); }
    d.act(App::bye); if mac { crate::renew::finish(&dir); } super::ask(ask::QUIT, 0, ""); Some(())
}
