//! Lo que el navegador recuerda de la persona: el historial, los favoritos, las pestañas de la última vez y lo que sugiere al escribir una dirección. En el disco va cifrado, con lo demás (`kept.rs`).
use super::*;
use super::ext_ui::Hit;
use crate::kept::{Seen, Tabs};
use crate::marks::plain;
use std::hash::{Hash, Hasher};

/// Favorito: dirección y nombre.
type Star = (String, String);
/// `noted`: lo ya apuntado de cada pestaña. `shut`: las que se han cerrado. `mine`: mientras se tenga cogido este archivo, las pestañas que se guardan son las de esta ventana. `find`: lo que se busca en el historial.
#[derive(Default)] pub(super) struct Log { pub stars: Vec<Star>, noted: Map<u32, (String, String, Instant)>, tips: Option<Tips>, shut: Vec<(Vec<String>, usize, String)>, pub mine: Option<std::fs::File>, sent: u64, find: String, /** en una ventana privada: solo para guardar favoritos */ pub only: Option<crate::kept::Kept> }
/// Sugerencias: dirección, nombre y si es un favorito; en cuál se está; el historial, que solo se tiene mientras se escribe; y lo escrito.
struct Tips { l: Vec<(String, String, bool)>, on: Option<usize>, all: Vec<Seen>, typed: String }
/// Número de tarjeta con el que se las reconoce al pulsar, cuántas salen y cuántas líneas del historial se enseñan.
/// Separa la carpeta del nombre de un favorito.
pub(super) const FOLD: char = '\u{1f}';
pub(super) const TIPS: usize = usize::MAX - 1; const FEW: usize = 6; const ROWS: usize = 300;

fn flat(s: &str) -> String { s.chars().map(plain).collect() }
pub(super) fn bare(u: &str) -> &str { let u = u.split_once("://").map_or(u, |x| x.1); u.strip_prefix("www.").unwrap_or(u).trim_end_matches('/') }
pub(super) fn mark_of(s: &str) -> String { let mut h = std::hash::DefaultHasher::new(); s.hash(&mut h); format!("{:x}", h.finish()) }
fn secs() -> u64 { (crate::js::date::now() / 1000.) as u64 }
/// Lo que mejor encaja con lo escrito. Primero, los sitios que empiezan así; después, los favoritos, lo que más se visita y lo más reciente.
fn rank(all: &[Seen], stars: &[Star], q: &str, now: u64) -> Vec<(String, String, bool)> {
    let whole = flat(q); let words: Vec<&str> = whole.split_whitespace().collect(); if words.is_empty() { return vec![]; } let head = bare(&whole).to_string(); let mut o: Vec<(f64, &str, &str, bool)> = vec![];
    let old = all.iter().map(|s| (&s.0, &s.1[..], s.2, s.3, false)); for (u, t, at, n, star) in stars.iter().map(|s| (&s.0, s.1.split_once(FOLD).map_or(&s.1[..], |x| x.1), now, 1, true)).chain(old) {
        let (fu, ft) = (flat(bare(u)), flat(t)); if !words.iter().all(|w| fu.contains(bare(w)) || ft.contains(w)) { continue; } if let Some(e) = o.iter_mut().find(|e| bare(e.1) == bare(u)) { e.0 += n.min(20) as f64; continue; }
        o.push((if !head.is_empty() && fu.starts_with(&head) { 200. } else { 0. } + if star { 50. } else { 0. } + n.min(20) as f64 * 3. - (now.saturating_sub(at) as f64 / 86400.).min(60.) - fu.len().min(200) as f64 / 20., u, t, star));
    }
    o.sort_by(|a, b| b.0.total_cmp(&a.0)); o.into_iter().take(FEW).map(|(_, u, t, s)| (u.into(), t.into(), s)).collect()
}

impl App {
    /// Apunta lo que se ha abierto, y qué pestañas hay. Solo webs que se han visto de verdad.
    pub(super) fn past_tick(&mut self) {
        let Some(k) = &self.kept else { return }; let log = &mut self.log; let mut h = std::hash::DefaultHasher::new(); self.cur.hash(&mut h);
        for t in &self.tabs {
            t.url.hash(&mut h); if t.away.is_none() || t.loading || !web(&t.url) { continue; }
            match log.noted.get_mut(&t.id) { Some((u, s, at)) if *u == t.url => if *s != t.title && at.elapsed() < Duration::from_secs(10) { s.clone_from(&t.title); k.seen(&t.url, &t.title, false); }, _ => { k.seen(&t.url, &t.title, true); log.noted.insert(t.id, (t.url.clone(), t.title.clone(), Instant::now())); } }
        }
        if log.noted.len() > self.tabs.len() { let tabs = &self.tabs; log.noted.retain(|id, _| tabs.iter().any(|t| t.id == *id)); }
        let h = h.finish(); if log.mine.is_some() && log.sent != h { log.sent = h; let l: Vec<&Tab> = self.tabs.iter().filter(|t| web(&t.url)).collect(); let front = self.tabs.get(self.cur).map(|t| t.id); k.tabs((l.iter().map(|t| (t.url.clone(), if t.loading { String::new() } else { t.name().into() })).collect(), l.iter().position(|t| Some(t.id) == front).map_or(u32::MAX, |i| i as u32))); }
    }
    /// Vuelve a poner las pestañas de la última vez, dormidas: no gastan nada hasta que se mira una. Dice si alguna queda delante. Con otra ventana abierta, son cosa de ella.
    pub fn restore(&mut self) -> bool {
        let Some(k) = &self.kept else { return false }; let f = self.guard.dir.join("datos/ventana"); if !f.exists() { crate::kept::write(&f, Some(b"")); } let Ok(f) = std::fs::File::open(f) else { return false }; if f.try_lock().is_err() { return false; } let (l, cur): Tabs = if self.prefs.get("abrir") == "nueva" && self.prefs.get("volver").is_empty() { Default::default() } else { k.last() }; self.log.mine = Some(f); self.prefs.set("volver", "");   // si se ha reiniciado para cambiar de versión, vuelven siempre
        for (url, title) in l.into_iter().filter(|t| web(&t.0)).take(300) { self.tabs.push(Tab { id: self.next_id, hist: vec![Entry { url: url.clone(), ..Default::default() }], url, title, nap: true, ..Default::default() }); self.next_id += 1; }
        self.cur = self.tabs.len().saturating_sub(1); if cur as usize >= self.tabs.len() { return false; } self.cur = cur as usize; self.select(self.cur); true
    }
    /// Una pestaña que se cierra, por si se quiere recuperar.
    pub(super) fn shut_tab(&mut self, i: usize) { let t = &self.tabs[i]; if !web(&t.url) { return; } let l = &mut self.log.shut; l.push((t.hist.iter().map(|h| h.url.clone()).collect(), t.pos, t.name().into())); if l.len() > 25 { l.remove(0); } }
    pub(super) fn log_shut(&self) -> bool { !self.log.shut.is_empty() }
    pub(super) fn reopen(&mut self) {
        let Some((l, pos, title)) = self.log.shut.pop() else { return }; let Some(url) = l.get(pos).cloned() else { return }; let at = (self.cur + 1).min(self.tabs.len()); let t = Tab { id: self.next_id, hist: l.into_iter().map(|url| Entry { url, ..Default::default() }).collect(), pos, url, title, nap: true, ..Default::default() }; self.next_id += 1; self.end_edit(); if at <= self.cur { self.cur += 1; } self.tabs.insert(at, t); self.select(at); self.cmd(Cmd::Chrome);
    }

    // ---------- favoritos ----------
    /// Entre qué puntos de la barra va la estrella, si la página puede ser un favorito.
    pub(super) fn star_at(&self) -> Option<[i32; 2]> { let t = self.tabs.get(self.cur)?; let r = self.bar_w() - self.p(98.) - self.btns_w(); web(&t.url).then(|| [r - self.p(30.), r]) }
    pub(super) fn starred(&self) -> bool { self.tabs.get(self.cur).is_some_and(|t| self.log.stars.iter().any(|s| s.0 == t.url)) }
    pub(super) fn star(&mut self) { let t = &self.tabs[self.cur]; if !web(&t.url) { return; } let (u, s) = (t.url.clone(), t.name().to_string()); let on = !self.starred(); self.star_set(&u, on.then_some(s)); }
    pub(super) fn star_set(&mut self, u: &str, name: Option<String>) { let l = &mut self.log.stars; l.retain(|s| s.0 != u); if let Some(s) = &name { l.push((u.into(), s.clone())); } let was = l.len(); if let Some(k) = self.kept.as_ref().or(self.log.only.as_ref()) { k.star(u, name); } self.cmd(if was < 2 { Cmd::Bar } else { Cmd::Chrome }); }
    pub(super) fn home_doc(&self) -> Vec<u8> { doc("Nueva pestaña", &format!("{}<h1 style=\"display:flex;align-items:center;gap:12px\">{}Plume</h1><form action=\"about:inicio\"><input name=q placeholder=\"Buscar en la web\"><button>Buscar</button></form>{}<p class=g><a href=\"about:favoritos\">Favoritos</a> · <a href=\"about:historial\">Historial</a> · <a href=\"about:descargas\">Descargas</a> · <a href=\"about:claves\">Contraseñas</a> · <a href=\"about:ajustes\">Ajustes</a></p>", self.private_note(), include_str!("../datos/pluma.svg"), self.star_list(false))) }

    // ---------- historial ----------
    pub(super) fn past_go(&mut self, arg: &str) {
        let Some(k) = &self.kept else { return }; if arg == "borrar" { k.unseen(None); self.log.shut.clear(); self.log.noted.clear(); } else if let Some(m) = arg.strip_prefix("quitar=") { if let Some(s) = k.look().into_iter().find(|s| mark_of(&s.0) == m) { k.unseen(Some(s.0)); } } else if let Some(q) = arg.strip_prefix("q=") { self.log.find = String::from_utf8_lossy(&net::unpct(q.replace('+', " ").as_bytes())).into_owned(); }
    }
    pub(super) fn past_doc(&mut self) -> Vec<u8> {
        let q = std::mem::take(&mut self.log.find); let mut h = format!("<h1>Historial</h1><form action=\"about:historial\"><input name=q value=\"{}\" placeholder=\"Buscar en el historial\"><button>Buscar</button></form>", escape_html(&q)); let Some(k) = &self.kept else { return doc("Historial", "<h1>Historial</h1><p>Ahora mismo no se guarda nada en el disco.</p>") };
        let all = k.look(); let f = flat(&q); let l: Vec<&Seen> = all.iter().filter(|s| f.split_whitespace().all(|w| flat(&s.0).contains(w) || flat(&s.1).contains(w))).collect(); if l.is_empty() { h += if q.is_empty() { "<p>Está vacío.</p>" } else { "<p>No hay nada con esas palabras.</p>" }; } let today = crate::js::date::day(secs()).0; let mut last = i64::MIN;
        for (u, s, at, _) in l.iter().take(ROWS) { let (d, name, hour) = crate::js::date::day(*at); if d != last { last = d; h += &format!("<h2>{}</h2>", match today - d { 0 => "Hoy".into(), 1 => "Ayer".into(), _ if crate::say::code() == "es" => name, _ => { let (y, m, d) = crate::dates::of_day(d); crate::say::date(y, m, d) } }); } h += &format!("<div class=e><span class=g>{hour}</span><div><a href=\"{}\">{}</a><br><span class=g>{}</span></div><a href=\"about:historial?quitar={}\">Quitar</a></div>", escape_html(u), escape_html(if s.is_empty() { u } else { s }), escape_html(bare(u).chars().take(90).collect::<String>().as_str()), mark_of(u)); }
        if l.len() > ROWS { h += "<p>Hay más: busca para encontrar lo de antes.</p>"; } if !all.is_empty() { h += "<p><a href=\"about:historial?borrar\">Borrar todo el historial</a></p>"; } doc("Historial", &h)
    }

    // ---------- sugerencias ----------
    /// La persona ha cambiado lo que hay en la barra.
    pub fn addr_text(&mut self, s: &str) {
        if s.trim().is_empty() { return self.tips_shut(); } let all = match self.log.tips.take() { Some(t) => t.all, None => self.kept.as_ref().map_or(vec![], |k| k.look()) }; self.log.tips = Some(Tips { l: rank(&all, &self.log.stars, s, secs()), on: None, all, typed: s.into() }); self.cmd(Cmd::View);
    }
    /// Arriba o abajo. Da lo que tiene que poner en la barra.
    pub fn tips_move(&mut self, down: bool) -> Option<String> { let t = self.log.tips.as_mut().filter(|t| !t.l.is_empty())?; let n = t.l.len(); t.on = match (t.on, down) { (None, true) => Some(0), (None, false) => Some(n - 1), (Some(i), true) => (i + 1 < n).then_some(i + 1), (Some(i), false) => i.checked_sub(1) }; let s = t.on.map_or(t.typed.clone(), |i| t.l[i].0.clone()); self.cmd(Cmd::View); Some(s) }
    pub fn tips_shut(&mut self) { if self.log.tips.take().is_some() { self.cmd(Cmd::View); } }
    /// La barra se ha quedado sin el teclado. Si es porque se va a pulsar una sugerencia, espera al clic.
    pub fn addr_blur(&mut self) { if self.log.tips.as_ref().is_some_and(|_| self.spot.is_none_or(|(x, y)| self.tips_at(x, y).is_none())) { self.tips_shut(); } }
    fn tips_box(&self) -> [i32; 4] { let x = self.p(114.); [x, 0, (self.bar_w() - x - self.p(94.) - self.btns_w()).min(self.vw - x - self.p(8.)).max(10), self.log.tips.as_ref().map_or(0, |t| t.l.len() as i32) * self.p(38.) + self.p(12.)] }
    pub(super) fn tips_at(&self, x: i32, y: i32) -> Option<Hit> { let t = self.log.tips.as_ref().filter(|t| !t.l.is_empty())?; let [l, _, w, h] = self.tips_box(); (x >= l && x < l + w && y >= 0 && y < h).then(|| Hit::Button((((y - self.p(6.)).max(0) / self.p(38.).max(1)) as usize).min(t.l.len() - 1))) }
    pub(super) fn tips_over(&mut self, h: Option<Hit>) { if let (Some(t), Some(Hit::Button(i))) = (&mut self.log.tips, h) { if t.on != Some(i) { t.on = Some(i); self.cmd(Cmd::View); } } }
    pub(super) fn tips_click(&mut self, h: Hit) { if let Hit::Button(i) = h { if let Some(u) = self.log.tips.as_ref().and_then(|t| t.l.get(i)).map(|t| t.0.clone()) { self.tips_shut(); self.go(&u); } } }
    pub(super) fn paint_tips(&self, c: &mut Canvas, y: i32, sh: i32) {
        let Some(t) = self.log.tips.as_ref().filter(|t| !t.l.is_empty()) else { return }; let [l, _, w, h] = self.tips_box(); if y >= h || y + sh <= 0 { return; } let p = |v: f32| (v * self.dpi).round(); let (lf, wf, hf, top) = (l as f32, w as f32, h as f32, -y as f32); let ui = font_family(b"system-ui"); let (f, g, ic) = (font_at(ui, self.p(13.), 400, false), font_at(ui, self.p(12.), 400, false), font_at(font_family(plat::ICONS), self.p(12.), 400, false)); let r = [0., 0., p(10.), p(10.)];
        c.no_clip(); c.rrect(lf, top, wf, hf, &r, C_TAB, None); c.rrect(lf, top, wf, hf, &r, C_OFF, Some(&[1.; 4])); let mid = |f: &Font, y: f32| y + ((p(38.) - (f.asc + f.desc) as f32) / 2.).floor();
        for (i, (u, s, star)) in t.l.iter().enumerate() {
            let y = top + p(6.) + i as f32 * p(38.); if t.on == Some(i) { c.rrect(lf + p(6.), y, wf - p(12.), p(38.), &[p(8.); 4], C_BG, None); } c.text(&ic, lf + p(18.), mid(&ic, y), if *star { "\u{E735}" } else { "\u{E81C}" }, if *star { C_ON } else { C_DIM }, 0.);
            let s = if s.is_empty() { bare(u) } else { s }; let mut x = lf + p(44.); let end = lf + wf - p(16.); let cut = x + (end - x) * 0.6; c.set_clip([x as i32, y as i32, cut as i32, (y + p(38.)) as i32]); c.text(&f, x, mid(&f, y), s, C_TXT, 0.); x = (x + f.width(s)).min(cut) + p(12.); c.set_clip([x as i32, y as i32, end as i32, (y + p(38.)) as i32]); c.text(&g, x, mid(&g, y), bare(u), C_DIM, 0.); c.no_clip();
        }
    }
}
#[cfg(test)] #[test] fn sugerencias() {
    let s = |u: &str, t: &str, days: u64, n: u32| (u.to_string(), t.to_string(), 90 * 86400 - days * 86400, n); let all = [s("https://www.youtube.com/", "YouTube", 1, 40), s("https://es.wikipedia.org/wiki/Youtube", "YouTube - Wikipedia", 0, 1), s("https://github.com/yo", "Perfil", 3, 5), s("https://uno.example/canci%C3%B3n", "La canción", 20, 1)]; let stars = [("https://github.com/yo".to_string(), "Perfil".to_string())];
    let r = |q: &str| rank(&all, &stars, q, 90 * 86400).into_iter().map(|x| (x.0, x.2)).collect::<Vec<_>>(); assert_eq!(r("you"), [("https://www.youtube.com/".into(), false), ("https://es.wikipedia.org/wiki/Youtube".into(), false)]); assert_eq!(r("www.you").len(), 2); assert_eq!(r("PERFIL"), [("https://github.com/yo".into(), true)]); assert_eq!(r("cancion la").len(), 1); assert!(r("nada").is_empty() && r("  ").is_empty() && r("https://").len() <= FEW);
}
