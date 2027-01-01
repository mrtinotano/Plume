//! La barra en un móvil: la dirección, el botón de las pestañas y el del menú. Lo demás, que no cabe, está en el menú.
use super::*;
use super::bar::C_PRIV;
use super::ext_ui::Pick;
use super::prefs::{Tabby, bar, item};

pub(super) const ROW: f32 = 56.;
impl App {
    /// La aplicación se maneja con los dedos.
    pub fn handheld(&mut self) { hands::set_touch(); }
    /// Y no cabe la barra de siempre: una tableta sí la tiene.
    /// Lo ancha que es la ventana: de eso depende qué barra toca, y de la barra, lo que queda para la página.
    pub fn wide(&mut self, w: i32) { self.win_w = w; }
    pub(super) fn phone(&self) -> bool { hands::touch() && (self.win_w as f32) < 600. * self.dpi }
    /// Dónde va la dirección, con letras de ese alto.
    pub(super) fn phone_addr(&self, h: i32) -> [i32; 4] { let x = self.p([22., 42., 108.][self.seal as usize]); [x, (self.p(ROW) - h) / 2, (self.win_w - x - self.p(116.)).max(10), h] }
    pub(super) fn phone_click(&mut self, x: i32) { if x >= self.win_w - self.p(48.) { self.main_menu(); } else if x >= self.win_w - self.p(98.) { self.phone_tabs(); } else { self.cmd(Cmd::FocusAddr); } }
    /// Las pestañas abiertas, y qué hacer con ellas.
    fn phone_tabs(&mut self) {
        let on = |s: &str, on: bool, w: Tabby| (Item { off: !on, ..item(s) }, Pick::Tab(w)); let mut o: Vec<_> = self.tabs.iter().enumerate().map(|(i, t)| { let n = t.name(); let s: String = n.chars().take(32).collect(); (Item { on: i == self.cur, ..item(&if s.len() < n.len() { s + "…" } else { s }) }, Pick::Tab(Tabby::Go(t.id))) }).collect();
        o.extend([bar(), (item("Pestaña nueva"), Pick::Ctrl(Key::Char('T'))), on("Cerrar esta pestaña", true, Tabby::Shut), on("Cerrar las demás", self.tabs.len() > 1, Tabby::Rest), on("Recuperar la última cerrada", self.log_shut(), Tabby::Back)]); let x = self.win_w; self.pop_menu(o, String::new(), x, 0);
    }
    /// Lo que en la barra de siempre son botones.
    pub(super) fn phone_lines(&self) -> Vec<(Item, Pick)> {
        if !self.phone() { return vec![]; } let t = &self.tabs[self.cur]; let on = |s: &str, on: bool, w: Tabby| (Item { off: !on, ..item(s) }, Pick::Tab(w)); let safe = t.page.as_ref().map(|p| p.filter).or(t.away.as_ref().map(|a| a.filter)).unwrap_or(false); let site = web(&t.url);
        vec![on("Adelante", t.pos + 1 < t.hist.len(), Tabby::Fore), if t.loading { on("Parar", true, Tabby::Halt) } else { on("Volver a cargar", true, Tabby::Load) }, (Item { on: safe && site, off: !site, ..item("Bloquear anuncios aquí") }, Pick::Tab(Tabby::Guard)), bar()]
    }
    pub(super) fn paint_phone(&mut self, c: &mut Canvas) {
        let p = |v: f32| self.p(v) as f32; let (w, h) = (c.w as f32, c.h as f32); let (ui, ic) = (font_family(b"system-ui"), font_family(plat::ICONS)); let (f, fi, fl) = (font_at(ui, self.p(13.), 600, false), font_at(ic, self.p(20.), 400, false), font_at(ic, self.p(15.), 400, false)); let mid = |f: &Font| ((h - (f.asc + f.desc) as f32) / 2.).round();
        c.no_clip(); c.fill(0., 0., w, h, if self.bar.private { C_PRIV } else { C_TAB }); c.rrect(p(8.), p(8.), w - p(112.), h - p(16.), &[p(20.); 4], C_BG, None); if self.seal == 2 { c.text(&f, p(22.), mid(&f), &loc("No es segura"), C_BAD, 0.); } else if self.seal == 1 { c.text(&fl, p(20.), mid(&fl), "\u{E72E}", C_DIM, 0.); }
        let (n, x, s) = (self.tabs.len(), w - p(86.), p(24.)); let t = if n > 99 { ":)".into() } else { n.to_string() }; c.rrect(x, (h - s) / 2., s, s, &[p(6.); 4], C_TXT, Some(&[p(2.); 4])); c.text(&f, x + ((s - f.width(&t)) / 2.).round(), mid(&f), &t, C_TXT, 0.); c.text(&fi, w - p(36.), mid(&fi), "\u{E712}", C_TXT, 0.); if self.tabs.get(self.cur).is_some_and(|t| t.loading) { c.fill(0., h - p(2.), w, h, C_ON); }
    }
    /// El gesto de volver: quita lo que haya encima o va a la página anterior. Falso: no hay adónde.
    pub fn step_back(&mut self) -> bool {
        if self.tabs.is_empty() { return false; } if self.behind() { self.close_pop(); return true; } if self.shortcut(Key::Esc, Mods::default()) { return true; } if self.whole() { self.full_key(); return true; } let go = self.tabs[self.cur].pos > 0; if go { self.hist_go(true); } go
    }
}
#[cfg(test)] #[test] fn barra_del_movil() {
    let mut a = App::new(&crate::tests::dir("movil"), false); a.handheld(); a.set_size(411, 800); a.open(HOME, true); a.sync(); assert!(a.phone() && a.chrome_h() == 56 && a.tab_h() == 0); let ([x, y, w, h], _) = a.addr_box(); assert!(x > 0 && y > 0 && w > 200 && x + w < 411 - 98 && y + h < 56); assert!(a.paint_chrome().is_some_and(|c| (c.w, c.h) == (411, 56)));
    let menu = |a: &mut App| a.cmds.drain(..).find_map(|c| if let Cmd::Menu { items, .. } = c { Some(items) } else { None }).unwrap(); let pick = |a: &mut App, l: &[Item], s: &str| { let k = l.iter().position(|i| i.text == s).unwrap(); a.menu_pick(k); };
    a.chrome_click(411 - 70, 20, false); let l = menu(&mut a); assert!(l[0].on && l.len() == 6); pick(&mut a, &l, &loc("Pestaña nueva")); assert_eq!((a.tabs.len(), a.cur), (2, 1)); a.cmds.clear(); a.chrome_click(411 - 70, 20, false); let l = menu(&mut a); assert!(l[1].on); a.menu_pick(0); assert_eq!(a.cur, 0); a.chrome_click(411 - 10, 20, false); let l = menu(&mut a); assert!(l.iter().any(|i| i.text == loc("Volver a cargar")) && !l.iter().any(|i| i.text.starts_with(&*loc("Ventana nueva")))); assert!(!a.step_back()); a.set_size(900, 800); assert!(!a.phone() && a.chrome_h() == 78);
}
