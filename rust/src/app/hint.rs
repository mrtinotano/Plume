//! Bocadillos: el `title` de lo que hay bajo el ratón, y lo que le falta a un campo para que se pueda enviar.
use super::*;
use super::ext_ui::wrap;
use crate::html::Dom;

/// `at`: dónde estaba el ratón; si no, va debajo del elemento `n`.
struct Bubble { gen_: u32, n: Id, at: Option<(i32, i32)>, text: Vec<String>, till: Instant }
#[derive(Default)] pub(super) struct Hint { on: Option<Bubble>, /** sobre qué descansa el ratón, dónde y desde cuándo */ rest: Option<(Id, (i32, i32), Instant)> }
const WAIT: Duration = Duration::from_millis(600);

/// Lo que dice de sí mismo un elemento, o el que lo contiene.
fn titled(d: &Dom, n: Id) -> Option<(Id, String)> {
    d.way(n).find_map(|k| if let Some(t) = d.attr_opt(k, a!("title")) { Some((k, t.text())) } else if d.n[k].fl & crate::html::SVG != 0 { d.kids(k).find(|&c| is!(d.n[c].tag, "title")).map(|c| (k, d.text_of(c).text())) } else { None }).filter(|t| !t.1.trim().is_empty())
}
impl App {
    fn hint_font(&self) -> Rc<Font> { font_at(font_family(b"system-ui"), self.p(13.), 400, false) }
    fn bubble(&self, n: Id, at: Option<(i32, i32)>, text: &str, long: u64) -> Bubble { Bubble { gen_: self.tabs[self.cur].page_gen, n, at, text: self.wrapped(text), till: Instant::now() + Duration::from_secs(long) } }
    pub(super) fn hint_over(&mut self, n: Id, at: (i32, i32)) {
        if hands::touch() { return; }   // con los dedos no se pasa por encima de nada
        let to = if n == NONE { None } else { self.tabs.get(self.cur).and_then(|t| t.page.as_ref()).and_then(|p| titled(&p.dom, n)).map(|t| t.0) }; if self.hint.on.as_ref().is_some_and(|b| b.at.is_some() && Some(b.n) != to) { self.hint_off(); }
        self.hint.rest = to.map(|k| (k, at, match self.hint.rest { Some((q, _, t)) if q == k && self.hint.on.is_some() => t, _ => Instant::now() }));
    }
    #[cfg(test)] pub(super) fn hint_said(&self) -> String { self.hint.on.as_ref().map_or(String::new(), |b| b.text.join(" ")) }
    /// El ratón se ha ido de la página: lo que falta en un campo sigue a la vista.
    pub(super) fn hint_left(&mut self) { self.hint.rest = None; if self.hint.on.as_ref().is_some_and(|b| b.at.is_some()) { self.hint_off(); } }
    pub(super) fn hint_off(&mut self) { self.hint.rest = None; if self.hint.on.take().is_some() { self.cmd(Cmd::View); } }
    /// Saca el que toca y quita el que ya ha estado bastante. Dice cuánto falta para lo siguiente.
    pub(super) fn hint_tick(&mut self) -> Option<Duration> {
        let now = Instant::now(); if let Some(b) = &self.hint.on { if b.till <= now || self.tabs.get(self.cur).is_none_or(|t| t.page_gen != b.gen_) { self.hint_off(); return None; } return Some(b.till - now); }
        let (n, at, t) = self.hint.rest?; if now < t + WAIT { return Some(t + WAIT - now); } self.hint.rest = None; let text = self.tabs.get(self.cur)?.page.as_ref().filter(|p| p.dom.attached(n)).and_then(|p| titled(&p.dom, n)).filter(|t| t.0 == n)?.1; self.hint.rest = Some((n, at, t)); self.hint.on = Some(self.bubble(n, Some(at), &text, 12)); self.cmd(Cmd::View); Some(Duration::from_secs(12))
    }
    /// Lleva a la persona a ese campo y le dice qué le falta.
    pub(super) fn nag(&mut self, n: Id) {
        if !self.ensure() { return; } let (h, t) = (self.vh as f32, self.t()); let (sx, sy) = (t.sx, t.sy); let Some(p) = &mut t.page else { return }; if n as usize >= p.dom.n.0.len() || !p.dom.attached(n) { return; } let s = crate::check::why(p, n); if s.is_empty() { return; } let text = p.dom.is_text(n); let at = p.lay.shown(&p.sty.v, n, [sx, sy], p.env.vh); if !p.has_js() { p.active = n; p.fresh = true; }
        if let Some([_, y, _, q]) = at.filter(|r| r[1] < sy || r[1] + r[3] + 40. > sy + h) { self.scroll_to((y + q / 2. - h / 2.).max(0.)); } if text { self.begin_edit(n); } self.hint.on = Some(self.bubble(n, None, &s, 6)); self.cmd(Cmd::View);
    }
    /// Un texto en renglones que quepan en un bocadillo.
    pub(super) fn wrapped(&self, s: &str) -> Vec<String> { wrap(&self.hint_font(), s, self.p(360.).min(self.vw - self.p(40.)).max(60) as f32, 12) }
    fn hint_size(&self, l: &[String]) -> (i32, i32) { let f = self.hint_font(); (l.iter().map(|s| f.width(s)).fold(0., f32::max) as i32 + 2 * self.p(9.) + 1, l.len() as i32 * self.p(18.) + 2 * self.p(6.)) }
    /// Un bocadillo con la esquina en ese punto, sin salirse por los lados.
    pub(super) fn puff(&self, c: &mut Canvas, x: i32, y: i32, y0: i32, sh: i32, text: &[String], edge: u32) {
        let f = self.hint_font(); let (w, h) = self.hint_size(text); let (line, px, py, y) = (self.p(18.), self.p(9.), self.p(6.), y - y0); let x = x.min(self.vw - w - self.p(4.)).max(self.p(4.)); if y >= sh || y + h <= 0 { return; } let r = [self.p(6.) as f32; 4]; let (l, u, wf, hf) = (x as f32, y as f32, w as f32, h as f32);
        c.no_clip(); c.rrect(l, u, wf, hf, &r, C_TAB, None); c.rrect(l, u, wf, hf, &r, edge, Some(&[1.; 4])); for (i, s) in text.iter().enumerate() { c.text(&f, l + px as f32, u + py as f32 + i as f32 * line as f32, s, C_TXT, 0.); }
        for q in y.max(0)..(y + h).min(sh) { for v in c.row(q, x, (x + w).min(c.w as i32)) { *v &= 0xFF_FFFF; } }   // encima de esto no se ve ningún marco
    }
    pub(super) fn paint_hint(&self, c: &mut Canvas, y0: i32, sh: i32) {
        let Some(b) = &self.hint.on else { return }; let Some(t) = self.tabs.get(self.cur).filter(|t| t.page_gen == b.gen_) else { return }; let Some(p) = &t.page else { return }; let (w, h) = self.hint_size(&b.text);
        let (x, low, top) = match b.at { Some((x, y)) => (x, y + self.p(20.), y - self.p(6.)), None => match p.lay.shown(&p.sty.v, b.n, [t.sx, t.sy], p.env.vh) { Some([x, y, _, q]) => ((x - t.sx) as i32, (y - t.sy + q) as i32 + self.p(6.), (y - t.sy) as i32 - self.p(6.)), None => ((self.vw - w) / 2, self.p(10.), 0) } };
        let y = if low + h > self.vh && top >= h { top - h } else { low.min(self.vh - h).max(0) }; self.puff(c, x, y, y0, sh, &b.text, if b.at.is_some() { C_OFF } else { C_BAD });
    }
}
