//! Seleccionar texto con el ratón o el teclado, y copiarlo.
use super::*;

/// Lo más que se copia de una vez.
const CLIP: usize = 16 << 20;
/// La selección que lleva el ratón: dónde se pulsó, contado desde el principio de la página; si ahí se puede seleccionar; si ya se está arrastrando; cuántas veces seguidas se ha pulsado, y cuándo y dónde fue la última; y cuándo se vuelve a mover la página, si el ratón se ha salido de ella.
#[derive(Default)] pub(super) struct Pull { at: (f32, f32), ok: bool, on: bool, times: u8, last: Option<(Instant, i32, i32)>, next: Option<Instant> }

impl App {
    /// Se ha apretado el botón en la página.
    pub(super) fn pull_at(&mut self, x: i32, y: i32) {
        let near = self.p(4.); let t = &self.tabs[self.cur]; let at = (x as f32 + t.sx, y as f32 + t.sy); let p = &mut self.pull; let again = p.last.is_some_and(|(t, a, b)| t.elapsed() < Duration::from_millis(500) && (a - x).abs() <= near && (b - y).abs() <= near); *p = Pull { at, times: if again { p.times % 3 + 1 } else { 1 }, last: Some((Instant::now(), x, y)), ..Default::default() };
    }
    /// Empieza a seleccionar donde se ha pulsado: letra a letra, la palabra (dos veces) o la línea (tres). `more`: alarga lo que hubiera.
    pub(super) fn mark(&mut self, n: Id, more: bool) {
        if !self.ensure() { return; } let (vw, (x, y), times) = (self.vw as f32, self.pull.at, self.pull.times); let t = self.t(); let from = (t.sx, t.sy); let Some(p) = &mut t.page else { return }; let d = &p.dom;
        let own = n != NONE && (d.way(n).find_map(|k| p.sty.of.get(k as usize).filter(|s| s[0] != NONE)).is_some_and(|s| p.sty.v[s[0] as usize].i.nosel) || d.way(n).any(|k| is!(d.n[k].tag, "button" | "input" | "select" | "textarea" | "canvas" | "video" | "audio" | "iframe" | "embed") || ieq(d.attr(k, a!("draggable")), b"true"))); if own { if d.is_text(n) && p.unselect() { self.cmd(Cmd::View); } return; }
        let host = if n == NONE { NONE } else { d.writing(n) }; if times == 1 && host != NONE { if let Some(at) = p.stop_near(host, x, y) { let a = p.spots().filter(|_| more).map_or(at, |s| s.0); p.select_at(a, at); self.pull.ok = true; self.cmd(Cmd::View); return; } }
        let did = match p.near(x, y, from, vw) { None => p.unselect(), Some(o) => { let (a, b) = match times { 2 => p.word(o), 3 => p.line(o), _ => (p.picked().filter(|_| more).map_or(o.0, |s| s.0), o.0) }; p.select(a, b) } }; self.pull.ok = true; if did { self.cmd(Cmd::View); }
    }
    /// El ratón se mueve con el botón apretado.
    pub(super) fn pull_to(&mut self, x: i32, y: i32) {
        if !self.held || !self.pull.ok || self.grip.is_some() { return; } let (far, vw, vh, at, on) = (self.p(4.) as f32, self.vw as f32, self.vh, self.pull.at, self.pull.on); let t = self.t(); let from = (t.sx, t.sy); let q = (x as f32 + from.0, y as f32 + from.1); if !on && (q.0 - at.0).hypot(q.1 - at.1) < far { return; }
        let did = t.page.as_mut().is_some_and(|p| p.near(q.0, q.1, from, vw).zip(p.picked()).is_some_and(|((o, _), (a, _))| p.select(a, o))); self.pull.on = true; self.pull.next = (y < 0 || y >= vh).then(|| Instant::now() + Duration::from_millis(30)); if did { self.cmd(Cmd::View); }
    }
    /// Se ha soltado el botón. Dice si ha servido para seleccionar: entonces no es un clic.
    pub(super) fn pull_end(&mut self) -> bool { let on = std::mem::take(&mut self.pull.on); (self.pull.ok, self.pull.next) = (false, None); on && self.tabs[self.cur].page.as_ref().is_some_and(|p| p.picked().is_some_and(|s| s.0 != s.1)) }
    /// Con el ratón fuera de la página, la página sigue.
    pub(super) fn pull_tick(&mut self) -> Option<Duration> {
        let d = self.pull.next?.saturating_duration_since(Instant::now()); if !d.is_zero() { return Some(d); } self.pull.next = None; let (x, y) = self.mouse?; if !self.held { return None; } let by = if y < 0 { y } else { y - self.vh + 1 } as f32; let to = self.t().sy + by.clamp(-60., 60.); self.scroll_to(to); self.pull_to(x, y); self.pull.next.map(|_| Duration::from_millis(30))
    }
    pub(super) fn select_all(&mut self) { if self.ensure() && self.t().page.as_mut().is_some_and(|p| p.select_all()) { self.cmd(Cmd::View); } }
    pub(super) fn copy(&mut self) { if self.ensure() { let s = self.t().page.as_mut().map_or(String::new(), |p| match &mut p.pdf { Some(v) if v.all => v.whole(), _ => p.chosen() }); self.clip(s); } }
    /// Al portapapeles, que es cosa de la ventana.
    pub(super) fn clip(&mut self, s: String) { if s.is_empty() || s.len() > CLIP { return; } let t = &self.tabs[self.cur]; match link() { Some(l) => l.send(t.id, t.page_gen, Out::Copy(s)), None => self.cmd(Cmd::Copy(s)) } }
    /// Una web quiere copiar algo: solo si la persona acaba de hacer algo en ella.
    pub(super) fn page_copies(&mut self, s: String) { if self.lately() && s.len() <= CLIP { self.cmd(Cmd::Copy(s)); } }
}
