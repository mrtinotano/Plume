//! Pantalla completa: la que pide una web (un vídeo, un juego) y la de F11. Quien la pone y la quita es la ventana, y siempre dice quién la ha pedido y cómo se sale.
use super::*;
use super::kids::KID;

#[derive(Default)] pub(super) struct Full {
    /** con F11 */ hand: bool, /** la página que la ha pedido */ by: Option<(u32, u32)>, /** lo que falta por decir a las páginas en cuanto la ventana haya cambiado de tamaño: a cuál, qué elemento suyo y si entra o sale */ tell: Vec<((u32, u32), Id, bool)>, ready: bool, note: Option<(String, Instant)>,
    /** en la página: el elemento que la ha pedido y espera */ want: Id, /** la página que tiene el ratón cogido (`requestPointerLock`) */ tie: Option<(u32, u32)>,
}
impl Full { /** ¿La ha pedido una web? */ pub fn by(&self) -> bool { self.by.is_some() } #[cfg(test)] pub fn said(&self) -> String { self.note.as_ref().map_or(String::new(), |n| n.0.clone()) } }
const SHOWN: Duration = Duration::from_secs(4);

impl App {
    pub(super) fn whole(&self) -> bool { self.full_.hand || self.full_.by.is_some() }
    // ---------- la ventana ----------
    /// F11.
    pub(super) fn full_key(&mut self) { let was = self.whole(); if was { self.full_.hand = false; self.full_.note = None; self.full_off(); self.cmd(Cmd::View); } else { self.full_.hand = true; self.full_note("Pantalla completa".into(), "F11"); } if was != self.whole() { self.cmd(Cmd::Full(!was, false)); } }
    fn full_note(&mut self, s: String, key: &str) { let how = if hands::touch() { "Vuelve atrás para salir".into() } else { format!("Pulsa {key} para salir") }; self.full_.note = Some((format!("{} · {}", loc(&s), loc(&how)), Instant::now())); self.cmd(Cmd::View); }
    /// Una página la pide, o la deja. Solo la que está delante, y si la persona acaba de tocar algo en ella.
    pub(super) fn full_ask(&mut self, me: (u32, u32), on: bool, ok: bool) {
        if !on { if self.full_.by.is_some_and(|b| self.full_way(b).iter().any(|w| w.0 == me)) { self.full_off(); } return; }
        let way = self.full_way(me); if !ok || self.full_.by.is_some() || way.is_empty() || self.talking() { self.full_.tell.push((me, NONE, false)); self.full_.ready = true; return; }
        let was = self.whole(); let who = self.full_who(me); self.full_.by = Some(me); self.full_.ready = was; self.full_.tell = way.into_iter().map(|(w, n)| (w, n, true)).collect(); self.full_note(format!("{who} está a pantalla completa"), "Esc"); if !was { self.end_edit(); } self.cmd(Cmd::Full(true, true)); self.acted = None;
    }
    fn full_who(&self, me: (u32, u32)) -> String { let u = if me.0 < KID { self.tabs.iter().find(|t| t.id == me.0).map(|t| t.away.as_ref().map(|a| &a.url).or(t.page.as_ref().map(|p| &p.url)).unwrap_or(&t.url).clone()) } else { self.split.kids.l.iter().find(|k| k.id == me.0).and_then(|k| k.away.as_ref()).map(|a| a.url.clone()) }; match net::host(&u.unwrap_or_default()) { h if h.is_empty() => loc("Esta página").into(), h => net::brief(&h) } }
    /// Esa página y las que la contienen, de dentro afuera, con el elemento de cada una. Vacío si ya no está o no se le deja.
    fn full_way(&self, me: (u32, u32)) -> Vec<((u32, u32), Id)> {
        let (mut l, mut at) = (vec![(me, NONE)], me); while at.0 >= KID { let Some(k) = self.split.kids.l.iter().find(|k| k.id == at.0 && k.away.as_ref().is_some_and(|a| a.gen_ == at.1)) else { return vec![] }; if !k.fills() { return vec![]; } at = k.up; l.push((at, k.node)); }
        if self.tabs.get(self.cur).is_some_and(|t| t.id == at.0 && t.away.as_ref().map_or(t.page_gen, |a| a.gen_) == at.1) { l } else { vec![] }
    }
    pub(super) fn full_off(&mut self) {
        let Some(me) = self.full_.by.take() else { return }; self.full_.note = None; let way = self.full_way(me); self.full_.tell = if way.is_empty() { vec![(me, NONE, false)] } else { way.into_iter().map(|(w, n)| (w, n, false)).collect() }; self.full_.ready = self.full_.hand; self.cmd(Cmd::Full(self.full_.hand, false)); self.cmd(Cmd::View);
    }
    /// Se acaba si la página que la pidió ya no es la que se ve, y se dice lo que falte por decir.
    pub(super) fn full_tick(&mut self) -> Option<Duration> {
        if let Some(me) = self.full_.by { if self.full_way(me).is_empty() || self.talking() { self.full_off(); } }
        if let Some(me) = self.full_.tie { if self.full_way(me).is_empty() || self.talking() || self.hidden { self.untie(); } }
        if self.full_.ready { self.full_.ready = false; for (to, n, on) in std::mem::take(&mut self.full_.tell) { let here = self.tabs.iter().position(|t| t.id == to.0 && t.away.is_none() && t.page_gen == to.1); if let Some(i) = here { self.full_in(i, n, on); } else { self.tell_page(to, In::Full((n, on))); } } }
        let t = self.full_.note.as_ref()?.1.elapsed(); if t < SHOWN { return Some(SHOWN - t); } self.full_.note = None; self.cmd(Cmd::View); None
    }
    /// La ventana ya tiene su tamaño nuevo.
    pub(super) fn full_sized(&mut self) { self.full_.ready = true; }
    pub(super) fn paint_full(&self, c: &mut Canvas, y0: i32, sh: i32) {
        let Some((s, _)) = &self.full_.note else { return }; let f = font_at(font_family(b"system-ui"), self.p(15.), 400, false); let (w, h, t) = (f.width(s) as i32 + self.p(40.), self.p(44.), self.p(28.) - y0); if t >= sh || t + h <= 0 { return; }
        let l = (self.vw - w) / 2; c.no_clip(); c.rrect(l as f32, t as f32, w as f32, h as f32, &[self.p(10.) as f32; 4], C_TAB, None); c.rrect(l as f32, t as f32, w as f32, h as f32, &[self.p(10.) as f32; 4], C_OFF, Some(&[1.; 4])); c.text(&f, (l + self.p(20.)) as f32, t as f32 + (h as f32 - (f.asc + f.desc) as f32) / 2., s, C_TXT, 0.);
    }
    // ---------- el ratón de los juegos ----------
    /// Una página quiere que el ratón no se vea ni salga de ella, y saber solo cuánto se mueve; o lo suelta. Las mismas condiciones que para llenar la pantalla.
    pub(super) fn tie_ask(&mut self, me: (u32, u32), on: bool, ok: bool) {
        if !on { if self.full_.tie == Some(me) { self.untie(); } return; } if self.full_.tie == Some(me) { return; }
        if !ok || self.full_.tie.is_some() || self.full_way(me).is_empty() || self.talking() { return self.tell_page(me, In::Tied(false)); }
        let who = self.full_who(me); self.full_.tie = Some(me); self.full_note(format!("{who} ha cogido el ratón"), "Esc"); self.cmd(Cmd::Tie(true)); self.tell_page(me, In::Tied(true));
    }
    /// Se lo devuelve a la persona.
    pub fn untie(&mut self) { if let Some(me) = self.full_.tie.take() { self.full_.note = None; self.cmd(Cmd::Tie(false)); self.cmd(Cmd::View); self.tell_page(me, In::Tied(false)); } }
    pub(super) fn is_tied(&self) -> bool { self.full_.tie.is_some() }
    /// Cuánto se ha movido.
    pub fn shoved(&mut self, x: i32, y: i32) { if let Some(me) = self.full_.tie { self.tell_page(me, In::Shove((x, y))); } }
    // ---------- la página ----------
    /// Un script la pide para `n`, o quiere salir.
    pub(super) fn full_want(&mut self, i: usize, n: Id) {
        let on = n != NONE; let ok = i == self.cur && self.gesture() && self.tabs[i].page.as_ref().is_none_or(|p| p.csp.may("fullscreen", &p.url)); let me = (self.tabs[i].id, self.tabs[i].page_gen); if on { if !ok { return self.full_in(i, NONE, false); } self.full_.want = n; }
        if let Some(l) = link() { l.send(me.0, me.1, Out::Full(on)); } else { self.full_ask(me, on, ok); }
    }
    /// La ventana dice que ya está, o que ya no. `n`: si lo que llena la pantalla es un marco, cuál.
    pub(super) fn full_in(&mut self, i: usize, n: Id, on: bool) {
        let want = std::mem::replace(&mut self.full_.want, NONE); let n = if n == NONE { want } else { n }; let Some(p) = self.tabs.get_mut(i).and_then(|t| t.page.as_mut()) else { return }; let old = std::mem::replace(&mut p.dom.full, NONE); if old != NONE { p.raise(old, 4, false); }
        let to = if on && (n as usize) < p.dom.n.0.len() && p.dom.attached(n) { p.dom.full = n; let html = n == p.dom.html; p.raise(n, 4, !html); n } else { old }; p.style_dirty = true; self.cmd(Cmd::View); if i == self.cur { self.ensure(); } if self.js_do(i, |v| web::tell(v, "full", (to != NONE).then_some(to), &[], &[on as u8 as f64])) { self.js(i, 30); }
        if on && self.tabs[i].page.as_ref().is_some_and(|p| p.dom.full == NONE) { if let Some(l) = link() { let t = &self.tabs[i]; l.send(t.id, t.page_gen, Out::Full(false)); } }
    }
}
