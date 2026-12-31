//! La pestaña que enseña un PDF: lo que hacen los botones de su barra y lo que pide el que lo dibuja.
use super::*;

impl App {
    /// Un rato para el PDF que se está viendo.
    pub(super) fn pdf_tick(&mut self) -> Option<Duration> {
        if self.hidden || self.tabs.get(self.cur)?.page.as_ref()?.pdf.is_none() || !self.ensure() { return None; }
        let (cur, dpi, zoom, typing) = (self.cur, self.dpi, self.zoom, self.edit.is_some()); let t = &mut self.tabs[cur]; let sy = t.sy; let p = t.page.as_mut()?; let mut v = p.pdf.take()?;
        let r = catch_unwind(AssertUnwindSafe(|| v.tick(p, sy, dpi, zoom, typing))); p.pdf = Some(v); let Ok(r) = r else { self.broken(); return None };
        if let Some([x, y]) = r.to { (t.sx, t.sy) = (x, y); t.keep = None; self.sync_scroll(); } if r.open { self.ensure(); if self.t().sy == 0. { self.scroll_to_frag(); } self.sync_scroll(); self.show_title(); }
        if r.found { self.ensure(); if let Some(p) = &mut self.t().page { p.rescan(); } self.find_show(); } if r.paint || r.open || r.found { self.cmd(Cmd::View); }
        if let Some(b) = r.file { let t = &self.tabs[cur]; let name = t.page.as_ref()?.pdf.as_ref()?.name().to_string(); let made = (b.len() <= wire::FIT).then(|| ("application/pdf".into(), b)); let url = t.url.clone(); self.wants_save(cur, name, url, made); }   // si no cabe en un recado, se vuelve a pedir
        r.wake
    }
    /// Un botón de la barra, o la tecla Intro en el número de página o en la contraseña.
    pub(super) fn pdf_do(&mut self, by: Id) {
        let cur = self.cur; let t = &mut self.tabs[cur]; let Some(p) = &mut t.page else { return }; let what = if by == NONE { String::new() } else { p.dom.attr(by, a!("name")).text() }; let said = |p: &mut Page, id: &str| { let id = exact(id.as_bytes()); let n = p.dom.all(DOC).find(|&n| p.dom.n[n].id == id); n.map_or(String::new(), |n| p.ctl(n).value.clone()) };
        let (pass, page) = (said(p, "k"), said(p, "n")); let Some(v) = &mut p.pdf else { return };
        match &what[..] {
            "menos" => v.scale(0.8), "mas" => v.scale(1.25), "justo" => v.scale(1.), "ancho" => v.stretch(), "guardar" => v.file(), "imprimir" => self.wants_print(cur, NONE), _ if v.locked => v.unlock(pass),
            _ => if let Ok(n) = page.trim().parse::<usize>() { let u = format!("{}#page={}", bare(&t.url), n.clamp(1, v.pages().max(1))); self.hop(cur, &u, true); }
        } self.cmd(Cmd::View);
    }
}
#[cfg(test)] impl App {
    /// Llega un documento, como si viniera de la red.
    pub fn test_page(&mut self, url: &str, ctype: &str, body: Vec<u8>) { if self.tabs.is_empty() { self.open("about:inicio", true); } let t = &mut self.tabs[self.cur]; t.gen_ += 1; let req = Request { url: url.into(), tab: t.id, page_gen: t.gen_, ..Default::default() }; self.on_response(Response { req, url: url.into(), ctype: ctype.into(), body, status: 200, ..Default::default() }); }
    pub fn test_big(&mut self) -> [f32; 3] { self.t().page.as_mut().unwrap().pdf.as_mut().unwrap().scale(8.); self.run(); let vw = self.vw as f32; let t = self.t(); [t.sx, t.page.as_ref().unwrap().lay.w, vw] }
    pub fn test_text(&mut self) -> String { self.t().page.as_ref().map_or(String::new(), |p| p.lay.text.clone()) }
    pub fn test_title(&mut self) -> String { self.t().page.as_ref().map_or(String::new(), |p| p.title.clone()) }
    pub fn test_links(&mut self) -> Vec<String> { let d = &self.t().page.as_ref().unwrap().dom; d.all(crate::html::DOC).filter(|&n| is!(d.n[n].tag, "a")).map(|n| d.attr(n, a!("href")).text()).collect() }
    pub fn test_find(&mut self, s: &str) { self.find_in(s, 0); }
    pub fn test_found(&mut self) -> (u32, u32) { self.t().page.as_ref().unwrap().found() }
    pub fn test_copy(&mut self) -> String { self.cmds.clear(); self.select_all(); self.copy(); self.cmds.iter().find_map(|c| if let Cmd::Copy(s) = c { Some(s.clone()) } else { None }).unwrap_or_default() }
}
