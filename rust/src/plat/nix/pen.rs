//! El cuadro en el que se escribe, donde el sistema no da uno hecho: cursor, selección, deshacer, varias líneas y contraseñas.
use crate::paint::{Canvas, Font};
use std::rc::Rc;

pub struct Pen { t: Vec<char>, /** desde dónde está seleccionado, y dónde está el cursor */ a: usize, b: usize, pub multi: bool, pass: bool, lock: bool, max: usize, font: Rc<Font>, fg: u32, bg: u32, cue: (u32, String), pub w: i32, pub h: i32, /** lo que se ha corrido para que se vea el cursor */ x: f32, y: i32, rows: Vec<(usize, usize)>, goal: Option<f32>, was: Vec<(Vec<char>, usize)>, next: Vec<(Vec<char>, usize)>, /** lo último ha sido escribir una letra: se deshace junto con la siguiente */ run: bool, /** letras que el teclado aún está componiendo, justo antes del cursor */ comp: usize }
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Go { Left, Right, Up, Down, Home, End, Top, Bottom }
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
fn wide(t: &[char]) -> u32 { t.iter().map(|c| c.len_utf16() as u32).sum() }
const PICK: u32 = 0xFF2F_6FDE;
impl Pen {
    pub fn new(text: &str, font: Rc<Font>, fg: u32, bg: u32, w: i32, h: i32) -> Pen { let t: Vec<char> = text.chars().filter(|&c| c != '\r').collect(); let n = t.len(); let mut p = Pen { t, a: n, b: n, multi: false, pass: false, lock: false, max: 0, font, fg, bg, cue: Default::default(), w, h, x: 0., y: 0, rows: vec![], goal: None, was: vec![], next: vec![], run: false, comp: 0 }; p.wrap(); p }
    pub fn of(e: &crate::app::EditBox) -> Pen { let mut p = Pen::new(&e.text, e.font.clone(), e.fg | 0xFF00_0000, e.bg | 0xFF00_0000, e.w, e.h); (p.multi, p.pass, p.lock, p.max, p.cue) = (e.multi, e.password, e.lock, e.max as usize, e.cue.clone()); p.wrap(); p }
    pub fn size(&mut self, w: i32, h: i32, font: Rc<Font>) { (self.w, self.h, self.font) = (w, h, font); self.wrap(); self.follow(); }
    pub fn text(&self) -> String { self.t.iter().collect() }
    pub fn secret(&self) -> bool { self.pass }
    /// Lo seleccionado, contado como lo cuentan las páginas: un signo de los raros vale por dos.
    pub fn sel(&self) -> (u32, u32) { let (a, b) = self.span(); let x = wide(&self.t[..a]); (x, x + wide(&self.t[a..b])) }
    fn span(&self) -> (usize, usize) { (self.a.min(self.b), self.a.max(self.b)) }
    fn index(&self, u: u32) -> usize { let mut n = 0; self.t.iter().position(|c| { let on = n >= u; n += c.len_utf16() as u32; on }).unwrap_or(self.t.len()) }
    pub fn set(&mut self, s: &str, sel: Option<(u32, u32)>) { let t: Vec<char> = s.chars().filter(|&c| c != '\r').collect(); if t != self.t { self.t = t; (self.was, self.next, self.comp) = (vec![], vec![], 0); self.wrap(); } (self.a, self.b) = sel.map_or((self.t.len(), self.t.len()), |(a, b)| (self.index(a), self.index(b))); self.follow(); }
    pub fn all(&mut self) { (self.a, self.b) = (0, self.t.len()); self.comp = 0; self.follow(); }
    pub fn picked(&self) -> Option<String> { let (a, b) = self.span(); (a < b && !self.pass).then(|| self.t[a..b].iter().collect()) }
    fn note(&mut self, typing: bool) { if !(typing && self.run) { self.was.push((self.t.clone(), self.b)); if self.was.len() > 100 { self.was.remove(0); } } self.next.clear(); self.run = typing; }
    fn swap(&mut self, n: std::ops::Range<usize>, s: &[char]) { self.t.splice(n.clone(), s.iter().copied()); self.b = n.start + s.len(); self.a = self.b; self.goal = None; self.wrap(); self.follow(); }
    /// Escribe donde esté el cursor, en lugar de lo seleccionado. Falso: no se ha podido.
    pub fn put(&mut self, s: &str) -> bool {
        if self.lock { return false; } self.comp = 0; let (a, b) = self.span(); let mut room = if self.max == 0 { usize::MAX } else { self.max.saturating_sub((wide(&self.t) - wide(&self.t[a..b])) as usize) };
        let s: Vec<char> = s.chars().filter(|&c| c == '\n' && self.multi || c == '\t' && self.multi || !c.is_control()).take_while(|c| { let k = c.len_utf16(); let ok = room >= k; room = room.saturating_sub(k); ok }).collect(); if s.is_empty() && a == b { return false; }
        self.note(s.len() == 1 && word(s[0]) && a == b); self.swap(a..b, &s); true
    }
    /// Lo que el teclado está componiendo (acentos, letras chinas…): sustituye a lo que tuviera a medias. `done`: ya es definitivo.
    pub fn compose(&mut self, s: &str, done: bool) -> bool { if self.lock { return false; } let (_, e) = self.span(); let (a, b) = if self.comp > 0 { (e.saturating_sub(self.comp), e) } else { self.span() }; self.comp = 0; if s.is_empty() && a == b { return false; } (self.a, self.b) = (a, b); if s.is_empty() { self.swap(a..b, &[]); return true; } let ok = self.put(s); if !done && ok { self.comp = s.chars().count(); } ok }
    pub fn rub(&mut self, back: bool, by_word: bool) -> bool {
        if self.lock { return false; } self.comp = 0; let (mut a, mut b) = self.span(); if a == b { let keep = (self.a, self.b); self.go(if back { Go::Left } else { Go::Right }, true, by_word); (a, b) = self.span(); (self.a, self.b) = keep; if a == b { return false; } } self.note(false); self.swap(a..b, &[]); true
    }
    pub fn undo(&mut self, again: bool) -> bool { if self.lock { return false; } let Some((t, at)) = (if again { self.next.pop() } else { self.was.pop() }) else { return false }; let now = (std::mem::replace(&mut self.t, t), self.b); if again { self.was.push(now); } else { self.next.push(now); } (self.a, self.b) = (at.min(self.t.len()), at.min(self.t.len())); self.run = false; self.wrap(); self.follow(); true }
    fn row(&self, i: usize) -> usize { self.rows.iter().rposition(|r| i >= r.0).unwrap_or(0) }
    pub fn go(&mut self, g: Go, keep: bool, by_word: bool) {
        self.comp = 0; self.run = false; let n = self.t.len(); let (lo, hi) = self.span(); let free = !keep && lo < hi; let r = self.row(self.b); let to = match g {
            Go::Left if free && !by_word => lo, Go::Right if free && !by_word => hi, Go::Left if by_word => { let mut i = self.b; while i > 0 && !word(self.t[i - 1]) { i -= 1; } while i > 0 && word(self.t[i - 1]) { i -= 1; } i } Go::Right if by_word => { let mut i = self.b; while i < n && word(self.t[i]) { i += 1; } while i < n && !word(self.t[i]) { i += 1; } i }
            Go::Left => self.b.saturating_sub(1), Go::Right => (self.b + 1).min(n), Go::Home => self.rows[r].0, Go::End => self.rows[r].1, Go::Top => 0, Go::Bottom => n,
            Go::Up | Go::Down => { let x = self.goal.unwrap_or_else(|| self.x_of(self.b)); let to = if g == Go::Up { r.checked_sub(1) } else { Some(r + 1).filter(|r| *r < self.rows.len()) }; let i = to.map_or(if g == Go::Up { 0 } else { n }, |r| self.near(r, x)); self.b = i; self.goal = Some(x); i }
        }; self.b = to; if !keep { self.a = to; } if !matches!(g, Go::Up | Go::Down) { self.goal = None; } self.follow();
    }
    fn cw(&self, c: char) -> f32 { let c = if self.pass { '●' } else { c }; self.font.width(c.encode_utf8(&mut [0; 4])) }
    fn lh(&self) -> i32 { (self.font.asc + self.font.desc + self.font.gap).max(1) }
    fn x_of(&self, i: usize) -> f32 { self.t[self.rows[self.row(i)].0..i].iter().map(|&c| self.cw(c)).sum() }
    fn near(&self, r: usize, x: f32) -> usize { let (a, z) = self.rows[r]; let mut at = 0.; for i in a..z { let w = self.cw(self.t[i]); if x < at + w / 2. { return i; } at += w; } z }
    /// El signo que hay en ese punto del cuadro.
    pub fn at(&self, x: i32, y: i32) -> usize { let r = ((y + self.y).max(0) / self.lh()) as usize; self.near(r.min(self.rows.len() - 1), x as f32 + self.x) }
    pub fn touch(&mut self, i: usize, keep: bool) { let i = i.min(self.t.len()); self.comp = 0; self.run = false; self.b = i; if !keep { self.a = i; } self.goal = None; self.follow(); }
    /// La palabra de ese sitio o, si ya lo estaba, la línea entera.
    pub fn grab(&mut self, i: usize) { let n = self.t.len(); let i = i.min(n); let (mut a, mut b) = (i, i); if !self.pass { while a > 0 && word(self.t[a - 1]) { a -= 1; } while b < n && word(self.t[b]) { b += 1; } } else { (a, b) = (0, n); } (self.a, self.b) = (a, b); }
    /// Reparte el texto en líneas: por palabras si caben, y una palabra enorme por donde toque.
    fn wrap(&mut self) {
        let n = self.t.len(); self.rows = vec![]; if !self.multi { self.rows.push((0, n)); return; } let room = self.w as f32 - 2.; let (mut from, mut x, mut cut) = (0, 0., None); let mut i = 0;
        while i < n { let c = self.t[i]; if c == '\n' { self.rows.push((from, i)); i += 1; (from, x, cut) = (i, 0., None); continue; } x += self.cw(c); if c == ' ' || c == '-' { cut = Some(i + 1); } else if x > room && i > from { let to = cut.unwrap_or(i); self.rows.push((from, to)); (from, x, cut) = (to, 0., None); i = to; continue; } i += 1; } self.rows.push((from, n));
    }
    fn follow(&mut self) { let x = self.x_of(self.b); let w = self.w as f32; if self.multi { self.x = 0.; let (l, y) = (self.lh(), self.row(self.b) as i32 * self.lh()); self.y = self.y.min(y).max(y + l - self.h).min((self.rows.len() as i32 * l - self.h).max(0)).max(0); } else { self.y = 0; let all: f32 = self.x_of(self.t.len()); if x - self.x < 0. { self.x = (x - w / 4.).max(0.); } else if x - self.x > w - 2. { self.x = x - w * 3. / 4.; } self.x = self.x.min((all + 2. - w).max(0.)); } }
    pub fn roll(&mut self, by: i32) -> bool { let was = self.y; self.y = (self.y + by).min(self.rows.len() as i32 * self.lh() - self.h).max(0); was != self.y }
    /// Dónde está el cursor dentro del cuadro: x, y y alto.
    pub fn spot(&self) -> [i32; 3] { [(self.x_of(self.b) - self.x) as i32, self.row(self.b) as i32 * self.lh() - self.y, self.font.asc + self.font.desc] }
    /// Se pinta entero. `on`: con el teclado puesto en él; `lit`: el cursor, que va y viene.
    pub fn paint(&self, c: &mut Canvas, on: bool, lit: bool) {
        c.no_clip(); c.fill(0., 0., c.w as f32, c.h as f32, self.bg); let (l, f) = (self.lh(), &*self.font); let (a, b) = self.span(); if self.t.is_empty() && !self.cue.1.is_empty() { c.text(f, 0., 0., &self.cue.1, self.cue.0 | 0xFF00_0000, 0.); }
        for (k, &(from, to)) in self.rows.iter().enumerate().skip((self.y / l) as usize).take((self.h / l + 2) as usize) {
            let y = (k as i32 * l - self.y) as f32; let s: String = if self.pass { "●".repeat(to - from) } else { self.t[from..to].iter().map(|&c| if c == '\t' { ' ' } else { c }).collect() }; c.text(f, -self.x, y, &s, self.fg, 0.); if a < b && a <= to && b >= from && on { let w = |i: usize| self.t[from..i.clamp(from, to)].iter().map(|&c| self.cw(c)).sum::<f32>() - self.x; let end = w(b) + if b > to { f.width(" ") } else { 0. }; c.set_clip([w(a) as i32, 0, end.ceil() as i32, c.h]); c.fill(w(a), y, end, y + l as f32, PICK); c.text(f, -self.x, y, &s, 0xFFFF_FFFF, 0.); c.no_clip(); }
        }
        let [x, y, h] = self.spot(); if self.comp > 0 { let w: f32 = self.t[self.b.saturating_sub(self.comp)..self.b].iter().map(|&c| self.cw(c)).sum(); c.fill(x as f32 - w, (y + h - 1) as f32, x as f32, (y + h) as f32, self.fg); } if on && lit && a == b { let w = (h / 14).clamp(1, 4); let x = x.min(self.w - w); c.fill(x as f32, y as f32, (x + w) as f32, (y + h) as f32, self.fg); }
    }
}
#[cfg(test)] #[test] fn cuadro_de_texto() {
    let f = crate::paint::font_at(crate::paint::font_family(b"monospace"), 14, 400, false); let w = f.width("m").max(1.); let new = |s: &str, multi: bool| { let mut p = Pen::new(s, f.clone(), 0xFF00_0000, !0, (w * 10.4) as i32, 60); p.multi = multi; p.wrap(); p };
    let mut p = new("hola mundo", false); assert_eq!(p.sel(), (10, 10)); assert!(p.put("s") && p.put("2") && p.text() == "hola mundos2" && p.undo(false) && p.text() == "hola mundo" && p.undo(true) && p.text() == "hola mundos2"); p.go(Go::Left, false, true); assert_eq!(p.sel(), (5, 5)); p.go(Go::Right, true, true); assert_eq!(p.picked().unwrap(), "mundos2"); assert!(p.put("😀") && p.text() == "hola 😀" && p.sel() == (7, 7)); assert!(p.rub(true, false) && p.text() == "hola " && p.rub(true, true) && p.text().is_empty() && !p.rub(true, false));
    p.set("a😀b", Some((1, 3))); assert_eq!((p.sel(), p.picked().unwrap()), ((1, 3), "😀".into())); p.all(); assert_eq!(p.sel(), (0, 4)); p.put("una\nlinea"); assert_eq!(p.text(), "unalinea"); p.max = 10; assert!(p.put("12345") && p.text() == "unalinea12" && !p.put("x")); p.lock = true; assert!(!p.put("x") && !p.rub(true, false)); p.lock = false; p.pass = true; p.all(); assert!(p.picked().is_none());
    let mut p = new("uno dos tres cuatro\nfin", true); let l: Vec<String> = p.rows.iter().map(|r| p.t[r.0..r.1].iter().collect()).collect(); assert_eq!(l, ["uno dos ", "tres ", "cuatro", "fin"]); p.go(Go::Top, false, false); p.go(Go::Right, false, false); p.go(Go::Down, false, false); assert_eq!(p.b, 9); p.go(Go::Down, false, false); p.go(Go::Down, false, false); assert_eq!(p.b, 21); p.go(Go::Down, false, false); assert_eq!(p.b, 23); p.go(Go::Home, false, false); assert_eq!(p.b, 20); assert!(p.put("\n") && p.rows.len() == 5); p.go(Go::Top, false, false); assert_eq!(p.at((w * 2.1) as i32, f.asc), 2); let long = new(&"x".repeat(25), true); assert_eq!(long.rows, [(0, 10), (10, 20), (20, 25)]);
    let mut p = new("", false); assert!(p.compose("に", false) && p.compose("にほ", false) && p.text() == "にほ" && p.compose("日本", true) && p.text() == "日本" && p.put("!") && p.text() == "日本!"); p.compose("x", false); p.compose("", false); assert_eq!(p.text(), "日本!"); let mut c = Canvas::new(p.w, 20).unwrap(); p.all(); p.paint(&mut c, true, true); assert!(c.px.contains(&PICK));
}
