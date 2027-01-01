//! La barra: las pestañas (con su icono, si suenan, y moverlas con el ratón), cómo se llama cada botón, la fila de favoritos, el tamaño de cada web y las ventanas privadas.
use super::*;
use super::ext_ui::Pick;
use super::past::FOLD;

/// Lado de los iconos de las webs, y lo que ocupan.
pub(super) const ICON: i32 = 32; pub(super) const ICON_LEN: usize = (ICON * ICON * 4) as usize;
/// La pestaña que lleva el ratón: cuál, por dónde está cogida, dónde se pulsó, dónde va, y si ya se ha movido.
#[derive(Clone, Copy)] struct Hold { id: u32, grab: f32, from: i32, x: i32, on: bool }
/// `over`: sobre qué está el ratón (0: nada). `rest`: dónde se paró y cuándo. `tip`: qué dice el bocadillo, dónde y hasta cuándo. `mutes`: sitios callados. `noise`: qué pestañas suenan.
#[derive(Default)] pub(super) struct Bar { hold: Option<Hold>, over: u32, rest: Option<(i32, Instant)>, tip: Option<(String, i32, Instant)>, pub mutes: Vec<String>, noise: Vec<(u32, u8)>, /** no se guarda nada de lo que se hace */ pub private: bool, /** se maneja con los dedos */ pub touch: bool }
type Spot = (u32, [i32; 4], String);
const PLUS: u32 = 5000; const TOOL: u32 = 6000; const EXT: u32 = 7000; const STAR: u32 = 8000; const MORE: u32 = 9000;
pub(super) const C_PRIV: u32 = 0xFF2D_2140; const C_OVER: u32 = 0xFF3C_3F46;

/// Pone un dibujo cuadrado de lado `n` encima de lo que haya.
fn stamp(c: &mut Canvas, px: &[u32], x: i32, y: i32, n: i32) {
    if x < 0 || y < 0 || x + n > c.w || y + n > c.h { return; } for r in 0..n { for (q, &s) in c.row(y + r, x, x + n).iter_mut().zip(&px[(r * n) as usize..]) { let a = 255 - (s >> 24); let k = |b: u32| ((s >> b & 255) + ((*q >> b & 255) * a + 127) / 255).min(255); *q = 0xFF00_0000 | k(16) << 16 | k(8) << 8 | k(0); } }
}
/// El nombre, sin pasar de ese ancho.
fn short(f: &Font, s: &str, w: f32) -> String { if f.width(s) <= w { return s.into(); } let mut t: String = s.chars().take(80).collect(); while !t.is_empty() && f.width(&t) + f.width("…") > w { t.pop(); } t + "…" }
/// Con qué nombre se recuerda el tamaño de una web. Las páginas propias van juntas.
fn size_key(u: &str) -> String { let h = net::host(u); format!("zoom:{}", if h.is_empty() { "propias" } else { h.strip_prefix("www.").unwrap_or(&h) }) }

impl App {
    fn left(&self) -> f32 { self.p(6.) as f32 }
    pub(super) fn tab_w(&self) -> f32 { ((self.win_w - self.p(48.)) as f32 / self.tabs.len().max(1) as f32).clamp(1., self.p(230.) as f32) }
    /// ¿Cabe la cruz de cerrar en esa pestaña?
    pub(super) fn crossed(&self, i: usize) -> bool { let tw = self.tab_w(); tw > self.p(60.) as f32 || i == self.cur && tw > self.p(44.) as f32 }
    pub(super) fn stars_h(&self) -> i32 { if !self.phone() && self.prefs.get("barra") == "si" && !self.log.stars.is_empty() { self.p(30.) } else { 0 } }
    /// Qué hay en la barra, dónde y cómo se llama.
    fn bar_spots(&self) -> Vec<Spot> {
        let mut o: Vec<Spot> = vec![]; if self.tabs.is_empty() || self.phone() { return o; } let (th, tw, x0, p) = (self.tab_h(), self.tab_w(), self.left(), |v: f32| self.p(v)); let mut add = |k: u32, x: i32, y: i32, x2: i32, y2: i32, s: String| o.push((k, [x, y, x2, y2], if matches!(k, PLUS | MORE..) || (TOOL..TOOL + 9).contains(&k) { loc(&s).into() } else { s }));
        for (i, t) in self.tabs.iter().enumerate() { let x = x0 + i as f32 * tw; add(i as u32 + 1, x as i32, p(6.), (x + tw) as i32, th, t.name().chars().take(200).collect()); } let x = (x0 + self.tabs.len() as f32 * tw) as i32; add(PLUS, x, p(6.), x + p(32.), th, "Pestaña nueva (Ctrl+T)".into());
        let (t, w) = (&self.tabs[self.cur], self.bar_w()); let (y, y2) = (th + p(5.), th + p(37.)); add(TOOL, p(6.), y, p(38.), y2, "Atrás (Alt+Izquierda)".into()); add(TOOL + 1, p(40.), y, p(72.), y2, "Adelante (Alt+Derecha)".into()); add(TOOL + 2, p(74.), y, p(106.), y2, if t.loading { "Parar" } else { "Volver a cargar (F5)" }.into());
        if self.seal > 0 { add(TOOL + 7, p(118.), y, p([0., 144., 208.][self.seal as usize]), y2, if self.seal == 1 { "Conexión cifrada: nadie por el camino puede leer ni cambiar lo que ves. No dice si la web es de fiar" } else { "Conexión sin cifrar: quien esté por el camino puede leer y cambiar lo que ves" }.into()); }
        if let Some([a, b]) = self.star_at() { add(TOOL + 3, a, y, b, y2, if self.starred() { "Quitar de favoritos (Ctrl+D)" } else { "Guardar en favoritos (Ctrl+D)" }.into()); } let n = self.ext_btns().len() as i32; for (k, e) in self.ext_btns().iter().enumerate() { let x = w - p(94.) - (n - k as i32) * p(32.); add(EXT + k as u32, x, y, x + p(32.), y2, self.btn_title(e, t.id)); }
        let (on, cut) = t.page.as_ref().map(|p| (p.filter, p.blocked)).or(t.away.as_ref().map(|a| (a.filter, a.blocked))).unwrap_or_default(); add(TOOL + 4, w - p(90.), y, w - p(40.), y2, if !web(&t.url) { "Bloqueador de anuncios".into() } else if on { format!("Bloqueador de anuncios: {cut} bloqueados aquí. Pulsa para quitarlo en esta web") } else { "Bloqueador quitado en esta web. Pulsa para ponerlo".into() });
        add(TOOL + 5, w - p(38.), y, w - p(4.), y2, "Extensiones".into()); add(TOOL + 6, w, y, w + p(32.), y2, "Menú".into());
        if self.stars_h() > 0 { let f = self.bar_font(); let y = th + p(42.); let mut x = p(8.); let l = self.shelf(); for (k, (name, _)) in l.iter().enumerate() { let n = f.width(&short(&f, name, p(150.) as f32)) as i32 + p(20.); if x + n > self.win_w - p(40.) { add(MORE + k as u32, self.win_w - p(34.), y, self.win_w - p(6.), y + p(26.), "Más favoritos".into()); break; } add(STAR + k as u32, x, y, x + n, y + p(26.), String::new()); x += n + p(2.); } }
        o
    }
    fn bar_font(&self) -> Rc<Font> { font_at(font_family(b"system-ui"), self.p(12.), 400, false) }
    /// Lo que hay en la fila de favoritos: los sueltos y, detrás, las carpetas con lo suyo.
    fn shelf(&self) -> Vec<(String, Vec<(String, String)>)> {
        let mut o: Vec<(String, Vec<(String, String)>)> = vec![]; let mut dirs: Vec<(String, Vec<(String, String)>)> = vec![]; for (u, s) in &self.log.stars { let (dir, name) = s.split_once(FOLD).unwrap_or(("", s)); let name = if name.is_empty() { super::past::bare(u) } else { name }.to_string(); if dir.is_empty() { o.push((name.clone(), vec![(name, u.clone())])); } else { match dirs.iter_mut().find(|d| d.0 == dir) { Some(d) => d.1.push((name, u.clone())), None => dirs.push((dir.into(), vec![(name, u.clone())])) } } }
        dirs.sort_by_key(|d| d.0.to_lowercase()); o.extend(dirs.into_iter().map(|(d, l)| (format!("{} \u{25BE}", d.replace('/', " › ")), l))); o
    }
    fn on_shelf(&self, k: u32) -> bool { (STAR..MORE + 1000).contains(&k) }
    /// Pulsa un favorito de la fila, o saca lo que hay en su carpeta.
    pub(super) fn shelf_click(&mut self, x: i32, y: i32, middle: bool) {
        let Some((k, r, _)) = self.bar_spots().into_iter().find(|s| self.on_shelf(s.0) && x >= s.1[0] && x < s.1[2] && y >= s.1[1]) else { return }; let mut l = self.shelf(); let line = |n: &str, u: &str| (Item { text: n.chars().take(80).collect(), ..Default::default() }, Pick::Go(u.into()));
        let o: Vec<(Item, Pick)> = if k >= MORE { l.drain(..(k - MORE) as usize); l.iter().flat_map(|(n, l)| if l.len() == 1 && !n.ends_with('\u{25BE}') { vec![line(n, &l[0].1)] } else { let mut o = vec![(Item { text: n.trim_end_matches(" \u{25BE}").into(), off: true, ..Default::default() }, Pick::None)]; o.extend(l.iter().map(|(n, u)| line(n, u))); o }).collect() }
            else { let (n, l) = l.swap_remove((k - STAR) as usize); if !n.ends_with('\u{25BE}') { let u = l[0].1.clone(); return if middle { self.open(&u, false) } else { self.go(&u) }; } l.iter().map(|(n, u)| line(n, u)).collect() };
        self.pop_menu(o, String::new(), r[0], 0);
    }

    // ---------- el ratón ----------
    /// Coge la pestaña, por si la persona la mueve.
    pub(super) fn tab_grab(&mut self, i: usize, x: i32) { let grab = x as f32 - self.left() - i as f32 * self.tab_w(); self.bar.hold = self.tabs.get(i).map(|t| Hold { id: t.id, grab, from: x, x, on: false }); }
    pub fn tab_held(&self) -> bool { self.bar.hold.is_some() }
    pub fn tab_drop(&mut self) { if self.bar.hold.take().is_some_and(|h| h.on) { self.cmd(Cmd::Chrome); } }
    pub fn bar_move(&mut self, x: i32, y: i32) {
        if let Some(mut h) = self.bar.hold {
            h.x = x; h.on |= (x - h.from).abs() > self.p(6.); self.bar.hold = Some(h); if !h.on { return; } let (n, tw) = (self.tabs.len(), self.tab_w()); let Some(i) = self.tabs.iter().position(|t| t.id == h.id) else { self.bar.hold = None; return };
            let to = (((x as f32 - h.grab - self.left()) / tw).round().max(0.) as usize).min(n - 1); if to != i { let cur = self.tabs[self.cur].id; let t = self.tabs.remove(i); self.tabs.insert(to, t); self.cur = self.tabs.iter().position(|t| t.id == cur).unwrap_or(0); } return self.cmd(Cmd::Chrome);
        }
        let over = self.bar_spots().iter().find(|s| x >= s.1[0] && x < s.1[2] && y >= s.1[1] && y < s.1[3]).map_or(0, |s| s.0); if over != self.bar.over { self.bar_leave(); self.bar.over = over; self.bar.rest = (over != 0).then(|| (x, Instant::now())); self.cmd(Cmd::Chrome); }
    }
    pub fn bar_leave(&mut self) { self.bar.rest = None; if self.bar.over != 0 { self.bar.over = 0; self.cmd(Cmd::Chrome); } if self.bar.tip.take().is_some() { self.cmd(Cmd::View); } }
    /// Se ha pulsado: el bocadillo ya no hace falta.
    pub(super) fn bar_hush(&mut self) { self.bar.rest = None; if self.bar.tip.take().is_some() { self.cmd(Cmd::View); } }
    fn bar_say(&mut self, s: String, x: i32, long: u64) { self.bar.tip = Some((s, x, Instant::now() + Duration::from_millis(long))); self.cmd(Cmd::View); }
    pub(super) fn bar_tick(&mut self) -> Option<Duration> {
        let now = Instant::now(); let noise: Vec<(u32, u8)> = self.tabs.iter().map(|t| (t.id, self.noise(t))).filter(|t| t.1 > 0).collect(); let loud = noise.iter().any(|n| n.1 == 1); if noise != self.bar.noise { self.bar.noise = noise; self.cmd(Cmd::Chrome); } let mut next = loud.then_some(Duration::from_millis(700));
        let mut soon = |t: Instant| { let d = t.saturating_duration_since(now); next = Some(next.map_or(d, |n| n.min(d))); }; if let Some(t) = &self.bar.tip { if t.2 <= now { self.bar.tip = None; self.cmd(Cmd::View); } else { soon(t.2); } }
        else if let Some((x, t)) = self.bar.rest { if t + Duration::from_millis(600) > now { soon(t + Duration::from_millis(600)); } else { self.bar.rest = None; if let Some(s) = self.bar_spots().into_iter().find(|s| s.0 == self.bar.over).map(|s| s.2).filter(|s| !s.is_empty()) { self.bar_say(s, x, 8000); soon(now + Duration::from_secs(8)); } } } next
    }
    #[cfg(test)] pub(super) fn bar_said(&self) -> &str { self.bar.tip.as_ref().map_or("", |t| &t.0) }
    pub(super) fn paint_bar_tip(&self, c: &mut Canvas, y0: i32, sh: i32) { let Some((s, x, _)) = &self.bar.tip else { return }; let l = self.wrapped(s); self.puff(c, *x, self.p(4.), y0, sh, &l, C_OFF); }

    // ---------- lo que se ve ----------
    pub(super) fn paint_tabs(&self, c: &mut Canvas) {
        let p = |v: f32| self.p(v) as f32; let (tw, hf, n) = (self.tab_w(), self.tab_h() as f32, self.tabs.len()); let (f, ic) = (self.bar_font(), font_family(plat::ICONS)); let (fs, fi) = (font_at(ic, self.p(9.), 400, false), font_at(ic, self.p(13.), 400, false)); if self.bar.private { c.fill(0., 0., c.w as f32, hf, C_PRIV); }
        let held = self.bar.hold.filter(|h| h.on); let mut order: Vec<usize> = (0..n).collect(); if let Some(i) = held.and_then(|h| self.tabs.iter().position(|t| t.id == h.id)) { order.remove(i); order.push(i); } let mid = |h: f32| p(6.) + (hf - p(6.) - h) / 2.;
        for i in order {
            let t = &self.tabs[i]; let on = i == self.cur; let x = match held { Some(h) if h.id == t.id => (h.x as f32 - h.grab).clamp(self.left(), self.left() + (n - 1) as f32 * tw), _ => self.left() + i as f32 * tw }; let side = &[p(8.).min(tw / 3.), p(8.).min(tw / 3.), 0., 0.];
            if on { c.rrect(x, p(6.), tw - p(2.).min(tw / 4.), hf - p(6.), side, C_TAB, None); } else if self.bar.over == i as u32 + 1 { c.rrect(x, p(6.), tw - p(2.).min(tw / 4.), hf - p(6.), side, C_OVER, None); }
            let ink = if on { C_TXT } else if t.nap { C_OFF } else { C_DIM }; let cross = self.crossed(i); let tiny = tw < p(60.); let pic = p(16.); let px = if tiny { x + (tw - pic) / 2. } else { x + p(10.) }; let mut l = x + p(12.);
            if web(&t.url) && !(tiny && (cross || tw < pic)) { l = x + p(32.); match &t.icon { _ if t.nap => c.text(&fi, px + p(1.), mid(p(13.)), "\u{E708}", C_OFF, 0.), _ if t.loading => c.text(&fi, px + p(1.), mid(p(13.)), "\u{E895}", C_ON, 0.), Some(m) => { let k = pic as i32; if let Some(m) = crate::pics::fit(m, ICON as usize, ICON as usize, k as usize, k as usize) { stamp(c, &m, px as i32, mid(pic) as i32, k); } } None => c.text(&fi, px + p(1.), mid(p(13.)), "\u{E774}", C_DIM, 0.) } }
            let say = self.bar.noise.iter().find(|m| m.0 == t.id).map_or(0, |m| m.1); let mut r = x + tw - if cross { p(28.) } else { p(8.) }; if say > 0 && tw > p(90.) { r -= p(20.); c.text(&fi, r + p(4.), mid(p(13.)), if say == 2 { "\u{E74F}" } else { "\u{E767}" }, ink, 0.); }
            if !tiny && r > l { c.set_clip([l as i32, 0, r as i32, hf as i32]); c.text(&f, l, mid((f.asc + f.desc) as f32), t.name(), ink, 0.); c.no_clip(); } if cross { c.text(&fs, x + tw - p(22.), mid(p(9.)), "\u{E711}", C_DIM, 0.); }
        }
    }
    /// El botón sobre el que está el ratón, algo más claro; y la fila de favoritos.
    pub(super) fn paint_spots(&self, c: &mut Canvas) {
        let over = self.bar.over; if over == 0 && self.stars_h() == 0 { return; } let l = self.bar_spots(); if let Some((_, r, _)) = l.iter().find(|s| s.0 == over && over >= PLUS) { c.rrect(r[0] as f32, r[1] as f32, (r[2] - r[0]) as f32, (r[3] - r[1]) as f32, &[self.p(6.) as f32; 4], C_OVER, None); }
        if self.stars_h() == 0 { return; } let f = self.bar_font(); let names = self.shelf(); for (k, r, _) in l.iter().filter(|s| self.on_shelf(s.0)) { let s = if *k >= MORE { "»".into() } else { short(&f, &names[(k - STAR) as usize].0, self.p(150.) as f32) }; c.text(&f, r[0] as f32 + self.p(10.) as f32, r[1] as f32 + (r[3] - r[1] - f.asc - f.desc) as f32 / 2., &s, C_TXT, 0.); }
    }

    // ---------- cada web, su tamaño ----------
    fn zoom_of(&self, u: &str) -> f32 { self.prefs.get(&size_key(u)).parse::<f32>().ok().filter(|z| (25. ..=500.).contains(z)).map_or(self.prefs.zoom(), |z| z / 100.) }
    pub(super) fn zoom_site(&self, site: &str) -> f32 { self.zoom_of(site) }
    /// Pone el de la web que se está viendo.
    pub(super) fn rezoom(&mut self) { if link().is_some() || self.under.is_some() { return; } let Some(z) = self.tabs.get(self.cur).and_then(|t| t.here()).map(|u| self.zoom_of(u)) else { return }; if (z - self.zoom).abs() > 1e-4 { self.set_zoom(z); } }
    /// Lo cambia la persona: queda así para esa web.
    pub(super) fn zoom_to(&mut self, z: f32) {
        let Some(u) = self.tabs.get(self.cur).and_then(|t| t.here()).map(String::from) else { return }; let base = (self.prefs.zoom() * 100.).round() as i32; let mut z = (z.clamp(0.25, 5.) * 100.).round() as i32; if (z - 100).abs() <= 3 { z = 100; } let k = size_key(&u); self.prefs.set(&k, &if z == base { String::new() } else { z.to_string() }); self.rezoom(); let x = self.win_w; self.bar_say(loc(&format!("Tamaño: {z} %")).into(), x, 1500);
    }

    // ---------- sonido ----------
    fn hush_key(t: &Tab) -> String { net::site(&net::host(t.here().unwrap_or(&t.url))).to_string() }
    /// ¿Hay que callar a los procesos de esa pestaña?
    pub(super) fn hushed(&self, id: u32) -> bool { !self.bar.mutes.is_empty() && self.tabs.iter().find(|t| t.id == id).is_some_and(|t| self.bar.mutes.contains(&App::hush_key(t))) }
    /// 0: callada; 1: suena; 2: la ha callado la persona.
    fn noise(&self, t: &Tab) -> u8 { if self.hushed(t.id) { 2 } else { t.away.iter().chain(self.split.kids.l.iter().filter(|k| k.tab == t.id).filter_map(|k| k.away.as_ref())).any(|a| crate::sound::loud(a.proc_)) as u8 } }
    pub(super) fn hush_tab(&mut self, i: usize) { let k = App::hush_key(&self.tabs[i]); if k.is_empty() { return; } match self.bar.mutes.iter().position(|m| *m == k) { Some(p) => { self.bar.mutes.remove(p); } None => self.bar.mutes.push(k) } self.cmd(Cmd::Chrome); }
    pub(super) fn hush_at(&self, i: usize, x: f32) -> bool { let tw = self.tab_w(); let r = self.left() + (i + 1) as f32 * tw - self.p(28.) as f32; tw > self.p(90.) as f32 && x <= r && x > r - self.p(20.) as f32 && self.bar.noise.iter().any(|n| n.0 == self.tabs[i].id) }

    // ---------- iconos ----------
    /// En una web: pide el icono de la página y, cuando llega, se lo manda a la ventana ya hecho.
    pub(super) fn icon_tick(&mut self, i: usize) {
        let Some(p) = self.tabs[i].page.as_mut() else { return }; if !web(&p.url) || p.icon.1.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) { return; } p.icon.1 = Some(Instant::now()); let u = icon_of(&p.dom).unwrap_or_else(|| b"/favicon.ico".to_vec()); let Some(k) = p.im.id(&u) else { return }; if p.icon.0 == k as u32 { return; }
        match p.im.v[k].state { Load::Idle => self.fetch_pics(i, vec![k]), Load::Asked => {} Load::Failed => p.icon.0 = k as u32, Load::Ready => { p.icon.0 = k as u32; let Some(m) = p.im.v[k].at(ICON, ICON) else { return }; let b: Vec<u8> = m.px.iter().flat_map(|p| p.to_le_bytes()).collect(); let t = &self.tabs[i]; if let Some(l) = link() { l.send(t.id, t.page_gen, Out::Icon(b)); } } }
    }

    // ---------- ventana privada ----------
    /// Desde ahora no se guarda nada, ni hay extensiones que puedan verlo.
    pub fn go_private(&mut self) { self.bar.private = true; self.prefs.freeze(); self.guard.exts = Exts::default(); }
    pub(super) fn private_note(&self) -> &'static str { if self.bar.private { "<h1>Ventana privada</h1><p>Al cerrarla no queda nada: ni historial, ni sesiones, ni contraseñas. Los archivos que descargues y los favoritos que guardes sí se quedan. Las webs, tu trabajo o tu proveedor de internet pueden seguir viendo lo que visitas. Aquí no hay extensiones; el bloqueador de anuncios sigue puesto.</p>" } else { "" } }
}
/// El mejor icono que dice tener la página para unos 32 puntos.
fn icon_of(d: &crate::html::Dom) -> Option<Vec<u8>> {
    if d.head == NONE { return None; } let mut best = (0, None); for k in d.kids(d.head) { if !is!(d.n[k].tag, "link") || !d.attr(k, a!("rel")).split(|c| c.is_ascii_whitespace()).any(|w| w.eq_ignore_ascii_case(b"icon")) || d.attr(k, a!("href")).is_empty() { continue; }
        let (href, size) = (d.attr(k, a!("href")), d.attr(k, a!("sizes")).text()); let n = size.split(|c: char| !c.is_ascii_digit()).filter_map(|s| s.parse::<i32>().ok()).max().unwrap_or(0); let v = if n >= ICON { 1000 - n.min(900) } else if n > 0 { n } else if href.ends_with(b".svg") { 950 } else { 400 }; if v >= best.0 { best = (v, Some(href.to_vec())); } } best.1
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn barra() {
        let d = crate::tests::dir("barra"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let mut a = App::new(&d, false); a.set_size(1200, 600); for u in [HOME, "about:datos", "about:favoritos", "about:claves"] { a.open(u, true); } let l = |a: &App| a.tabs.iter().map(|t| t.url.trim_start_matches("about:").to_string()).collect::<Vec<_>>().join(" ");
        // mover una pestaña, y que un temblor no la mueva
        a.chrome_click(20, 20, false); assert_eq!((a.cur, a.tab_held()), (0, true)); a.bar_move(24, 20); assert_eq!(l(&a), "inicio datos favoritos claves"); a.bar_move(20 + 460, 25); assert_eq!((l(&a), a.cur), ("datos favoritos inicio claves".into(), 2)); a.bar_move(5000, 400); a.tab_drop(); assert_eq!((l(&a), a.cur, a.tab_held()), ("datos favoritos claves inicio".into(), 3, false)); a.bar_move(-50, 20); assert_eq!(l(&a), "datos favoritos claves inicio");
        // el nombre de cada botón
        for (x, y, s) in [(20, 50, "Atrás"), (90, 50, "Volver a cargar"), (1190, 50, "Menú"), (20, 20, "Sesiones"), (6 + 4 * 230 + 10, 20, "Pestaña nueva")] { a.bar_move(x, y); assert!(a.bar_tick().is_some()); assert_eq!(a.bar_said(), ""); a.bar.rest = a.bar.rest.map(|r| (r.0, r.1 - Duration::from_secs(1))); a.bar_tick(); assert!(a.bar_said().starts_with(s), "{s}: {}", a.bar_said()); } a.bar_leave(); assert_eq!(a.bar_said(), "");
        // muchas pestañas: caben todas, y las estrechas no se cierran al pulsarlas
        for _ in 0..60 { a.open("about:datos", false); } assert!(6. + a.tab_w() * a.tabs.len() as f32 <= 1200.); let n = a.tabs.len(); let tw = a.tab_w(); a.chrome_click((6. + tw * 10.9) as i32, 20, false); assert_eq!((a.tabs.len(), a.cur), (n, 10)); a.tab_drop(); a.set_size(1200, 600); a.paint_chrome().unwrap();
        // cada web con su tamaño
        a.tabs.truncate(1); a.cur = 0; a.zoom_to(1.5); assert_eq!((a.zoom, a.zoom_of("https://www.uno.example/a"), a.zoom_of(HOME)), (1.5, 1., 1.5)); a.prefs.set("zoom:uno.example", "125"); assert_eq!(App::new(&d, true).zoom_of("https://www.uno.example/b"), 1.25); a.zoom_to(1.02); assert_eq!((a.zoom, a.prefs.get("zoom:propias")), (1., "")); a.prefs.set("zoom:uno.example", "9999"); assert_eq!(a.zoom_of("https://uno.example/"), 1.);
        // la fila de favoritos
        assert_eq!(a.chrome_h(), 78); a.log.stars = vec![("https://uno.example/".into(), "Uno".into()), ("https://dos.example/".into(), format!("Cosas{FOLD}Dos"))]; a.prefs.set("barra", "si"); assert_eq!(a.chrome_h(), 108); let s = a.bar_spots(); let r = s.iter().find(|s| s.0 == STAR + 1).unwrap().1; a.cmds.clear(); a.chrome_click(r[0] + 3, r[1] + 3, false); assert!(a.cmds.iter().any(|c| matches!(c, Cmd::Menu { items, .. } if items.len() == 1 && items[0].text == "Dos"))); a.paint_chrome().unwrap();
        // en una ventana privada no se escribe nada
        let had = std::fs::read(d.join("datos/ajustes.txt")).unwrap(); let mut b = App::new(&d, true); b.go_private(); b.prefs.set("barra", "no"); b.prefs.set("zoom:dos.example", "200"); assert_eq!((b.prefs.get("barra"), std::fs::read(d.join("datos/ajustes.txt")).unwrap()), ("no", had)); assert!(b.home_doc().text().contains("Ventana privada"));
        // un icono de Windows, con sus dos tamaños
        let one = |n: u8, bits: u8| { let w = (n as usize * bits as usize).div_ceil(32) * 4; let mut o = vec![40, 0, 0, 0, n, 0, 0, 0, n * 2, 0, 0, 0, 1, 0, bits, 0]; o.resize(40, 0); if bits == 1 { o.extend([0, 0, 255, 0, 255, 0, 0, 0]); } o.extend((0..n as usize).flat_map(|_| if bits == 32 { [10, 20, 30, 255].repeat(n as usize) } else { vec![0x80; w] })); o.extend(vec![0; (n as usize).div_ceil(32) * 4 * n as usize]); o };
        let (s, b) = (one(8, 1), one(32, 32)); let mut o = vec![0, 0, 1, 0, 2, 0]; for (n, x, at) in [(8u8, &s, 38), (32, &b, 38 + s.len())] { o.extend([n, n, 0, 0, 1, 0, 0, 0]); o.extend((x.len() as u32).to_le_bytes()); o.extend((at as u32).to_le_bytes()); } o.extend(&s); o.extend(&b);
        assert_eq!(crate::pics::size(&o), Some((32, 32))); assert_eq!(crate::pics::decode(&o, 32, 32).unwrap()[5], 0xFF1E_140A); o[4] = 1; assert_eq!(crate::pics::size(&o), Some((8, 8))); let m = crate::pics::decode(&o, 8, 8).unwrap(); assert_eq!((m[0], m[1]), (0xFF00_00FF, 0xFFFF_0000)); for n in 0..o.len() { crate::pics::size(&o[..n]).and_then(|(w, h)| crate::pics::decode(&o[..n], w as i32, h as i32)); }
    }
    /// Con el navegador en otro idioma no queda ningún texto suyo en español.
    #[test] fn en_otro_idioma() {
        let d = crate::tests::dir("idioma"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(d.join("datos")).unwrap(); crate::say::set("en"); crate::say::MISS.take(); let mut a = App::new(&d, false); a.set_size(1200, 600); a.open(HOME, true);
        for sys in [None, Some("1"), Some("0"), Some("")] { a.prefs.sys = sys.map(String::from); a.prefs_doc(); } a.log.stars = vec![("https://uno.example/".into(), "Uno".into()), ("https://dos.example/".into(), format!("Cosas{FOLD}Dos"))]; a.edit_star = crate::app::past::mark_of("https://dos.example/"); a.stars_doc(); a.edit_star = crate::app::past::mark_of("https://uno.example/"); a.stars_doc();
        for u in ["about:inicio", "about:extensiones", "about:bloqueador", "about:datos", "about:descargas", "about:historial", "about:favoritos", "about:claves", "about:ajustes", "about:consola"] { a.internal(u); } a.clear_page("http://uno.example/", "El sitio solo funciona sin cifrar."); a.go_private(); a.home_doc(); a.main_menu(); a.tab_menu(0, 10); for k in 0..3 { a.seal = k; a.bar_spots(); } a.inward_page("http://192.168.1.1/");
        let d2 = d.join("claves"); let k = crate::kept::Kept::new(d2.clone(), [9; 32]); k.key("https://uno.example", "ana", Some("x".into())); a.kept = Some(k); for w in ["ver", "copiar", "quitar"] { let m = crate::app::past::mark_of("https://uno.example ana"); a.keys_go(&format!("{w}={m}")); a.internal("about:claves"); } for b in ["quitar=x", "nueva=a&otra=b", "nueva=a&otra=a", "nueva=12345678&otra=12345678"] { a.keys_post(b.as_bytes()); a.internal("about:claves"); }
        a.kept = Some(crate::kept::Kept::new(d2, [9; 32])); a.internal("about:claves"); a.keys_go("olvidar"); a.internal("about:claves"); for b in ["abrir=mal", "abrir=12345678", "quitar=12345678"] { a.keys_post(b.as_bytes()); a.internal("about:claves"); } for s in ["Abrir mis contraseñas", "Ahora mismo no se puede comprobar que eres tú. Si ya hay un cuadro de Windows preguntándolo, contéstalo.", "No se ha podido poner.", "Confirma que eres tú para ver una contraseña guardada.", "¿Guardar este programa?", "Al abrirlo podría cambiar cosas de tu equipo. Guárdalo solo si lo has pedido tú y te fías de quien lo da.", "La extensión de esta página está apagada.", "La página de fuera solo admite dentro webs que se protejan igual que ella (COEP).", "Archivo demasiado grande.", "No se encuentra el archivo.", "No se puede leer el archivo.", "Solo se pueden abrir archivos de un disco, como C:/carpeta/archivo.html.", "El navegador está encerrado para que ninguna web pueda llegar a tus archivos, así que él tampoco los ve. Para abrir uno, arrástralo sobre el icono del navegador."] { loc(s); } a.menu_for(Some("https://uno.example/".into()), Some("https://uno.example/a.png".into()), true, "algo".into(), "https://uno.example/"); a.bar_spots();
        crate::pdf::view::shell("x"); for k in 1..=12 { crate::say::say(crate::dates::MONTHS[k - 1]); } let m: std::collections::BTreeSet<String> = crate::say::MISS.take().into_iter().filter(|s| !["DuckDuckGo", "Google", "Bing", "Brave", "Startpage", "Ecosia", "Qwant", "GitHub", "Plume", "Uno", "Dos", "Cosas", "x", "ana", "http://192.168.1.1/"].contains(&&s[..]) && !s.contains(".example") && !include_str!("../datos/idiomas.txt").contains(&format!("|{s}|")) && !s.contains("ejemplo.com") && !s.starts_with("Plume 0") && s.chars().any(char::is_alphabetic) && !crate::say::ALL.iter().any(|l| l.1 == s)).collect(); crate::say::set("es"); assert!(m.is_empty(), "sin traducir:\n{}", m.into_iter().collect::<Vec<_>>().join("\n"));
    }
}
