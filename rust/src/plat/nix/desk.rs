//! La ventana donde el sistema solo da un sitio en el que pintar: reparte teclas, ratón y dedos, y dibuja los cuadros de texto, los menús y la barra de desplazamiento.
//! Cada sistema pone debajo su `Glass` y va contando lo que pasa con `Ev`.
use super::pen::{Go, Pen};
use crate::app::{App, Cmd, Cursor, Item, Key, Mods, hands};
use crate::paint::{Canvas, font_at, font_family};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

pub trait Glass {
    /** enseña un trozo de ese lienzo, desde `from`, en ese sitio de la ventana: x, y, ancho y alto */ fn put(&mut self, c: &Canvas, from: [i32; 2], at: [i32; 4]); /** ya está todo */ fn flush(&mut self) {}
    fn title(&mut self, _: &str) {} fn cursor(&mut self, _: Cursor) {} /** al portapapeles; lo secreto, sin dejar rastro */ fn copy(&mut self, _: &str, _secret: bool) {} /** pide lo que haya: llega después, como `Ev::Paste` o `Ev::Pic` */ fn paste(&mut self) {}
    fn full(&mut self, _: bool) {} fn tie(&mut self, _: bool) {} fn flash(&mut self) {} /** enseña o esconde el teclado de la pantalla; si lo que se escribe es secreto */ fn keyboard(&mut self, _: Option<bool>) {} /** dónde está el cursor de escribir */ fn caret(&mut self, _: [i32; 4]) {} /** a un lado, sin cerrarse */ fn leave(&mut self) {}
}
/// Lo que pasa fuera. Las medidas, en puntos de la pantalla; los botones: 0 el principal, 1 el del medio y 2 el otro.
#[derive(Debug)] pub enum Ev { Size(i32, i32, f32), Move(i32, i32), Leave, Down(i32, i32, u8, Mods), Up(i32, i32, u8, Mods), /** hacia arriba, positivo; 120 es una muesca */ Wheel(f32, Mods), /** la tecla, si está en la lista, y lo que escribe; cómo: 0 al pulsar, 1 repetida y 2 al soltar */ Key(Option<Key>, Mods, u8, Option<String>), /** lo que compone el teclado, y si ya es definitivo */ Text(String, bool), /** borrar letras de antes del cursor, como hacen los teclados de los móviles */ Rub(u32), Paste(String), Pic(Vec<u8>), Focus(bool), Shown(bool), Close, Net, /** el ratón cogido por un juego: cuánto se ha movido */ Shove(i32, i32), Go(bool), /** un dedo: 0 se apoya, 1 se mueve, 2 se levanta y 3 se anula; cuál, y dónde */ Touch(u8, i32, i32, i32), Night, Open(String), /** el botón o el gesto de volver, de los móviles */ Back }
#[derive(Clone, Copy, PartialEq, Debug)] enum On { View, Addr, Edit }
#[derive(Clone, Copy, PartialEq)] enum Drag { No, View, Tab, Addr, Edit, /** a cuánto del borde de la barra se ha cogido */ Rail(i32) }
struct Level { l: Vec<usize>, r: [i32; 4], on: Option<usize>, /** lo que ocupa todo, y cuánto se ha corrido si no cabe */ all: i32, off: i32 }
/// El menú abierto. `mine`: es el de un cuadro de texto, no de la aplicación.
struct Menu { items: Vec<Item>, lv: Vec<Level>, mine: bool, /** se ha abierto con el botón apretado: soltarlo no elige */ born: Instant }
/// El dedo que manda: dónde se apoyó y cuándo, por dónde va, si ya arrastra, y a qué velocidad.
struct Finger { id: i32, from: (i32, i32), at: (i32, i32), t: Instant, last: Instant, drag: bool, v: f32, side: bool, done: bool, /** es cosa de la página */ web: bool }
pub struct Desk { pub app: App, pub glass: Box<dyn Glass>, w: i32, h: i32, dpi: f32, /** en un móvil o una tableta: sin barra al lado, y con las cosas más grandes */ pub touch: bool, on: On, addr: Pen, at: [i32; 4], edit: Option<(Pen, i32, i32)>, told: (u32, u32), blur: bool, menu: Option<Menu>, bar: (i32, i32, i32), bare: bool, drag: Drag, fresh: bool, hit: (i32, i32, Option<Instant>, u8), caret: Option<(i32, i32, i32)>, lit: bool, beat: Instant, mouse: (i32, i32), inside: bool, chrome: bool, view: Option<[i32; 2]>, over: bool, top: i32, keys: Option<bool>, finger: Option<Finger>, pinch: Option<(i32, (i32, i32), f32)>, fling: Option<(f32, Instant)>, pub gone: bool }
/** en vez de cuántos toques seguidos: se ha quedado pulsado */ const HELD: u8 = 99; const BLINK: Duration = Duration::from_millis(530); const BG: u32 = 0xFF1B_1C1F; const ROW: u32 = 0xFF3C_3F46; const TXT: u32 = 0xFFE6_E6E6; const DIM: u32 = 0xFF80_838A; const EDGE: u32 = 0xFF46_4951;
impl Desk {
    pub fn new(mut app: App, glass: Box<dyn Glass>, touch: bool) -> Desk {
        if touch { app.handheld(); } let f = app.addr_box().1; Desk { app, glass, w: 0, h: 0, dpi: 1., touch, on: On::View, addr: Pen::new("", f, TXT, BG, 10, 10), at: [0; 4], edit: None, told: (0, 0), blur: false, menu: None, bar: (0, 1, 0), bare: false, drag: Drag::No, fresh: false, hit: (0, 0, None, 0), caret: None, lit: true, beat: Instant::now(), mouse: (0, 0), inside: false, chrome: true, view: Some([0, i32::MAX]), over: false, top: 0, keys: None, finger: None, pinch: None, fling: None, gone: false }
    }
    /// Usa la aplicación y después ejecuta lo que haya pedido.
    pub fn act<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> Option<R> { let a = &mut self.app; let r = catch_unwind(AssertUnwindSafe(|| { let r = f(a); a.sync(); r })).ok(); for c in std::mem::take(&mut self.app.cmds) { self.exec(c); } r }
    fn p(&self, v: f32) -> i32 { (v * self.dpi).round() as i32 }
    fn rail(&self) -> i32 { if self.touch || self.bare { 0 } else { self.p(14.) } }
    fn vw(&self) -> i32 { (self.w - self.rail()).max(1) } fn vh(&self) -> i32 { (self.h - self.top).max(0) }
    fn place(&mut self) {
        self.app.wide(self.w); self.top = self.app.chrome_h(); let (w, vw, vh) = (self.w, self.vw(), self.vh()); self.act(|a| a.resize(w, vw, vh)); let still = self.on != On::Addr; if still { self.addr_turn(true); } let ([x, y, w, h], f) = self.app.addr_box(); self.at = [x, y, w, h]; self.addr.size(w, h, f); if still { self.addr_turn(false); } self.chrome = true; self.dirty(0, i32::MAX);
    }
    fn dirty(&mut self, a: i32, b: i32) { self.view = Some(self.view.map_or([a, b], |v| [v[0].min(a), v[1].max(b)])); }
    /// La dirección, entera mientras tiene el teclado y como quepa cuando no.
    fn addr_turn(&mut self, on: bool) { let s = self.addr.text(); if let Some(s) = self.app.addr_turn(&s, on) { self.addr.set(&s, if on { None } else { Some((0, 0)) }); self.chrome = true; } }
    fn focus(&mut self, to: On) { if self.on == to { return; } let was = std::mem::replace(&mut self.on, to); (self.lit, self.beat) = (true, Instant::now()); self.over = true; if was == On::Edit { self.blur = true; } if was == On::Addr { self.act(App::addr_blur); self.addr_turn(false); self.chrome = true; } if to == On::Addr { self.addr_turn(true); self.chrome = true; } }
    fn exec(&mut self, c: Cmd) {
        match c {
            Cmd::View | Cmd::ViewNow => self.dirty(0, i32::MAX), Cmd::Rows(a, b) => self.dirty(a, b), Cmd::Chrome => self.chrome = true, Cmd::Bar => self.place(), Cmd::Full(on, bare) => { self.bare = bare; self.glass.full(on); self.place(); } Cmd::Tie(on) => self.glass.tie(on),
            Cmd::Title(s) => self.glass.title(&s), Cmd::Addr(s) => { let s = if self.on == On::Addr { s } else { self.app.addr_fit(&s) }; self.addr.set(&s, if self.on == On::Addr { None } else { Some((0, 0)) }); self.chrome = true; } Cmd::FocusAddr => { self.focus(On::Addr); self.addr.all(); } Cmd::FocusView => self.focus(On::View), Cmd::FocusEdit => if self.edit.is_some() { self.focus(On::Edit); },
            Cmd::Hand(c) => { let m = Mods { ctrl: true, ..Default::default() }; if self.edit.is_some() { self.focus(On::Edit); self.edited(Some(Key::Char(c)), m, None); } else { self.focus(On::View); self.act(|a| a.stroke(Key::Char(c), m, 0)); if c == 'V' { self.glass.paste(); } } }
            Cmd::Caret(c) => { if let Some((_, y, h)) = self.caret { self.dirty(y, y + h); } self.caret = c; (self.lit, self.beat, self.over) = (true, Instant::now(), true); }
            Cmd::Place(x, y) => if let Some(e) = &mut self.edit { (e.1, e.2) = (x, y); self.over = true; self.dirty(0, i32::MAX); }, Cmd::Retype(s, at) => if let Some(e) = &mut self.edit { e.0.set(&s, Some(at)); self.told = e.0.sel(); self.over = true; },
            Cmd::Scroll(h, page, pos) => if self.bar != (h, page, pos) { self.bar = (h, page, pos); self.over = true; },
            Cmd::Edit(None) => { self.edit = None; if self.on == On::Edit { self.on = On::View; } if self.drag == Drag::Edit { self.drag = Drag::No; } self.dirty(0, i32::MAX); }
            Cmd::Edit(Some(e)) => {
                let mut p = Pen::of(&e); self.told = (u32::MAX, 0); self.over = true; let (x, y, t, _) = self.hit; let (dx, dy) = (x - e.x, y - self.top - e.y); let near = t.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) && dx > -40 && dx < e.w + 40 && dy > -40 && dy < e.h + 40; p.all();
                if self.on != On::Addr { self.on = On::Edit; (self.lit, self.beat) = (true, Instant::now()); if near { let i = p.at(dx.clamp(0, e.w - 1), dy.clamp(0, e.h - 1)); p.touch(i, false); self.hit.2 = None; if self.drag == Drag::View { self.drag = Drag::Edit; } } }   // una página no le quita el teclado a quien escribe una dirección; el cursor va donde ha pulsado
                self.edit = Some((p, e.x, e.y)); self.keys = None; self.tell(); if near && self.hit.3 == HELD { self.hit.3 = 0; self.edit_menu(x, y); }
            }
            Cmd::Menu { items, x, y } => { let right = x >= self.vw(); let (x, y) = (x, y + self.top); self.open_menu(items, x, y, right, false); }
            Cmd::Shape(c) => if self.inside { self.glass.cursor(c); }, Cmd::Copy(s) => self.glass.copy(&s, false), Cmd::CopySecret(s) => self.glass.copy(&s, true), Cmd::Flash => self.glass.flash(), Cmd::Quit => { self.gone = true; }
        }
    }
    /// Si ha cambiado lo seleccionado en el cuadro, se le dice a la página.
    fn tell(&mut self) { let Some(s) = self.edit.as_ref().map(|e| e.0.sel()) else { return }; if s != self.told { self.told = s; self.act(|a| a.edit_sel(s)); } }
    fn wrote(&mut self) { let Some((t, s)) = self.edit.as_ref().map(|e| (e.0.text(), e.0.sel())) else { return }; self.told = s; self.over = true; self.act(|a| a.edit_put(t, s)); }
    fn addressed(&mut self) { self.chrome = true; let t = self.addr.text(); self.act(|a| { a.net.warm(); a.addr_text(&t); }); }
    /// Una tecla en un cuadro de texto: si ha cambiado lo escrito.
    fn edited(&mut self, k: Option<Key>, m: Mods, text: Option<String>) {
        let addr = self.on == On::Addr; let Some(p) = (if addr { Some(&mut self.addr) } else { self.edit.as_mut().map(|e| &mut e.0) }) else { return }; let (c, s) = (m.ctrl && !m.alt, m.shift); let mut new = false; (self.lit, self.beat, self.over) = (true, Instant::now(), true);
        match k {
            Some(Key::Char('A')) if c => p.all(), Some(Key::Char(k @ ('C' | 'X'))) if c => if let Some(t) = p.picked() { if k == 'X' { new = p.rub(true, false); } self.glass.copy(&t, false); }, Some(Key::Char('V')) if c => self.glass.paste(), Some(Key::Char('Z')) if c => new = p.undo(s), Some(Key::Char('Y')) if c => new = p.undo(true),
            Some(Key::Left) => p.go(Go::Left, s, c), Some(Key::Right) => p.go(Go::Right, s, c), Some(Key::Up) if p.multi => p.go(Go::Up, s, false), Some(Key::Down) if p.multi => p.go(Go::Down, s, false), Some(Key::Home) => p.go(if c { Go::Top } else { Go::Home }, s, false), Some(Key::End) => p.go(if c { Go::Bottom } else { Go::End }, s, false),
            Some(k @ (Key::PageUp | Key::PageDown)) if p.multi => for _ in 0..8 { p.go(if k == Key::PageUp { Go::Up } else { Go::Down }, s, false); }, Some(Key::Back) => new = p.rub(true, c), Some(Key::Del) => new = p.rub(false, c), Some(Key::Enter) if p.multi => new = p.put("\n"), _ => if let Some(t) = text.filter(|_| !c) { new = p.put(&t); }
        }
        if addr { self.chrome = true; if new { self.addressed(); } } else if new { self.wrote(); } else { self.tell(); }
    }
    fn key(&mut self, k: Option<Key>, m: Mods, how: u8, text: Option<String>) {
        if self.menu.is_some() { if how < 2 { self.menu_key(k); } return; } if how < 2 && k.is_some_and(|k| self.act(|a| a.shortcut(k, m)) == Some(true)) { return; }
        match self.on {
            On::View => { if let Some(k) = k { self.act(|a| a.stroke(k, m, how)); } if how == 2 { return; } if k == Some(Key::Char('V')) && m.ctrl && !m.alt { self.glass.paste(); } else if let Some(t) = text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control) && (!m.ctrl || m.alt)) { self.act(|a| a.typed(t, false)); } }
            On::Addr => if how < 2 { match k { Some(Key::Enter) => { let s = self.addr.text(); self.act(|a| a.go(&s)); } Some(Key::Esc) => { self.act(|a| { a.tips_shut(); a.show_url(); }); self.focus(On::View); } Some(k @ (Key::Up | Key::Down)) => if let Some(Some(s)) = self.act(|a| a.tips_move(k == Key::Down)) { self.addr.set(&s, None); self.chrome = true; }, _ => self.edited(k, m, text) } },
            On::Edit => {
                let (page, multi) = (self.app.page_typing(), self.edit.as_ref().is_some_and(|e| e.0.multi)); let sent = |s: &mut Desk| { if let Some(k) = k { s.act(|a| a.stroke(k, m, how)); } };
                match k { Some(Key::Enter) if !multi => { if how < 2 { self.act(App::edit_enter); } return; } Some(Key::Tab) => { if how < 2 { self.act(|a| a.stroke(Key::Tab, m, how)); } return; } Some(Key::Esc) => { if page { if how < 2 && self.act(App::offer_esc) != Some(true) { sent(self); } } else if how < 2 { self.act(App::end_edit); self.focus(On::View); } return; }
                    Some(k @ (Key::Up | Key::Down)) if !multi => { if how == 2 || self.act(|a| a.offer_move(k == Key::Down)) != Some(true) { if page { sent(self); } } return; } _ => if page { sent(self); } }
                if how < 2 && self.on == On::Edit { self.edited(k, m, text); }
            }
        }
    }
    fn typed(&mut self, s: String, done: bool) {
        (self.lit, self.beat, self.over) = (true, Instant::now(), true); match self.on { On::View => if done && !s.is_empty() { self.act(|a| a.typed(s, false)); }, On::Addr => if self.addr.compose(&s, done) { self.addressed(); }, On::Edit => if self.edit.as_mut().is_some_and(|e| e.0.compose(&s, done)) { self.wrote(); } }
    }
    fn pasted(&mut self, s: String) { let s = s.replace("\r\n", "\n"); match self.on { On::View => { self.act(|a| a.typed(s, true)); } On::Addr => if self.addr.put(&s.trim().replace('\n', " ")) { self.addressed(); }, On::Edit => { if self.app.page_typing() { let s = s.clone(); self.act(|a| a.typed(s, true)); } if self.edit.as_mut().is_some_and(|e| e.0.put(&s)) { self.wrote(); } } } }

    // ---------- ratón ----------
    fn in_addr(&self, x: i32, y: i32) -> bool { let [l, t, w, h] = self.at; let k = self.p(7.); self.top > 0 && x >= l - k && x < l + w + k && y >= t - k && y < t + h + k }
    fn in_edit(&self, x: i32, y: i32) -> bool { self.edit.as_ref().is_some_and(|(p, l, t)| y >= self.top && x >= *l && x < l + p.w && y - self.top >= *t && y - self.top < t + p.h) }
    /// Alto y sitio de lo que se coge en la barra de desplazamiento, dentro de ella.
    fn thumb(&self) -> Option<(i32, i32)> { let (all, page, pos) = self.bar; let h = self.vh(); if all <= page || h < 20 || self.rail() == 0 { return None; } let t = (h as i64 * page as i64 / all as i64).max(self.p(28.) as i64) as i32; Some((t.min(h), ((h - t) as i64 * pos as i64 / (all - page) as i64) as i32)) }
    fn down(&mut self, x: i32, y: i32, b: u8, m: Mods) {
        if self.menu.is_some() { let inside = self.menu_at(x, y).is_some(); if !inside { self.menu = None; self.all(); } return; } let (ox, oy, t, n) = self.hit; let again = t.is_some_and(|t| t.elapsed() < Duration::from_millis(420)) && (x - ox).abs() < 5 && (y - oy).abs() < 5 && b == 0; self.hit = (x, y, Some(Instant::now()), if again { n + 1 } else { 1 });
        if self.in_addr(x, y) { let was = self.on == On::Addr; self.focus(On::Addr); let i = self.addr.at(x - self.at[0], y - self.at[1]); if b == 0 { self.drag = Drag::Addr; self.fresh = !was; if self.hit.3 == 2 { self.addr.grab(i); } else if self.hit.3 > 2 { self.addr.all(); } else { self.addr.touch(i, m.shift); } } else if b == 2 && !was { self.addr.all(); } self.chrome = true; return; }
        if y < self.top { if b < 2 { self.act(|a| a.chrome_click(x, y, b == 1)); if self.app.tab_held() { self.drag = Drag::Tab; } } return; }
        if x >= self.vw() { if let Some((h, at)) = self.thumb().filter(|_| b == 0) { let v = y - self.top; if v >= at && v < at + h { self.drag = Drag::Rail(v - at); } else { let by = self.bar.1 as f32 * if v < at { -0.9 } else { 0.9 }; self.act(|a| if let Some(y) = a.tabs.get(a.cur).map(|t| t.sy) { a.scroll_to(y + by) }); } } return; }
        let vy = y - self.top; if self.in_edit(x, y) {
            self.focus(On::Edit); if b == 2 { return; } if self.app.page_typing() { self.act(|a| a.press(x, vy, 0, m)); } let n = self.hit.3; if let Some((p, l, t)) = &mut self.edit { self.drag = Drag::Edit; let i = p.at(x - *l, vy - *t); if n == 2 { p.grab(i); } else if n > 2 { p.all(); } else { p.touch(i, m.shift); } (self.lit, self.beat, self.over) = (true, Instant::now(), true); } self.tell(); return;
        }
        if b == 0 { self.focus(On::View); self.drag = Drag::View; } self.act(|a| a.press(x, vy, b, m));
    }
    fn up(&mut self, x: i32, y: i32, b: u8, m: Mods) {
        if let Some(menu) = &self.menu { if b == 0 || menu.born.elapsed() > Duration::from_millis(300) { self.menu_up(x, y); } return; } let vy = y - self.top;
        match std::mem::replace(&mut self.drag, Drag::No) {
            Drag::Tab => { self.act(App::tab_drop); return; } Drag::Rail(_) => return, Drag::Addr => { if self.fresh && self.addr.picked().is_none() { self.addr.all(); self.chrome = true; } self.fresh = false; return; }
            Drag::Edit => { self.tell(); if self.app.page_typing() { self.act(|a| a.click(x, vy, 0, m)); } return; } Drag::View if b == 0 => { self.act(|a| a.click(x, vy, 0, m)); return; } d => self.drag = d,
        }
        if b == 2 && (self.in_addr(x, y) || self.in_edit(x, y)) { self.edit_menu(x, y); return; }
        if y < self.top { if b == 2 { self.act(|a| a.chrome_menu(x, y)); } return; } if x < self.vw() { self.act(|a| a.click(x, vy, b, m)); }
    }
    fn moved(&mut self, x: i32, y: i32) {
        self.mouse = (x, y); self.inside = true; if self.menu.is_some() { self.menu_move(x, y); return; } let vy = y - self.top;
        match self.drag {
            Drag::Tab => { self.act(|a| a.bar_move(x, y)); return; } Drag::Addr => { let i = self.addr.at(x - self.at[0], y - self.at[1]); self.addr.touch(i, true); self.chrome = true; return; } Drag::Edit => { if let Some((p, l, t)) = &mut self.edit { let i = p.at(x - *l, vy - *t); p.touch(i, true); self.over = true; } self.tell(); return; }
            Drag::Rail(g) => { if let Some((h, _)) = self.thumb() { let to = (y - self.top - g) as f32 / (self.vh() - h).max(1) as f32 * (self.bar.0 - self.bar.1) as f32; self.act(|a| a.scroll_to(to)); } return; } Drag::View => { self.act(|a| a.mouse_move(x, vy)); return; } Drag::No => {}
        }
        if y < self.top { self.act(App::mouse_leave); self.act(|a| a.bar_move(x, y)); let c = if self.in_addr(x, y) { Cursor::Text } else { Cursor::Arrow }; self.glass.cursor(c); return; } self.act(App::bar_leave);
        if x >= self.vw() { self.act(App::mouse_leave); self.glass.cursor(Cursor::Arrow); } else if self.in_edit(x, y) { self.glass.cursor(Cursor::Text); } else if let Some(c) = self.act(|a| a.mouse_move(x, vy)) { self.glass.cursor(c); }
    }
    fn wheel(&mut self, d: f32, m: Mods) { let (x, y) = self.mouse; if self.menu.as_ref().is_some_and(|e| e.lv.iter().any(|v| v.all > v.r[3])) { let by = -(d / 120. * self.p(48.) as f32) as i32; return self.menu_roll(by, (x, y)); } self.menu_shut(); if self.in_edit(x, y) && !m.ctrl { let by = -(d / 120. * self.p(48.) as f32) as i32; if let Some(e) = &mut self.edit { if e.0.roll(by) { self.over = true; return; } } } if y >= self.top { let v = y - self.top; self.act(|a| { a.mouse_move(x, v); a.wheel(d, m); }); } }

    // ---------- dedos ----------
    /// Un toque es un clic; quieto un rato, el botón derecho; arrastrar mueve la página, y dos dedos la agrandan.
    fn finger(&mut self, how: u8, id: i32, x: i32, y: i32) {
        let now = Instant::now(); let slop = self.p(9.); let unit = self.dpi * 0.9; let (none, vy) = (Mods::default(), y - self.top); let in_page = y >= self.top && self.menu.is_none() && !self.in_edit(x, y);
        match how {
            0 => {
                let stop = self.fling.take().is_some() && y >= self.top; if let Some(f) = self.finger.as_mut().filter(|f| f.id != id) { let d = ((f.at.0 - x) as f32).hypot((f.at.1 - y) as f32).max(1.); f.done = true; let web = f.web; self.pinch = Some((id, (x, y), d)); if web { self.act(|a| a.finger(hands::DOWN, id, x, vy, 0., none)); } return; }
                let web = in_page && !stop; self.finger = Some(Finger { id, from: (x, y), at: (x, y), t: now, last: now, drag: false, v: 0., side: false, done: stop, web }); if web { self.act(|a| a.finger(hands::DOWN, id, x, vy, 0., none)); } else if !stop { self.moved(x, y); }
            }
            1 => {
                if let (Some((two, at, d)), Some(f)) = (&mut self.pinch, &mut self.finger) { if id == *two { *at = (x, y); } else if id == f.id { f.at = (x, y); } let n = ((f.at.0 - at.0) as f32).hypot((f.at.1 - at.1) as f32).max(1.); let up = n / *d; let big = !(0.91..1.1).contains(&up); if big { *d = n; } if f.web { self.act(|a| { a.finger(hands::MOVE, id, x, vy, 0., none); if big { a.finger(hands::PINCH, id, x, vy, if up > 1. { 120. } else { -120. }, none); } }); } return; }
                let Some(f) = self.finger.as_mut().filter(|f| f.id == id) else { return }; let (web, (dx, dy)) = (f.web, (x - f.at.0, y - f.at.1)); if !f.drag && !f.done { let (fx, fy) = ((x - f.from.0).abs(), (y - f.from.1).abs()); if fx.max(fy) >= slop { (f.drag, f.side) = (true, fx > fy); } } if f.done || !f.drag { if web { self.act(|a| a.finger(hands::MOVE, id, x, vy, 0., none)); } return; }
                let dt = f.last.elapsed().as_secs_f32().max(0.001); let d = if f.side { dx } else { dy }; f.v = f.v * 0.4 + d as f32 / dt * 0.6; (f.at, f.last) = ((x, y), now); let (side, from) = (f.side, f.from); let m = Mods { shift: side, ..none }; if web { self.act(|a| a.finger(hands::MOVE, id, x, vy, d as f32 / unit, m)); return; }
                if self.menu.is_some() { self.menu_roll(-d, from); return; } if from.1 < self.top { if side { self.act(|a| a.bar_move(x, from.1)); } return; } self.act(|a| a.wheel(d as f32 / unit, m));
            }
            _ => {
                if self.pinch.is_some_and(|p| p.0 == id) { self.pinch = None; if self.finger.as_ref().is_some_and(|f| f.web) { self.act(|a| a.finger(hands::LIFT, id, x, vy, 0., none)); } return; } let Some(f) = self.finger.take_if(|f| f.id == id) else { return }; self.pinch = None; let tap = how != 3 && !f.done && !f.drag;
                if f.web { if tap { self.focus(On::View); self.hit = (x, y, Some(now), 1); self.mouse = (x, y); } self.act(|a| a.finger(if how == 3 { hands::LOST } else if tap { hands::TAP } else { hands::LIFT }, id, x, vy, 0., none)); }
                if how == 3 || f.done { return; } if f.drag { if !f.side && f.last.elapsed() < Duration::from_millis(60) && f.v.abs() > 200. && f.from.1 >= self.top { self.mouse = (x, y); self.fling = Some((f.v.clamp(-9000., 9000.), now)); } return; } if !f.web { self.keys = None; self.down(x, y, 0, none); self.up(x, y, 0, none); self.act(App::bar_leave); }   // si la persona había quitado el teclado, vuelve
            }
        }
    }
    fn coast(&mut self) -> Option<Duration> {
        let none = Mods::default(); if let Some(f) = self.finger.as_mut().filter(|f| !f.done && !f.drag) { let left = Duration::from_millis(500).saturating_sub(f.t.elapsed()); if !left.is_zero() { return Some(left); } f.done = true; let ((x, y), web, id) = (f.from, f.web, f.id); if web { self.hit = (x, y, Some(Instant::now()), HELD); let vy = y - self.top; self.act(|a| a.finger(hands::HOLD, id, x, vy, 0., none)); } else { self.down(x, y, 2, none); self.up(x, y, 2, none); } if let Some(e) = &mut self.menu { e.born = Instant::now(); } return None; }
        let (v, t) = self.fling?; let dt = t.elapsed().as_secs_f32().min(0.05); if dt < 0.008 { return Some(Duration::from_millis(8)); } let v2 = v * (-2.2 * dt).exp(); if v2.abs() < 40. { self.fling = None; return None; } self.fling = Some((v2, Instant::now())); let d = v * dt / (self.dpi * 0.9); let (x, y) = (self.mouse.0, self.mouse.1 - self.top); self.act(|a| a.finger(hands::COAST, 0, x, y, d, none)); Some(Duration::from_millis(8))
    }

    // ---------- menús ----------
    fn all(&mut self) { self.chrome = true; self.over = true; self.dirty(0, i32::MAX); }
    /// El de lo que se escribe. Con el dedo, además, coge la palabra: no hay otra forma de elegirla.
    fn edit_menu(&mut self, x: i32, y: i32) {
        if self.touch { let (p, l, t) = if self.in_addr(x, y) { (&mut self.addr, self.at[0], self.at[1]) } else if let Some((p, l, t)) = &mut self.edit { (p, *l, *t + self.top) } else { return }; if p.picked().is_none() { let i = p.at(x - l, y - t); p.grab(i); (self.over, self.chrome) = (true, true); self.tell(); } }
        let item = |s: &str| Item { text: crate::say::say(s).into(), ..Default::default() }; self.open_menu(["Cortar", "Copiar", "Pegar", "Seleccionar todo"].map(item).into(), x, y, false, true);
    }
    fn menu_shut(&mut self) { if self.menu.take().is_some() { self.all(); } }
    /// Lo que pone en una línea: su nombre y, si hay teclado, con qué teclas se hace lo mismo.
    fn label<'a>(&self, t: &'a str) -> &'a str { if self.touch { t.split('\t').next().unwrap_or(t) } else { t } }
    fn row_h(&self, i: &Item) -> i32 { if i.sep { self.p(9.) } else if self.touch { self.p(42.) } else { self.p(28.) } }
    fn open_menu(&mut self, items: Vec<Item>, x: i32, y: i32, right: bool, mine: bool) { let l = (0..items.len()).filter(|&i| items[i].depth == 0).collect(); self.menu = Some(Menu { items, lv: vec![], mine, born: Instant::now() }); self.level(l, x, y, if right { self.w } else { -1 }); self.over = true; }
    /// Abre una columna del menú ahí, o a la izquierda de `edge` si no cabe o si se pide.
    fn level(&mut self, l: Vec<usize>, x: i32, y: i32, edge: i32) {
        let f = font_at(font_family(b"system-ui"), self.p(13.), 400, false); let Some(m) = &self.menu else { return }; let (mut w, mut h) = (self.p(120.), self.p(8.)); for &i in &l { w = w.max(f.width(&self.label(&m.items[i].text).replace('\t', "    ")) as i32 + self.p(64.)); h += self.row_h(&m.items[i]); } let w = w.min(self.w - 2); let mut x = x; if edge >= 0 && !m.lv.is_empty() || x + w > self.w { x = if edge >= 0 { edge - w } else { self.w - w }; } else if edge >= 0 { x = edge - w; }
        let y = y.min(self.h - h).max(0); let r = [x.max(0), y, w, h.min(self.h)]; self.menu.as_mut().unwrap().lv.push(Level { l, r, on: None, all: h, off: 0 }); self.over = true;
    }
    /// La columna y la fila que hay ahí.
    fn menu_at(&self, x: i32, y: i32) -> Option<(usize, Option<usize>)> { let m = self.menu.as_ref()?; m.lv.iter().enumerate().rev().find(|(_, v)| x >= v.r[0] && x < v.r[0] + v.r[2] && y >= v.r[1] && y < v.r[1] + v.r[3]).map(|(k, v)| { let mut at = v.r[1] + self.p(4.) - v.off; for (n, &i) in v.l.iter().enumerate() { let h = self.row_h(&m.items[i]); if y >= at && y < at + h { return (k, (!m.items[i].sep && !m.items[i].off).then_some(n)); } at += h; } (k, None) }) }
    fn kids(&self, i: usize) -> Vec<usize> { let Some(m) = &self.menu else { return vec![] }; let d = m.items[i].depth; m.items.iter().enumerate().skip(i + 1).take_while(|t| t.1.depth > d).filter(|t| t.1.depth == d + 1).map(|t| t.0).collect() }
    fn menu_on(&mut self, k: usize, n: Option<usize>, open: bool) {
        let Some(m) = &mut self.menu else { return }; if m.lv[k].on == n && (n.is_none() || !open || m.lv.len() > k + 1) { return; } let more = m.lv.len() > k + 1; m.lv.truncate(k + 1); m.lv[k].on = n; self.over = true; if more { self.all(); } let Some(n) = n.filter(|_| open) else { return }; let v = &self.menu.as_ref().unwrap().lv[k]; let (i, r) = (v.l[n], v.r); let l = self.kids(i); if l.is_empty() { return; }
        let m = self.menu.as_ref().unwrap(); let y = r[1] - m.lv[k].off + m.lv[k].l[..n].iter().map(|&i| self.row_h(&m.items[i])).sum::<i32>(); let (x, edge) = (r[0] + r[2] - self.p(3.), r[0] + self.p(3.)); let wide = x + self.p(220.) > self.w; self.level(l, x, y, if wide && edge > self.p(200.) { edge } else { -1 });
    }
    /// Corre la columna que hay ahí, si no cabe entera.
    fn menu_roll(&mut self, by: i32, (x, y): (i32, i32)) { let Some((k, _)) = self.menu_at(x, y) else { return }; if let Some(v) = self.menu.as_mut().and_then(|m| m.lv.get_mut(k)) { let to = (v.off + by).clamp(0, (v.all - v.r[3]).max(0)); if to != v.off { v.off = to; v.on = None; self.over = true; } } }
    fn menu_move(&mut self, x: i32, y: i32) { self.glass.cursor(Cursor::Arrow); if let Some((k, n)) = self.menu_at(x, y) { self.menu_on(k, n, true); } }
    fn menu_up(&mut self, x: i32, y: i32) { if let Some((k, Some(n))) = self.menu_at(x, y) { self.menu_take(k, n); } }
    fn menu_take(&mut self, k: usize, n: usize) { let Some(m) = &self.menu else { return }; let i = m.lv[k].l[n]; if !self.kids(i).is_empty() { self.menu_on(k, Some(n), true); return; } let mine = m.mine; self.menu = None; self.all(); if mine { let m = Mods { ctrl: true, ..Default::default() }; self.edited(Some(Key::Char(['X', 'C', 'V', 'A'][i.min(3)])), m, None); } else { self.act(|a| a.menu_pick(i)); } }
    fn menu_key(&mut self, k: Option<Key>) {
        let Some(m) = &self.menu else { return }; let d = m.lv.len() - 1; let v = &m.lv[d]; let ok = |n: usize| { let i = &m.items[v.l[n]]; !i.sep && !i.off }; let len = v.l.len();
        match k { Some(Key::Esc) => if d > 0 { self.menu.as_mut().unwrap().lv.pop(); self.all(); } else { self.menu_shut(); }, Some(Key::Left) if d > 0 => { self.menu.as_mut().unwrap().lv.pop(); self.all(); } Some(k @ (Key::Down | Key::Up)) => { let from = v.on.map_or(if k == Key::Down { len - 1 } else { 0 }, |n| n); let n = (1..=len).map(|s| if k == Key::Down { (from + s) % len } else { (from + len * 2 - s) % len }).find(|&n| ok(n)); self.menu_on(d, n, false); } Some(Key::Enter | Key::Right | Key::Space) => if let Some(n) = v.on { let sub = !self.kids(v.l[n]).is_empty(); if sub || k != Some(Key::Right) { self.menu_take(d, n); } }, _ => {} }
    }
    fn paint_menu(&mut self) {
        let Some(m) = &self.menu else { return }; let (f, p) = (font_at(font_family(b"system-ui"), self.p(13.), 400, false), |v: f32| (v * self.dpi).round()); let mut l = vec![];
        for v in &m.lv { let Some(mut c) = Canvas::new(v.r[2], v.r[3]) else { continue }; let (w, h) = (c.w as f32, c.h as f32); c.fill(0., 0., w, h, EDGE); c.fill(1., 1., w - 1., h - 1., 0xFF26_282D); let mut y = p(4.) - v.off as f32;
            for (n, &i) in v.l.iter().enumerate() { let t = &m.items[i]; let rh = self.row_h(t) as f32; if t.sep { c.fill(p(10.), y + (rh / 2.).floor(), w - p(10.), y + (rh / 2.).floor() + 1., EDGE); } else { if v.on == Some(n) { c.fill(p(4.), y, w - p(4.), y + rh, ROW); } let ink = if t.off { DIM } else { TXT }; let ty = y + ((rh - (f.asc + f.desc) as f32) / 2.).round(); let text = self.label(&t.text); let (name, key) = text.split_once('\t').unwrap_or((text, "")); c.text(&f, p(30.), ty, name, ink, 0.); if !key.is_empty() { c.text(&f, w - p(22.) - f.width(key), ty, key, DIM, 0.); } if t.on { c.text(&f, p(12.), ty, "✓", ink, 0.); } if !self.kids(i).is_empty() { c.text(&f, w - p(18.), ty, "›", ink, 0.); } } y += rh; } l.push((c, v.r)); }
        for (c, r) in &l { self.glass.put(c, [0, 0], *r); }
    }

    // ---------- lo de siempre ----------
    pub fn on(&mut self, e: Ev) {
        match e {
            Ev::Size(w, h, dpi) => { if (w, h, dpi) != (self.w, self.h, self.dpi) { if (w, dpi) != (self.w, self.dpi) { self.menu = None; } for v in self.menu.iter_mut().flat_map(|m| &mut m.lv) { v.r[3] = v.all.min(h); v.r[1] = v.r[1].min(h - v.r[3]).max(0); v.off = v.off.min(v.all - v.r[3]); } if dpi != self.dpi { self.dpi = dpi; self.act(|a| a.set_dpi(dpi)); } (self.w, self.h) = (w, h); self.place(); } else { self.all(); } }
            Ev::Move(x, y) => self.moved(x, y), Ev::Leave => { self.inside = false; if self.drag == Drag::No { self.act(App::mouse_leave); self.act(App::bar_leave); } } Ev::Down(x, y, b, m) => { self.mouse = (x, y); self.down(x, y, b, m); } Ev::Up(x, y, b, m) => { self.mouse = (x, y); self.up(x, y, b, m); } Ev::Wheel(d, m) => self.wheel(d, m), Ev::Key(k, m, how, t) => self.key(k, m, how, t), Ev::Text(s, done) => self.typed(s, done),
            Ev::Rub(n) => for _ in 0..n.min(5000) { self.key(Some(Key::Back), Mods::default(), 0, None); self.key(Some(Key::Back), Mods::default(), 2, None); }, Ev::Paste(s) => self.pasted(s), Ev::Pic(b) => { self.act(|a| a.pasted_pic(b)); } Ev::Focus(on) => if on { self.act(App::back_here); } else { self.menu_shut(); self.act(App::untie); if self.on == On::Edit { self.focus(On::View); } },
            Ev::Shown(on) => { self.act(|a| a.show(on)); if on { self.all(); } } Ev::Close => if self.act(App::stay) != Some(true) { self.gone = true; }, Ev::Net => { self.act(App::on_net); } Ev::Shove(x, y) => { self.act(|a| a.shoved(x, y)); } Ev::Go(back) => { self.act(|a| a.hist_go(back)); } Ev::Touch(how, id, x, y) => self.finger(how, id, x, y), Ev::Night => { self.act(App::retheme); } Ev::Back => if self.menu.is_some() { self.menu_shut(); } else if self.on == On::Addr { self.focus(On::View); } else if self.act(App::step_back) != Some(true) { self.glass.leave(); }, Ev::Open(u) => { self.act(|a| a.handed(&u)); }
        }
        if std::mem::take(&mut self.blur) && self.edit.is_some() && self.on != On::Edit { self.act(App::edit_blur); }
    }
    /// El trabajo de fondo y el dibujo. Devuelve cuánto se puede dormir; nada: hasta que pase algo.
    pub fn run(&mut self) -> Option<Duration> {
        let mut next = self.act(App::run).flatten(); let mut soon = |d: Duration| next = Some(next.map_or(d, |n| n.min(d))); if let Some(d) = self.coast() { soon(d); } let typing = self.on != On::View || self.caret.is_some();
        if typing { let t = self.beat.elapsed(); if t >= BLINK { (self.lit, self.beat, self.over) = (!self.lit, Instant::now(), true); if self.on == On::Addr { self.chrome = true; } if let (On::View, Some((_, y, h)), false) = (self.on, self.caret, self.lit) { self.dirty(y, y + h); } } soon(BLINK.saturating_sub(self.beat.elapsed())); }
        let want = match self.on { On::Addr => Some(false), On::Edit => self.edit.as_ref().map(|e| e.0.secret()), On::View => self.caret.map(|_| false) }; if want != self.keys { self.keys = want; self.glass.keyboard(want); } self.draw(); if self.view.is_some() || self.chrome { Some(Duration::ZERO) } else { next }
    }
    fn draw(&mut self) {
        let (chrome, view, over) = (std::mem::take(&mut self.chrome), self.view.take(), std::mem::take(&mut self.over)); if self.w < 1 || self.h < 1 || !(chrome || over || view.is_some()) { return; } let (top, vw, vh, lit) = (self.top, self.vw(), self.vh(), self.lit);
        if chrome && top > 0 { let g = &mut self.glass; if let Some(c) = self.app.paint_chrome() { g.put(c, [0, 0], [0, 0, c.w, c.h]); } let [x, y, w, h] = self.at; if let Some(mut c) = Canvas::new(w, h) { self.addr.paint(&mut c, self.on == On::Addr, lit); g.put(&c, [0, 0], [x, y, w, h]); } }
        if let Some(r) = view { let g = &mut self.glass; let a = &mut self.app; let _ = catch_unwind(AssertUnwindSafe(|| a.paint_rows([r[0].max(0), r[1].min(vh)], &mut |c, y, h| g.put(c, [0, 0], [0, top + y, c.w.min(vw), h])))); for c in std::mem::take(&mut self.app.cmds) { self.exec(c); } }
        if let Some((p, x, y)) = self.edit.as_ref().filter(|_| view.is_some() || over) { if let Some(mut c) = Canvas::new(p.w, p.h) { p.paint(&mut c, self.on == On::Edit, lit); let (cut, left) = ((-y).max(0), (-x).max(0)); let (w, h) = ((p.w - left).min(vw - x.max(&0)), (p.h - cut).min(vh - y.max(&0))); if w > 0 && h > 0 { self.glass.put(&c, [left, cut], [*x.max(&0), top + y.max(&0), w, h]); } let [cx, cy, ch] = p.spot(); self.glass.caret([x + cx, top + y + cy, 1, ch]); } }
        if let (On::View, Some((x, y, h)), true) = (self.on, self.caret, lit) { let w = (h / 14).clamp(1, 4); if y >= 0 && y + h <= vh && x >= 0 && x + w <= vw && let Some(mut c) = Canvas::new(w, h) { c.fill(0., 0., w as f32, h as f32, 0xFF00_0000); self.glass.put(&c, [0, 0], [x, top + y, w, h]); self.glass.caret([x, top + y, w, h]); } }
        let rail = self.rail(); if rail > 0 && let Some(mut c) = Canvas::new(rail, vh) { c.fill(0., 0., rail as f32, vh as f32, 0xFF2C_2E33); if let Some((h, at)) = self.thumb() { let e = self.p(3.) as f32; c.rrect(e, at as f32 + 2., rail as f32 - 2. * e, h as f32 - 4., &[rail as f32 / 2. - e; 4], if matches!(self.drag, Drag::Rail(_)) { 0xFF9A_9DA3 } else { 0xFF6B_6E75 }, None); } self.glass.put(&c, [0, 0], [vw, top, rail, vh]); }
        self.paint_menu(); self.glass.flush();
    }
}
