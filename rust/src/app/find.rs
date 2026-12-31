//! Buscar en la página (Ctrl+F). La barra es de la ventana; quien busca es la página, en su proceso.
// límite: no se busca dentro de los marcos de otras webs; haría falta preguntar a cada uno e ir de uno a otro
use super::*;
use super::ext_ui::Hit;

/// La barra: qué se busca, en qué página, y si se está escribiendo en ella.
pub(super) struct Find { word: String, at: (u32, u32), typing: bool }
/// Número de tarjeta con el que se la reconoce al pulsar.
pub(super) const FIND: usize = usize::MAX;

impl App {
    fn find_page(&self) -> Option<(u32, u32)> { let t = self.tabs.get(self.cur)?; Some((t.id, t.away.as_ref().map_or(t.page_gen, |a| a.gen_))) }
    /// Dónde va la barra: izquierda, arriba, ancho y alto.
    fn find_box(&self) -> [i32; 4] { let p = |v: f32| self.p(v); let w = p(380.).min(self.vw - p(16.)).max(p(180.)); [self.vw - w - p(12.), p(8.), w, p(44.)] }
    pub(super) fn find_typing(&self) -> bool { self.find.as_ref().is_some_and(|f| f.typing) }
    /// Abre la barra, o vuelve a escribir en ella.
    pub(super) fn find_open(&mut self) {
        let Some(at) = self.find_page() else { return }; self.find_rest(); self.end_edit(); self.close_pop(); let word = self.find.take().map_or(std::mem::take(&mut self.sought), |f| f.word); let [x, y, w, h] = self.find_box(); let font = font_at(font_family(b"system-ui"), self.p(14.), 400, false); let line = font.asc + font.desc;
        self.typed.clone_from(&word); self.find = Some(Find { word: word.clone(), at, typing: true }); self.cmd(Cmd::FocusView); self.cmd(Cmd::Edit(Some(Box::new(EditBox { x: x + self.p(14.), y: y + (h - line) / 2, w: w - self.p(190.), h: line, text: word.clone(), multi: false, password: false, max: 0, lock: false, cue: Default::default(), font, fg: C_TXT & 0xFF_FFFF, bg: C_TAB & 0xFF_FFFF, login: 0 })))); self.cmd(Cmd::View); if !word.is_empty() { self.find_tell(&word, 0); }
    }
    pub(super) fn find_text(&mut self, s: String) { if let Some(f) = &mut self.find { if f.word != s { f.word.clone_from(&s); self.typed.clone_from(&s); self.find_tell(&s, 0); } } }
    /// Ya no se escribe en ella, pero sigue ahí.
    pub(super) fn find_rest(&mut self) -> bool { match &mut self.find { Some(f) if f.typing => { f.typing = false; self.cmd(Cmd::Edit(None)); self.cmd(Cmd::View); true } _ => false } }
    pub(super) fn find_go(&mut self, back: bool) { if self.find.is_some() { self.find_tell("", if back { 2 } else { 1 }); } else { self.find_open(); } }
    pub(super) fn find_shut(&mut self) { self.find_rest(); if let Some(f) = self.find.take() { self.sought = f.word; self.found = (0, 0); if self.find_page() == Some(f.at) { self.find_tell("", 3); } self.cmd(Cmd::View); } }
    fn find_tell(&mut self, s: &str, how: u8) { if !self.relay(In::Find((s.into(), how))) { self.find_in(s, how); } }
    /// Lo que hace la página. `how`: 0 buscar eso, 1 lo siguiente, 2 lo anterior, 3 ya está.
    pub(super) fn find_in(&mut self, s: &str, how: u8) {
        if !self.ensure() { return; } let Some(p) = &mut self.t().page else { return }; match how { 0 => p.seek(s), 1 | 2 => p.seek_next(how == 2), _ => p.seek_end() } if how != 3 { self.find_show(); } self.cmd(Cmd::View);
    }
    /// Que se vea la que se está mirando.
    pub(super) fn find_show(&mut self) { let Some(p) = &self.t().page else { return }; if let Some(o) = p.seek.l.get(p.seek.k).map(|h| h.0) { self.reveal(o); } else if let Some(y) = p.pdf.as_ref().and_then(|v| v.whereabouts(p)) { let y = y - self.vh as f32 / 2.; self.scroll_to(y); } }
    /// Que se vea un sitio del texto.
    fn reveal(&mut self, o: u32) {
        let (vh, dpi) = (self.vh as f32, self.dpi); let t = self.t(); let Some(p) = &mut t.page else { return }; let mut l = vec![];
        for n in p.around(o) { let (Some([x, y, h]), Some([cx, cy, cw, ch])) = (p.spot(o), p.lay.pos(n)) else { continue }; let r = p.rolled.get(&n).copied().unwrap_or_default(); let to = |v: f32, h: f32, c: f32, s: f32, r: f32| if v < c || v + h > c + s { (r + v - c - s / 2.).max(0.) } else { f32::NAN }; if p.roll(n, [to(x, 0., cx, cw, r[0]), to(y, h, cy, ch, r[1])]) { l.push(n); } }
        let to = p.spot(o).filter(|r| r[1] < t.sy + 60. * dpi || r[1] + r[2] > t.sy + vh - 30. * dpi).map(|r| r[1] - vh / 2.); let i = self.cur; for n in l { self.rolled(i, n); } if let Some(y) = to { self.scroll_to(y); }
    }
    /// Que se vea el cursor de escribir.
    pub(super) fn see_caret(&mut self) { if let Some(o) = self.t().page.as_ref().and_then(|p| p.spots().and_then(|s| p.find_at(s.1, false))) { self.reveal(o); } let (vh, dpi) = (self.vh as f32, self.dpi); let t = self.t(); if let Some([_, y, h]) = t.page.as_ref().and_then(|p| p.caret) { if y < t.sy || y + h > t.sy + vh { let to = if y < t.sy { y - 20. * dpi } else { y + h - vh + 20. * dpi }; self.scroll_to(to.max(0.)); } } }
    /// Cuántas hay y en cuál se está: lo dice la página y lo enseña la barra. Al cambiar de página, la barra se quita.
    pub(super) fn find_tick(&mut self) {
        if self.find.as_ref().is_some_and(|f| Some(f.at) != self.find_page()) { self.find_shut(); } let Some(p) = self.tabs.get(self.cur).and_then(|t| t.page.as_ref()) else { return }; let n = p.found(); self.find_told(n);
    }
    pub(super) fn find_told(&mut self, now: (u32, u32)) { if self.found == now { return; } self.found = now; match link() { Some(_) => self.tell_out(self.cur, Out::Found(now)), None => self.cmd(Cmd::View) } }
    pub(super) fn find_at(&self, x: i32, y: i32) -> Option<Hit> {
        self.find.as_ref()?; let [l, t, w, h] = self.find_box(); if x < l || y < t || x >= l + w || y >= t + h { return None; } let k = (l + w - self.p(6.) - x) / self.p(32.).max(1); Some(if k < 3 { Hit::Button(2 - k.max(0) as usize) } else { Hit::Body })
    }
    pub(super) fn find_click(&mut self, h: Hit) { match h { Hit::Button(k @ 0..=1) => self.find_go(k == 0), Hit::Button(_) => { self.find_shut(); self.cmd(Cmd::FocusView); } _ => self.find_open() } }
    pub(super) fn paint_find(&self, c: &mut Canvas, y: i32, sh: i32) {
        let Some(f) = &self.find else { return }; let [l, t, w, h] = self.find_box(); if t >= y + sh || t + h <= y { return; } let p = |v: f32| (v * self.dpi).round(); let (l, t, w, h) = (l as f32, (t - y) as f32, w as f32, h as f32); let (tf, ic) = (font_at(font_family(b"system-ui"), self.p(14.), 400, false), font_at(font_family(plat::ICONS), self.p(11.), 400, false));
        c.no_clip(); c.rrect(l, t, w, h, &[p(10.); 4], C_TAB, None); c.rrect(l, t, w, h, &[p(10.); 4], C_OFF, Some(&[1.; 4])); let mid = |f: &Font| t + ((h - (f.asc + f.desc) as f32) / 2.).floor();
        let s = if f.word.is_empty() { String::new() } else { format!("{} / {}", self.found.1, self.found.0) }; c.text(&tf, l + w - p(106.) - tf.width(&s), mid(&tf), &s, if self.found.0 == 0 { C_BAD } else { C_DIM }, 0.); for (k, s) in ["\u{E70E}", "\u{E70D}", "\u{E711}"].iter().enumerate() { c.text(&ic, l + w - p(6.) - (3 - k) as f32 * p(32.) + (p(32.) - ic.width(s)) / 2., mid(&ic), s, C_TXT, 0.); }
        if !f.typing { c.set_clip([l as i32, t as i32, (l + w - p(176.)) as i32, (t + h) as i32]); let s = if f.word.is_empty() { "Buscar en la página" } else { &f.word }; c.text(&tf, l + p(14.), mid(&tf), s, if f.word.is_empty() { C_DIM } else { C_TXT }, 0.); } c.no_clip();
    }
}
