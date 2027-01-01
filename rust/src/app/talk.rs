//! Los avisos y las preguntas de una web (`alert`, `confirm` y `prompt`). La web espera, parada, a que conteste la persona; la barra y las demás pestañas siguen funcionando.
use super::*;
use super::ext_ui::{Hit, wrap};
use super::split::cap;

/// `kind`: 0 avisa, 1 pregunta sí o no, 2 pide que se escriba algo. `word`: lo escrito.
struct Dlg { proc_: u32, at: (u32, u32), kind: u8, who: String, text: String, word: String, typing: Option<(i32, i32)>, more: bool, born: Instant }
/// Los que esperan, y cuántos lleva cada página (`MUTE`: la persona no quiere más).
#[derive(Default)] pub(super) struct Talk { l: Vec<Dlg>, n: Vec<((u32, u32), u32)> }
const MUTE: u32 = u32::MAX; pub(super) const TALK: usize = usize::MAX - 3;
/// Lo que tarda en valer una tecla: quien estaba escribiendo no contesta sin querer.
const EARLY: Duration = Duration::from_millis(400);

impl App {
    /// ¿Sigue ahí la página que pregunta? Si la persona ya va a otra, no.
    fn talk_on(&self, id: u32, at: (u32, u32)) -> bool { self.tabs.iter().any(|t| t.id == at.0 && (!t.loading || t.gen_ == at.1) && t.coming.as_ref().is_none_or(|c| c.gen_ == at.1) && [&t.away, &t.coming, &t.stale].into_iter().flatten().any(|a| a.proc_ == id && a.gen_ == at.1)) }
    pub(super) fn talk_new(&mut self, id: u32, at: (u32, u32), site: &str, (kind, text, word): (u8, String, String)) {
        let seen = match self.talks.n.iter_mut().find(|n| n.0 == at) { Some(n) => { n.1 = n.1.saturating_add(1); n.1 } None => { self.talks.n.push((at, 1)); 1 } };
        if seen == MUTE || kind > 2 || !self.talk_on(id, at) || self.talks.l.iter().any(|d| d.proc_ == id) { return self.split.send(id, 0, 0, In::Is(None)); }
        self.talks.l.push(Dlg { proc_: id, at, kind, who: match net::host(site) { h if h.is_empty() => loc("Esta página dice").into(), h => loc(&format!("{} dice", net::brief(&h))).into() }, text: cap(text, 4000), word: cap(word, 2000), typing: None, more: seen > 1, born: Instant::now() }); if self.talk_at().is_some() { self.end_edit(); self.find_rest(); self.cmd(Cmd::FocusView); } self.cmd(Cmd::View); self.cmd(Cmd::Flash);
    }
    /// El de la pestaña que se está viendo.
    fn talk_at(&self) -> Option<usize> { let t = self.tabs.get(self.cur)?.id; self.talks.l.iter().position(|d| d.at.0 == t) }
    pub(super) fn talking(&self) -> bool { self.under.is_none() && self.talk_at().is_some() }
    pub(super) fn talk_typing(&self) -> bool { self.talks.l.iter().any(|d| d.typing.is_some()) }
    pub(super) fn talk_text(&mut self, s: String) { if let Some(d) = self.talks.l.iter_mut().find(|d| d.typing.is_some()) { d.word = s; } }
    fn talk_end(&mut self, k: usize, ok: bool, mute: bool) {
        let d = self.talks.l.remove(k); if mute { if let Some(n) = self.talks.n.iter_mut().find(|n| n.0 == d.at) { n.1 = MUTE - 1; } } if d.typing.is_some() { self.cmd(Cmd::Edit(None)); } self.split.send(d.proc_, 0, 0, In::Is(ok.then(|| d.word.into_bytes()))); self.cmd(Cmd::FocusView); self.cmd(Cmd::View);
    }
    /// Quita los de páginas que ya no están y pone el cuadro de escribir donde toca.
    pub(super) fn talk_tick(&mut self) {
        if self.talks.n.is_empty() { return; } while let Some(k) = (0..self.talks.l.len()).find(|&k| !self.talk_on(self.talks.l[k].proc_, self.talks.l[k].at)) { self.talk_end(k, false, false); }
        self.talks.n = std::mem::take(&mut self.talks.n).into_iter().filter(|n| self.tabs.iter().any(|t| t.id == n.0.0 && [&t.away, &t.coming, &t.stale].into_iter().flatten().any(|a| a.gen_ == n.0.1))).collect();
        let on = self.talk_at(); for k in 0..self.talks.l.len() { if Some(k) != on && self.talks.l[k].typing.take().is_some() { self.cmd(Cmd::Edit(None)); } } let Some(k) = on.filter(|&k| self.talks.l[k].kind == 2) else { return };
        let (f, [x, y, w, _], _) = self.talk_box(k); let h = f.asc + f.desc; let to = (x + self.p(30.), y - self.p(104.) + (self.p(36.) - h) / 2); let d = &mut self.talks.l[k]; match d.typing { Some(at) if at == to => {} Some(_) => { d.typing = Some(to); self.cmd(Cmd::Place(to.0, to.1)); }
            None => { d.typing = Some(to); let text = d.word.clone(); self.end_edit(); self.cmd(Cmd::FocusView); self.cmd(Cmd::Edit(Some(Box::new(EditBox { x: to.0, y: to.1, w: w - self.p(60.), h, text, multi: false, password: false, max: 0, lock: false, cue: Default::default(), font: f, fg: C_TXT & 0xFF_FFFF, bg: C_BG & 0xFF_FFFF, login: 0 })))); } }
    }
    /// Letra; izquierda, **abajo**, ancho y alto; y el texto, ya partido.
    fn talk_box(&self, k: usize) -> (Rc<Font>, [i32; 4], Vec<String>) { let d = &self.talks.l[k]; let f = font_at(font_family(b"system-ui"), self.p(14.), 400, false); let w = self.p(460.).min(self.vw - self.p(16.)).max(self.p(120.)); let l = wrap(&f, &d.text, (w - self.p(40.)) as f32, 18); let h = self.p(48.) + l.len() as i32 * self.p(20.) + self.p(if d.kind == 2 { 116. } else { 72. }); let y = self.p(10.); (f, [(self.vw - w) / 2, y + h, w, h], l) }
    /// Los botones, de derecha a izquierda: qué dicen, dónde empiezan y lo que ocupan.
    fn talk_btns(&self, k: usize) -> Vec<(&'static str, i32, i32)> { let d = &self.talks.l[k]; let (f, [x, _, w, _], _) = self.talk_box(k); let mut to = x + w - self.p(20.); let mut o = vec![]; for (s, on) in [("Aceptar", true), ("Cancelar", d.kind > 0), ("Que no pregunte más", d.more)] { if on { let n = f.width(&loc(s)) as i32 + self.p(32.); to -= n; o.push((s, to, n)); to -= self.p(8.); } } o }
    pub(super) fn talk_hit(&self, x: i32, y: i32) -> Option<Hit> { let k = self.talk_at()?; let (_, [_, end, ..], _) = self.talk_box(k); let on = y >= end - self.p(52.) && y < end - self.p(16.); Some(self.talk_btns(k).iter().find(|b| on && x >= b.1 && x < b.1 + b.2).map_or(Hit::Body, |b| Hit::Button(match b.0 { "Aceptar" => 0, "Cancelar" => 1, _ => 2 }))) }
    pub(super) fn talk_click(&mut self, h: Hit) { if let (Some(k), Hit::Button(b)) = (self.talk_at(), h) { self.talk_end(k, b == 0, b == 2); } }
    /// Una tecla; dice si es para el aviso.
    pub(super) fn talk_key(&mut self, k: Key, how: u8) -> bool { let Some(i) = self.talk_at().filter(|_| self.under.is_none()) else { return false }; if how == 0 && self.talks.l[i].born.elapsed() > EARLY { match k { Key::Enter | Key::Space => self.talk_end(i, true, false), Key::Esc => self.talk_end(i, false, false), _ => {} } } true }
    pub(super) fn paint_talk(&self, c: &mut Canvas, y0: i32, sh: i32) {
        let Some(k) = self.talk_at() else { return }; let d = &self.talks.l[k]; let (f, [x, end, w, h], l) = self.talk_box(k); let p = |v: f32| self.p(v) as f32; c.no_clip(); c.fill(0., 0., c.w as f32, sh as f32, 0x8000_0000); let (x, t, w, h) = (x as f32, (end - h - y0) as f32, w as f32, h as f32);
        c.rrect(x, t, w, h, &[p(12.); 4], C_TAB, None); c.rrect(x, t, w, h, &[p(12.); 4], C_OFF, Some(&[1.; 4])); c.set_clip([x as i32, t as i32, (x + w - p(20.)) as i32, (t + h) as i32]); let b = font_at(font_family(b"system-ui"), self.p(15.), 600, false); c.text(&b, x + p(20.), t + p(16.), &d.who, C_TXT, 0.);
        for (i, s) in l.iter().enumerate() { c.text(&f, x + p(20.), t + p(48.) + i as f32 * p(20.), s, C_TXT, 0.); } if d.kind == 2 { c.rrect(x + p(20.), t + h - p(104.), w - p(40.), p(36.), &[p(8.); 4], C_BG, None); } c.no_clip();
        for (s, l, n) in self.talk_btns(k) { let main = s == "Aceptar"; c.rrect(l as f32, t + h - p(52.), n as f32, p(36.), &[p(18.); 4], if main { C_ON } else { C_BG }, None); c.text(&f, l as f32 + p(16.), t + h - p(52.) + (p(36.) - (f.asc + f.desc) as f32) / 2., &loc(s), if main { C_BG } else { C_TXT }, 0.); }
    }
}
