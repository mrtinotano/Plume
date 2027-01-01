//! Contraseñas. La web dice con qué campos se entra y qué ha escrito en ellos la persona; la ventana, que es la que sabe de qué sitio es cada web, pregunta si se guarda y, la próxima vez, la ofrece debajo del campo.
//! Nunca se rellenan solas, y a una web solo le llega lo suyo y cuando la persona lo elige. En el disco van cifradas, con lo demás (`kept.rs`), y no se tienen en memoria.
use super::*;
use super::ext_ui::{Card, Hit};
use super::past::mark_of;
use crate::html::Dom;
use crate::js::dom::form as form_of;
use crate::kept::Pass;

/// Lo que ha escrito la persona para entrar: en qué campo está la contraseña, quién es, cuál es, y si desde entonces la página ha mandado algo.
pub struct Typed { node: Id, user: String, pass: String, sent: bool }
/// `who`: en la web, el último usuario que se ha escrito y en qué sitio, por si la contraseña se pide en otra página. Lo demás es de la ventana. `field`: se está escribiendo en un cuadro de contraseña. `typed`: en qué web se ha escrito una a mano, y cuándo. `no`: las que la persona no ha querido guardar. `list`: lo que se ofrece. `show`: qué se hace con cuál en `about:claves`.
#[derive(Default)] pub(super) struct Keys { who: (String, String), pub field: bool, pub typed: Option<(u32, u32, Instant)>, no: Vec<String>, list: Option<List>, show: (String, String), /** cuándo ha demostrado la persona quién es, y para qué se le está preguntando */ pub proof: Option<Instant>, wait: Option<(String, String)> }
/// Los usuarios que hay para ese sitio, debajo del campo en el que se está. `alone`: la página solo pide el usuario, así que no se le da la contraseña.
struct List { /** nada: están cerradas con la maestra, y lo que se ofrece es abrirlas */ site: String, alone: bool, at: [i32; 4], l: Vec<String>, on: Option<usize>, born: Option<Instant> }
/// Número con el que se reconoce la lista al pulsar, y cuántos salen.
pub(super) const KEYS: usize = usize::MAX - 2; const FEW: usize = 6;
/// Un clic antes de este tiempo no iba para lo que acaba de salir.
const EARLY: Duration = Duration::from_millis(500); /** lo que vale haber demostrado quién es */ const SURE: Duration = Duration::from_secs(60);

// ---------- la web ----------
fn hint(d: &Dom, n: Id, w: &str) -> bool { d.attr(n, a!("autocomplete")).text().to_ascii_lowercase().split_whitespace().any(|x| x.starts_with(w)) }
/// ¿Es una contraseña de las que se guardan? Los códigos de una sola vez, los de las tarjetas y los PIN cortos, no.
fn secret(d: &Dom, n: Id) -> bool { ieq(d.attr(n, a!("type")), b"password") && !hint(d, n, "one-time-code") && !hint(d, n, "cc-") && d.attr(n, a!("maxlength")).text().trim().parse::<u32>().map_or(true, |k| k > 4) }
/// ¿Se escribe en él quién es la persona?
fn whose(d: &Dom, n: Id) -> bool { d.is_text(n) && !ieq(d.attr(n, a!("type")), b"password") && (hint(d, n, "username") || hint(d, n, "email") || ieq(d.attr(n, a!("type")), b"email") || { let s = format!("{} {}", d.attr(n, a!("name")).text(), d.attr(n, a!("id")).text()).to_ascii_lowercase(); ["user", "login", "email", "usuario", "correo", "identif"].iter().any(|w| s.contains(w)) }) }
/// Los campos con los que se entra, de los que van con `at`: el del usuario y los de contraseña. `was`: uno que lo era, aunque ahora la página enseñe lo que pone.
fn pair(p: &Page, at: Id, was: Id) -> (Id, Vec<Id>) {
    let d = &p.dom; let form = if is!(d.n[at].tag, "form") { at } else { form_of(d, at) }; let l: Vec<Id> = d.all(d.tree(at)).filter(|&n| is!(d.n[n].tag, "input") && form_of(d, n) == form).collect(); if l.iter().any(|&n| hint(d, n, "cc-")) { return (NONE, vec![]); }
    let keys: Vec<Id> = l.iter().copied().filter(|&n| secret(d, n) || n == was).collect(); let seen = |n: Id| p.lay.box_of(n).is_some();
    let user = l.iter().copied().find(|&n| hint(d, n, "username") && !keys.contains(&n)).or_else(|| { let k = keys.first()?; l.iter().copied().take_while(|n| n != k).filter(|&n| d.is_text(n) && !ieq(d.attr(n, a!("type")), b"search") && seen(n)).last() }).unwrap_or(NONE); (user, keys)
}
/// Qué es un campo para quien rellena: nada, el usuario (1), una contraseña (2) o el usuario de una página que solo pide eso (3).
pub(super) fn role(p: &Page, n: Id) -> u8 { let d = &p.dom; if p.kin.is_some() || !is!(d.n[n].tag, "input") { return 0; } let (u, k) = pair(p, n, NONE); if k.contains(&n) { if hint(d, n, "new-password") { 0 } else { 2 } } else if !k.is_empty() { (u == n) as u8 } else if whose(d, n) && (hint(d, n, "username") || hint(d, n, "email") || ieq(d.attr(n, a!("type")), b"email")) { 3 } else { 0 } }
/// Lo que hay escrito en esos campos, si hay contraseña. De varias, la nueva: la que lo dice, la que está repetida o la última.
fn gist(p: &mut Page, at: Id) -> Option<Typed> {
    let (u, k) = pair(p, at, p.login.as_ref().map_or(NONE, |t| t.node)); let l: Vec<(Id, String)> = k.into_iter().map(|n| (n, p.ctl(n).value.clone())).filter(|x| !x.1.is_empty()).collect(); let d = &p.dom;
    let (node, pass) = l.iter().find(|x| hint(d, x.0, "new-password")).or_else(|| l.iter().find(|x| l.iter().any(|y| y.0 != x.0 && y.1 == x.1))).or_else(|| l.iter().find(|x| hint(d, x.0, "current-password"))).or(l.last())?.clone(); Some(Typed { node, user: if u == NONE { String::new() } else { p.ctl(u).value.trim().to_string() }, pass, sent: false })
}
impl App {
    /// La persona ha escrito en ese campo.
    pub(super) fn wrote(&mut self, n: Id) {
        if link().is_none() { return; } let Some(p) = self.tabs.get_mut(self.cur).and_then(|t| t.page.as_mut()).filter(|p| p.kin.is_none() && is!(p.dom.n[n].tag, "input")) else { return };
        if whose(&p.dom, n) { self.keys.who = (net::origin(&p.url), p.ctl(n).value.trim().to_string()); } if let Some(t) = gist(p, n) { p.login = Some(Box::new(t)); } else if p.login.as_ref().is_some_and(|t| t.node == n) { p.login = None; }
    }
    /// Se manda un formulario: si es de entrar, se le dice a la ventana.
    pub(super) fn signed(&mut self, i: usize, form: Id) { if link().is_none() { return; } if let Some(t) = self.tabs[i].page.as_mut().filter(|p| p.login.is_some()).and_then(|p| gist(p, form)) { self.sign(i, t); } }
    fn sign(&mut self, i: usize, t: Typed) { let Some(l) = link() else { return }; let k = &mut self.tabs[i]; let Some(p) = &mut k.page else { return }; p.login = None; let who = &self.keys.who; let user = if t.user.is_empty() && who.0 == net::origin(&p.url) { who.1.clone() } else { t.user }; l.send(k.id, k.page_gen, Out::Login((user, t.pass))); }
    /// La página ha mandado algo por su cuenta: puede ser para entrar.
    pub(super) fn sent(&mut self, i: usize) { if let Some(t) = self.tabs.get_mut(i).and_then(|t| t.page.as_mut()).and_then(|p| p.login.as_mut()) { t.sent = true; } }
    /// Muchas webs entran sin mandar ningún formulario: se nota en que, después de mandar algo, la página se va (`off`) o deja de pedir la contraseña.
    pub(super) fn signs(&mut self, i: usize, off: bool) {
        let Some(p) = self.tabs.get(i).and_then(|t| t.page.as_ref()) else { return }; let Some(t) = p.login.as_ref().filter(|t| t.sent) else { return }; let d = &p.dom; if !off { if p.style_dirty || p.layout_dirty { return; } let seen = |n: Id| d.attached(n) && p.lay.box_of(n).is_some(); if seen(t.node) || d.all(DOC).any(|n| is!(d.n[n].tag, "input") && secret(d, n) && seen(n)) { return; } }
        if let Some(t) = self.tabs[i].page.as_mut().and_then(|p| p.login.take()) { self.sign(i, *t); }
    }
    /// Pone en sus campos lo que la persona ha elegido, como si lo hubiera escrito.
    pub(super) fn fill_in(&mut self, user: String, pass: String) {
        let (Some(n), i) = (self.edit, self.cur) else { return }; let Some(p) = self.t().page.as_ref() else { return }; let (u, k) = pair(p, n, NONE); let u = if u == NONE && k.is_empty() { n } else { u }; let k = k.into_iter().find(|&k| !hint(&p.dom, k, "new-password")).unwrap_or(NONE);
        for (n, s) in [(u, user), (k, pass)] {
            let Some(p) = self.t().page.as_mut().filter(|p| n != NONE && !s.is_empty() && p.dom.attached(n) && !p.dom.has(n, a!("disabled")) && !p.dom.has(n, a!("readonly"))) else { continue };
            let _ = p; let q = s.encode_utf16().count() as u32; self.put(n, s, (q, q), false); if self.js_do(i, |v| web::tell(v, "change", Some(n), &[], &[])) { self.js(i, 30); }
        } self.follow_edit(); self.cmd(Cmd::View);
    }
}

// ---------- la ventana ----------
/// ¿Son el mismo sitio? Mismo protocolo, misma máquina (con `www.` o sin él) y mismo puerto. Lo de `https` no vale en `http`, donde cualquiera en la misma red podría hacerse pasar por la web.
fn kin(a: &str, b: &str) -> bool { web(a) && cut(a) == cut(b) }
fn cut(s: &str) -> String { s.replacen("://www.", "://", 1) }
fn never(k: &Pass) -> bool { k.1.is_empty() && k.2.is_empty() }
fn bare_host(s: &str) -> &str { s.split_once("://").map_or(s, |x| x.1) }
fn short(u: &str) -> String { let mut s: String = u.chars().take(60).collect(); if s.len() < u.len() { s.push('…'); } s }
fn named(u: &str) -> &str { if u.is_empty() { "—" } else { u } }
impl App {
    fn keys_of(&self, site: &str) -> Vec<Pass> { let mut l = self.kept.as_ref().map_or(vec![], |k| k.keys()); l.retain(|k| kin(&k.0, site)); l }
    /// Una web dice que la persona acaba de entrar. Solo cuenta si de verdad ha escrito una contraseña en ella, y una vez por cada vez que la escribe.
    pub(super) fn login(&mut self, who: (u32, u32), site: &str, user: String, pass: String) {
        if self.keys.typed.take_if(|t| (t.0, t.1) == who).is_none_or(|t| t.2.elapsed() > Duration::from_secs(120)) || self.kept.as_ref().is_none_or(|k| k.sealed() == Some(false)) || !self.prefs.keep_keys() || !web(site) || pass.is_empty() || pass.len() > 1000 || user.len() > 300 { return; }
        let l = self.keys_of(site); if l.iter().any(never) { return; } let user: String = user.chars().filter(|c| !c.is_control()).collect(); let user = if user.is_empty() && l.len() == 1 { l[0].1.clone() } else { user };   // al cambiarla no siempre se dice de quién es
        let old = l.iter().find(|k| k.1 == user); if old.is_some_and(|k| k.2 == pass) { return; } let site = old.map_or(site, |k| &k.0).to_string(); let new = (site, user, pass); if self.keys.no.contains(&mark_of(&format!("{new:?}"))) { return; }
        while let Some(k) = self.hub.cards.iter().position(|c| c.login.as_ref().is_some_and(|l| l.0 == new.0)) { self.hub.drop_card(k); }
        let text = format!("{} · {}{}", short(named(&new.1)), bare_host(&new.0), if scheme(&new.0) == "http" { format!(". {}", loc("Ojo: esta web no va cifrada, y otros en tu misma red podrían verla.")) } else { String::new() }); let (title, b): (_, &[&str]) = if old.is_some() { ("¿Actualizar la contraseña guardada?", &["Actualizar", "Ahora no"]) } else { ("¿Guardar la contraseña?", &["Guardar", "Ahora no", "Nunca aquí"]) };
        self.new_card(Card { title: loc(title).into(), text, buttons: b.iter().map(|b| loc(b).into()).collect(), stay: true, login: Some(new), ..Default::default() });
    }
    pub(super) fn login_click(&mut self, k: usize, h: Hit) {
        if h == Hit::Body || (h == Hit::Button(0) && self.hub.cards[k].born.is_none_or(|t| t.elapsed() < EARLY)) { return; } let Some(l) = self.hub.drop_card(k).login else { return }; self.cmd(Cmd::View); let Some(d) = &self.kept else { return };
        match h { Hit::Button(0) => d.key(&l.0, &l.1, Some(l.2)), Hit::Button(2) => d.key(&l.0, "", Some(String::new())), _ => self.keys.no.push(mark_of(&format!("{l:?}"))) }
    }

    /// Se ha abierto un cuadro para escribir en un campo de entrar: debajo, lo que hay guardado para ese sitio.
    pub(super) fn offer(&mut self, site: &str, role: u8, at: [i32; 4]) { if role == 0 || self.split.edit.is_none() { return; } if self.kept.as_ref().is_some_and(|k| k.sealed() == Some(false)) { self.keys.list = Some(List { site: String::new(), alone: true, at, l: vec![loc("Abrir mis contraseñas").into()], on: None, born: None }); return self.cmd(Cmd::View); } let l: Vec<String> = self.keys_of(site).into_iter().rev().filter(|k| !never(k)).map(|k| k.1).take(FEW).collect(); if !l.is_empty() { self.keys.list = Some(List { site: site.into(), alone: role == 3, at, l, on: None, born: None }); self.cmd(Cmd::View); } }
    /// Esc quita la lista, si está.
    pub fn offer_esc(&mut self) -> bool { let on = self.offers(); self.offer_shut(); on }
    #[cfg(test)] pub(super) fn keys_list(&self) -> Vec<String> { self.keys.list.as_ref().map_or(vec![], |o| o.l.clone()) }
    pub(super) fn offers(&self) -> bool { self.keys.list.is_some() }
    pub(super) fn offer_shut(&mut self) { if self.keys.list.take().is_some() { self.cmd(Cmd::View); } }
    /// El cuadro se ha movido.
    pub(super) fn offer_to(&mut self, x: i32, y: i32) { if let Some(o) = &mut self.keys.list { (o.at[0], o.at[1]) = (x, y); self.cmd(Cmd::View); } }
    fn offer_box(&self) -> [i32; 4] {
        let Some(o) = &self.keys.list else { return [0; 4] }; let p = |v: f32| self.p(v); let [x, y, w, h] = o.at.map(|v| v.clamp(-1 << 20, 1 << 20)); let w = (w + p(16.)).clamp(p(260.), p(420.)).min(self.vw - p(8.)).max(10); let tall = o.l.len() as i32 * p(36.) + p(12.); let under = y + h + p(12.);
        [(x - p(8.)).min(self.vw - w - p(4.)).max(0), if under + tall > self.vh && y - tall - p(12.) >= 0 { y - tall - p(12.) } else { under }, w, tall]
    }
    pub(super) fn offer_at(&self, x: i32, y: i32) -> Option<Hit> { let o = self.keys.list.as_ref()?; let [l, t, w, h] = self.offer_box(); (x >= l && x < l + w && y >= t && y < t + h).then(|| Hit::Button((((y - t - self.p(6.)).max(0) / self.p(36.).max(1)) as usize).min(o.l.len() - 1))) }
    pub(super) fn offer_over(&mut self, h: Option<Hit>) { if let (Some(o), Some(Hit::Button(i))) = (&mut self.keys.list, h) { if o.on != Some(i) { o.on = Some(i); self.cmd(Cmd::View); } } }
    /// Arriba o abajo con el teclado. Dice si hay lista.
    pub fn offer_move(&mut self, down: bool) -> bool { let Some(o) = &mut self.keys.list else { return false }; let n = o.l.len(); o.on = Some(match (o.on, down) { (None, true) => 0, (None, false) => n - 1, (Some(i), true) => (i + 1) % n, (Some(i), false) => (i + n - 1) % n }); self.cmd(Cmd::View); true }
    pub(super) fn offer_click(&mut self, h: Hit) { if let (Some(o), Hit::Button(i)) = (&mut self.keys.list, h) { if o.born.is_some_and(|t| t.elapsed() >= EARLY) { o.on = Some(i); self.offer_take(); } } }
    /// Rellena con lo señalado. Se lee ahora del disco, y va solo a la web en la que se está escribiendo.
    pub(super) fn offer_take(&mut self) -> bool {
        let Some(i) = self.keys.list.as_ref().and_then(|o| o.on) else { return false }; let (Some(o), Some((to, tab, g, _))) = (self.keys.list.take(), self.split.edit) else { return false }; if o.site.is_empty() { self.open_own("about:claves"); return true; }
        if let Some(k) = self.keys_of(&o.site).into_iter().find(|k| !never(k) && k.1 == o.l[i]) { self.split.send(to, tab, g, In::Fill((k.1, if o.alone { String::new() } else { k.2 }))); } self.cmd(Cmd::FocusEdit); self.cmd(Cmd::View); true
    }
    pub(super) fn paint_offer(&mut self, c: &mut Canvas, y: i32, sh: i32) {
        let [l, t, w, h] = self.offer_box(); if w == 0 { return; } let hidden = self.hidden; let p = |v: f32| (v * self.dpi).round(); let ui = font_family(b"system-ui"); let (f, g, ic) = (font_at(ui, self.p(13.), 400, false), font_at(ui, self.p(12.), 400, false), font_at(font_family(plat::ICONS), self.p(13.), 400, false));
        let Some(o) = &mut self.keys.list else { return }; if !hidden { o.born.get_or_insert_with(Instant::now); } if y >= t + h || y + sh <= t { return; } let (lf, wf, hf, top) = (l as f32, w as f32, h as f32, (t - y) as f32); let mid = |f: &Font, y: f32| y + ((p(36.) - (f.asc + f.desc) as f32) / 2.).floor();
        c.no_clip(); c.rrect(lf, top, wf, hf, &[p(10.); 4], C_TAB, None); c.rrect(lf, top, wf, hf, &[p(10.); 4], C_OFF, Some(&[1.; 4]));
        for (i, u) in o.l.iter().enumerate() {
            let y = top + p(6.) + i as f32 * p(36.); if o.on == Some(i) { c.rrect(lf + p(6.), y, wf - p(12.), p(36.), &[p(8.); 4], C_BG, None); } c.text(&ic, lf + p(18.), mid(&ic, y), KEY, C_ON, 0.); let dots = if o.alone { "" } else { "••••••••" }; let end = lf + wf - p(16.) - g.width(dots);
            c.text(&g, end, mid(&g, y), dots, C_DIM, 0.); c.set_clip([(lf + p(44.)) as i32, y as i32, (end - p(8.)) as i32, (y + p(36.)) as i32]); c.text(&f, lf + p(44.), mid(&f, y), named(u), C_TXT, 0.); c.no_clip();
        }
    }

    // ---------- about:claves ----------
    pub(super) fn keys_go(&mut self, arg: &str) {
        if arg == "traer" { return self.bring(super::bring::KEYS); }
        if arg == "olvidar" || arg == "perder" { self.keys.show = (arg.into(), String::new()); if let Some(d) = self.kept.as_ref().filter(|_| arg == "perder") { d.lose(); } return; }
        let Some((what, m)) = arg.split_once('=') else { return }; if matches!(what, "ver" | "copiar") && self.keys.proof.is_none_or(|t| t.elapsed() > SURE) { let ok = self.split.farm.as_mut().is_some_and(|f| f.nest.prove()); if ok { self.keys.wait = Some((what.into(), m.into())); } else { self.told = loc("Ahora mismo no se puede comprobar que eres tú. Si ya hay un cuadro de Windows preguntándolo, contéstalo.").into(); } return; } let Some(d) = &self.kept else { return }; let Some(k) = d.keys().into_iter().find(|k| mark_of(&format!("{} {}", k.0, k.1)) == m) else { return };
        match what { "borrar" => d.key(&k.0, &k.1, None), "copiar" => self.cmd(Cmd::CopySecret(k.2)), _ => {} } if what != "borrar" { self.keys.show = (what.into(), m.into()); }
    }
    /// Lo que ha dicho Windows de la persona que está delante.
    pub(super) fn proved(&mut self, ok: bool) { let Some((what, m)) = self.keys.wait.take() else { return }; self.keys.proof = ok.then(Instant::now); if ok && let Some(i) = self.tabs.iter().position(|t| t.url == "about:claves") { self.navigate(i, &format!("about:claves?{what}={m}"), vec![], false); } }
    /// La contraseña maestra: escribirla, ponerla o quitarla. Solo desde la propia página.
    pub(super) fn keys_post(&mut self, body: &[u8]) {
        let l = super::bring::args(&body.text()); let get = |k: &str| l.iter().find(|a| a.0 == k).map(|a| &a.1[..]); let Some(d) = &self.kept else { return };
        let t = if let Some(w) = get("abrir") { if d.unseal(w) { "" } else { "No es esa." } } else if let Some(w) = get("quitar") { if d.unseal(w) && d.seal(None) { "Ya no hay contraseña maestra." } else { "No es esa." } }
            else if let (Some(a), Some(b)) = (get("nueva"), get("otra")) { if a != b { "No has escrito lo mismo las dos veces." } else if a.chars().count() < 8 { "Tiene que tener al menos 8 letras o números." } else if d.sealed().is_none() && d.seal(Some(a)) { "Hecho. Te la pediré una vez cada vez que abras el navegador. No la olvides: nadie puede recuperarla." } else { "No se ha podido poner." } } else { return }; self.told = loc(t).into();
    }
    pub(super) fn keys_doc(&mut self) -> Vec<u8> {
        let lost = self.keys.show.0 == "olvidar"; if self.kept.as_ref().is_some_and(|k| k.sealed() == Some(false)) {
            return doc("Contraseñas", &format!("<h1>Contraseñas</h1>{}<p>Están cerradas con tu contraseña maestra.</p><form method=post action=\"about:claves\"><input type=password name=abrir> <button>Abrir</button></form>{}", self.say_told(), if lost { std::mem::take(&mut self.keys.show); "<p>Sin ella no se pueden leer. Si sigues, se borran todas y empiezas de nuevo.</p><p><a href=\"about:claves?perder\">Borrarlas todas</a> · <a href=\"about:claves\">No</a></p>" } else { "<p class=g><a href=\"about:claves?olvidar\">No me acuerdo</a></p>" }));
        }
        let (what, on) = std::mem::take(&mut self.keys.show); let mut h = format!("<h1>Contraseñas</h1>{}", self.say_told()); let Some(d) = &self.kept else { return doc("Contraseñas", &(h + "<p>Ahora mismo no se guarda nada en el disco.</p>")) }; let mut l = d.keys(); l.sort_by(|a, b| (cut(&a.0), &a.1).cmp(&(cut(&b.0), &b.1))); let (off, l): (Vec<Pass>, Vec<Pass>) = l.into_iter().partition(never);
        h += "<p class=g>Están en este equipo, cifradas, y solo tu cuenta de Windows puede leerlas. Antes de enseñarte una, Windows comprueba que eres tú. Nunca se rellenan solas: al pulsar en el campo de una web sale una lista con lo que hay para ella, y eliges tú.</p>"; if l.is_empty() { h += "<p>No hay ninguna. Cuando entres en una web, te preguntaré si quieres guardarla.</p>"; }
        for k in &l {
            let m = mark_of(&format!("{} {}", k.0, k.1)); let is = |w: &str| on == m && what == w; let go = |w: &str, t: &str| format!("<a href=\"about:claves?{w}={m}\">{t}</a>");
            h += &format!("<div class=e><div><a href=\"{0}\"><b>{1}</b></a>{2}<br><span class=g>{3}</span>{4}</div>", escape_html(&k.0), escape_html(bare_host(&k.0)), if scheme(&k.0) == "http" { " <span class=g>sin cifrar</span>" } else { "" }, escape_html(named(&k.1)), if is("ver") { format!("<br><code>{}</code>", escape_html(&k.2)) } else { String::new() });
            h += &if is("quitar") { format!("<span>¿Borrarla?</span>{}<a href=\"about:claves\">No</a></div>", go("borrar", "Sí, borrar")) } else { format!("{}{}{}</div>", if is("ver") { "<a href=\"about:claves\">Ocultar</a>".into() } else { go("ver", "Ver") }, if is("copiar") { "<span class=g>Copiada</span>".into() } else { go("copiar", "Copiar") }, go("quitar", "Borrar")) };
        }
        if !off.is_empty() { h += "<h2>Aquí no se pregunta nunca</h2>"; } for k in &off { h += &format!("<div class=e><div>{}</div><a href=\"about:claves?borrar={}\">Volver a preguntar</a></div>", escape_html(bare_host(&k.0)), mark_of(&format!("{} {}", k.0, k.1))); } let on = d.sealed().is_some(); h += "<h2>Contraseña maestra</h2><p class=g>Con ella, ni siquiera otro programa que se cuele en tu cuenta de Windows puede leer las que están guardadas mientras el navegador está cerrado. A cambio, tendrás que escribirla una vez cada vez que lo abras.</p>"; h += if on { "<form method=post action=\"about:claves\"><input type=password name=quitar placeholder=\"Contraseña maestra\"> <button>Quitarla</button></form>" } else { "<form method=post action=\"about:claves\"><input type=password name=nueva placeholder=\"Contraseña maestra\"> <input type=password name=otra placeholder=\"Otra vez\"> <button>Ponerla</button></form>" };
        doc("Contraseñas", &(h + "<h2>Traer las de otro navegador</h2><p class=g>En Chrome: escribe <code>chrome://password-manager/settings</code> en su barra › Exportar contraseñas › Descargar archivo. Después elige aquí ese archivo, y bórralo al acabar: las lleva sin cifrar. En los demás navegadores es parecido.</p><p><a href=\"about:claves?traer\">Elegir el archivo</a></p>"))
    }
}
/// La llave, en las letras de dibujos de Windows.
pub(super) const KEY: &str = "\u{E8D7}";

#[cfg(test)] #[test] fn campos_de_entrar() {
    let env = Env { s: 1., vw: 800., vh: 600., rem: 16., paper: false, cq: [0.; 2] }; let page = |s: &str| { let mut p = Page::new("https://uno.example/", format!("<!doctype html>{s}").into_bytes(), env); p.update(); p }; let id = |p: &Page, s: &str| if s.is_empty() { NONE } else { p.dom.all(DOC).find(|&n| p.dom.attr(n, a!("id")) == s.as_bytes()).unwrap() };
    let see = |s: &str, at: &str, vals: &[(&str, &str)]| { let mut p = page(s); for (n, v) in vals { let n = id(&p, n); p.write(n, v.to_string()); } let n = id(&p, at); gist(&mut p, n).map(|t| (t.user, t.pass)) }; let got = |u: &str, k: &str| Some((u.to_string(), k.to_string())); let v = [("u", "ana"), ("k", "luna-9")];
    // la de siempre, con otros campos por medio, y sin formulario
    assert_eq!(see("<input id=b type=search value=x><form id=f><input id=u name=usuario><input id=k type=password><input type=checkbox><button>Entrar</button></form>", "f", &v), got("ana", "luna-9")); assert_eq!(see("<input id=b type=search value=x><input id=u type=email><input style='display:none' value=trampa><input id=k type=password>", "k", &v), got("ana", "luna-9"));
    // el usuario va escondido, porque se preguntó antes
    assert_eq!(see("<form id=f><input type=hidden autocomplete=username value=eva><input id=k type=password></form>", "f", &v[1..]), got("eva", "luna-9")); assert_eq!(see("<form id=f><input id=k type=password></form>", "f", &v[1..]), got("", "luna-9"));
    // al cambiarla, la nueva
    let three = "<form id=f><input id=a type=password><input id=b type=password><input id=c type=password></form>"; assert_eq!(see(three, "f", &[("a", "vieja"), ("b", "nueva"), ("c", "nueva")]), got("", "nueva")); assert_eq!(see("<form id=f><input id=a type=password autocomplete=current-password><input id=b type=password autocomplete=new-password></form>", "f", &[("a", "vieja"), ("b", "nueva")]), got("", "nueva"));
    // tarjetas, códigos de una vez, PIN cortos y campos vacíos, no
    for s in ["<form id=f><input id=u autocomplete=cc-number><input id=k type=password></form>", "<form id=f><input id=u><input id=k type=password autocomplete=one-time-code></form>", "<form id=f><input id=u><input id=k type=password maxlength=4></form>", "<form id=f><input id=u><input id=k></form>"] { assert_eq!(see(s, "f", &v), None, "{s}"); } assert_eq!(see("<form id=f><input id=u><input id=k type=password></form>", "f", &v[..1]), None);
    let what = |s: &str, n: &str| { let p = page(s); role(&p, id(&p, n)) }; let s = "<input id=q name=q><form id=f><input id=n name=nombre><input id=u name=usuario><input id=k type=password></form>"; assert_eq!(["q", "n", "u", "k"].map(|n| what(s, n)), [0, 0, 1, 2]); assert_eq!((what("<input id=u type=email>", "u"), what("<input id=u name=user>", "u"), what("<input id=k type=password autocomplete=new-password>", "k")), (3, 0, 0));
    let k = |a: &str, b: &str| kin(a, b); assert!(k("https://www.uno.example", "https://uno.example") && k("http://uno.example:81", "http://uno.example:81")); assert!(!k("https://uno.example", "http://uno.example") && !k("https://uno.example", "https://uno.example:444") && !k("https://uno.example", "https://malo.uno.example") && !k("about:de-nadie", "about:de-nadie") && !k("null", "null"));
}
/// `NAV_WEB=dirección`: qué campos ve en una página de verdad. No escribe ni manda nada.
#[cfg(test)] #[test] #[ignore] fn mira_campos() {
    let Ok(u) = std::env::var("NAV_WEB") else { return }; let mut a = App::new(&crate::tests::dir("mira"), false); a.set_size(1200, 800); a.open(&u, true); let t = Instant::now(); while t.elapsed() < Duration::from_secs(20) { a.on_net(); a.run(); a.sync(); if a.tabs[0].page.is_some() { a.ensure(); } std::thread::sleep(Duration::from_millis(5)); }
    let Some(p) = &a.tabs[0].page else { println!("{u}: no abre"); return }; println!("== {} «{}»", p.url, p.title); for n in p.dom.all(DOC).filter(|&n| is!(p.dom.n[n].tag, "input")) { let g = |s| p.dom.attr(n, s).text(); let ty = g(a!("type")); if ty != "hidden" || hint(&p.dom, n, "user") { println!("  {} {ty} name={} id={} ac={} visto={}", role(p, n), g(a!("name")), g(a!("id")), g(a!("autocomplete")), p.lay.box_of(n).is_some()); } }
}
