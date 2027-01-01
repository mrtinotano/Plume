//! Los avisos que manda una web (`Notification`): que ha llegado un mensaje, un correo. Solo la que la persona ha dejado, y mientras la tenga abierta. Salen como tarjetas en la ventana, que se ilumina en la barra de tareas.
use super::*;
use super::ext_ui::{Card, Hit};
use super::split::cap;

pub(super) struct Bell { to: (u32, u32), site: String, /** su número en la página */ n: u32, tag: String, /** no avisa: pide permiso */ ask: bool }
/// Un clic que ya venía de antes no contesta por la persona.
const EARLY: Duration = Duration::from_millis(500);
/// Los que puede tener a la vista una web.
const FEW: usize = 3;
const KEY: &str = "avisos:";

impl App {
    /// ¿Puede avisar ese sitio? Con las palabras que usan las webs.
    pub(super) fn bell_may(&self, site: &str) -> &'static str {
        if self.bar.private || !web(site) || !(site.starts_with("https:") || net::near_host(&net::host(site))) { return "denied"; } match self.prefs.get(&format!("{KEY}{site}")) { "si" => "granted", "no" => "denied", _ => "default" }
    }
    /// Una página pide permiso (0), avisa (1) o quita lo que avisó (2). `ok`: es la que se ve y la persona acaba de tocar algo.
    pub(super) fn bell(&mut self, to: (u32, u32), site: &str, (what, n, title, text, tag): (u8, u32, String, String, String), ok: bool) {
        let may = self.bell_may(site); let host = net::brief(&net::host(site)); let find = |s: &App, f: &dyn Fn(&Bell) -> bool| s.hub.cards.iter().position(|c| c.bell.as_ref().is_some_and(f));
        let c = match what {
            0 => { if may != "default" || !ok { return self.bell_tell(to, n, may); } while let Some(k) = find(self, &|b| b.ask && b.site == site) { self.card_end(k, false); } Card { title: loc("¿Dejar que esta web te avise?").into(), text: loc(&format!("{host} quiere mandarte avisos, por ejemplo cuando te llegue un mensaje. Solo salen mientras la tengas abierta en una pestaña.")).into(), buttons: vec![loc("Permitir").into(), loc("No permitir").into()], stay: true, ..Default::default() } }
            1 if may != "granted" => return self.bell_tell(to, n, "error"),
            1 => { while let Some(k) = find(self, &|b| !b.ask && b.site == site && !tag.is_empty() && b.tag == tag) { self.card_end(k, false); } while self.hub.cards.iter().filter(|c| c.bell.as_ref().is_some_and(|b| !b.ask && b.site == site)).count() >= FEW { let k = find(self, &|b| !b.ask && b.site == site).unwrap(); self.card_end(k, false); } Card { title: cap(title, 200), text: format!("{host}\n{}", cap(text, 500)), ..Default::default() } }
            _ => { if let Some(k) = find(self, &|b| !b.ask && b.to == to && b.n == n) { self.card_end(k, false); } return; }
        };
        self.new_card(Card { bell: Some(Bell { to, site: site.into(), n, tag: cap(tag, 200), ask: what == 0 }), ..c });
    }
    fn bell_tell(&self, to: (u32, u32), n: u32, s: &str) { self.tell_page(to, In::Noted((n, s.into()))); }
    pub(super) fn bell_click(&mut self, k: usize, h: Hit) {
        let c = &self.hub.cards[k]; let ask = c.bell.as_ref().is_some_and(|b| b.ask); if ask && (h == Hit::Body || h == Hit::Button(0) && c.born.is_none_or(|t| t.elapsed() < EARLY)) { return; }
        let Some(b) = self.hub.drop_card(k).bell else { return }; self.cmd(Cmd::View);
        if ask { match h { Hit::Button(0) => self.prefs.set(&format!("{KEY}{}", b.site), "si"), Hit::Button(_) => self.prefs.set(&format!("{KEY}{}", b.site), "no"), _ => {} } return self.bell_tell(b.to, b.n, self.bell_may(&b.site)); }
        if h == Hit::Body { if let Some(i) = self.tabs.iter().position(|t| t.id == b.to.0) { self.select(i); } self.bell_tell(b.to, b.n, "click"); } self.bell_shut(b);
    }
    /// La tarjeta se ha ido sola.
    pub(super) fn bell_shut(&mut self, b: Bell) { self.bell_tell(b.to, b.n, if b.ask { "default" } else { "close" }); }
    /// En los ajustes: las webs a las que ya se ha contestado.
    pub(super) fn bell_list(&self) -> String {
        let l: String = self.prefs.all(KEY).map(|(s, v)| format!("<li>{}: <span>{}</span> · <a href=\"about:ajustes?avisos={}\">Olvidar</a></li>", escape_html(net::host(s).as_str()), if v == "si" { "puede avisarte" } else { "no puede" }, enc(s))).collect();
        format!("<h2>Webs que pueden mandarte avisos</h2>{}", if l.is_empty() { "<p>Ninguna. Cuando una web quiera avisarte de algo, te lo preguntará.</p>".into() } else { format!("<ul>{l}</ul>") })
    }
    pub(super) fn bell_forget(&mut self, site: &str) { self.prefs.set(&format!("{KEY}{site}"), ""); }
}

#[cfg(test)] #[test] fn avisos_de_webs() {
    let d = crate::tests::dir("avisos"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let mut a = App::new(&d, false); a.set_size(800, 600); a.open(HOME, true); let to = (a.tabs[0].id, 1); let u = "https://uno.example"; let q = |k: u8, n: u32, t: &str, g: &str| (k, n, t.to_string(), "texto".to_string(), g.to_string()); let titles = |a: &App| a.hub.cards.iter().map(|c| c.title.clone()).collect::<String>();
    // sin permiso no sale nada, y sin que la persona haya tocado la web ni se pregunta
    a.bell(to, u, q(1, 1, "Hola", ""), true); a.bell(to, u, q(0, 2, "", ""), false); assert_eq!((titles(&a), a.bell_may(u)), ("".into(), "default"));
    a.bell(to, u, q(0, 3, "", ""), true); a.bell(to, u, q(0, 4, "", ""), true); assert_eq!(titles(&a), "¿Dejar que esta web te avise?"); a.bell_click(0, Hit::Button(0)); a.bell_click(0, Hit::Body); assert_eq!((a.hub.cards.len(), a.bell_may(u)), (1, "default"));   // demasiado pronto
    a.hub.cards[0].born = Some(Instant::now() - EARLY * 2); a.bell_click(0, Hit::Button(0)); assert_eq!((a.hub.cards.len(), a.bell_may(u), a.bell_may("http://uno.example"), a.bell_may("https://dos.example"), a.bell_may("null")), (0, "granted", "denied", "default", "denied"));
    // el mismo asunto se cambia por el nuevo, y no se amontonan
    for (n, t, g) in [(5, "A", "x"), (6, "B", "x"), (7, "C", ""), (8, "D", ""), (9, "E", "")] { a.bell(to, u, q(1, n, t, g), false); } assert_eq!(titles(&a), "CDE"); a.bell((to.0, 2), u, q(2, 8, "", ""), false); assert_eq!(titles(&a), "CDE"); a.bell(to, u, q(2, 8, "", ""), false); assert_eq!(titles(&a), "CE");
    a.open(HOME, true); a.bell_click(0, Hit::Body); assert_eq!((a.cur, titles(&a)), (0, "E".into())); let mut b = App::new(&d, false); assert_eq!(b.bell_may(u), "granted"); b.bar.private = true; assert_eq!(b.bell_may(u), "denied");
    a.navigate(0, "about:ajustes?avisos=https%3A%2F%2Funo.example", vec![], true); assert_eq!(a.bell_may(u), "default");
}
