//! La nota de que hay una versión nueva de Plume. Sale sola, como mucho una vez al día, y desde ella se baja y se pone; quien la comprueba y la cambia es el lanzador (ver `renew.rs`).
use super::*;
use super::ext_ui::{Card, Hit};
use crate::renew::{self, News};

/// Los números de sus dos peticiones: el papel y el archivo. Las de las listas del bloqueador empiezan en cero.
pub(super) const PAPER: usize = 1000; const THING: usize = 1001;
/// Un clic que ya venía de antes no contesta por la persona.
const EARLY: Duration = Duration::from_millis(500);
#[derive(Default, PartialEq, Clone, Copy, Debug)] enum Now { #[default] Quiet, Asking, Found, Loading, Checking, Ready, Failed }
#[derive(Default)] pub(super) struct Fresh { /** cuándo toca mirar */ at: Option<Instant>, now: Now, paper: Vec<u8>, new: Option<News>, /** lo ha pedido la persona: hay que contestarle aunque no haya nada */ asked: bool }
fn today() -> u64 { (crate::js::date::now() / 86_400_000.) as u64 }
/// De dónde se baja; en las pruebas, de otro sitio.
fn whence(name: &str, v: Option<&str>) -> String { if cfg!(test) { return format!("prueba:{name}"); } match (plat::lent::lab("NAV_NUEVA"), v) { (Some(b), _) => b.to_string_lossy().into_owned() + name, (_, Some(v)) => format!("{}/download/v{v}/{name}", renew::SITE), _ => format!("{}/latest/download/{name}", renew::SITE) } }

impl App {
    /// Se mira un rato después de abrir, para no estorbar, y solo desde la ventana que guarda las pestañas: nunca desde una privada.
    pub(super) fn news_start(&mut self) { if cfg!(target_os = "android") && self.log.mine.is_some() { let f = self.guard.dir.join(renew::FILE); if f.exists() { crate::kept::write(&f, None); } }   /* ahí ya está puesta */ if renew::on() && !cfg!(test) && !self.headless && !self.bar.private && link().is_none() && self.log.mine.is_some() { self.fresh.at = Some(Instant::now() + Duration::from_secs(if plat::lent::lab("NAV_NUEVA").is_some() { 0 } else { 20 })); } }
    pub(super) fn news_tick(&mut self) {
        if plat::lent::lab("NAV_SI").is_some() && let Some(k) = self.hub.cards.iter().position(|c| c.news && !c.buttons.is_empty() && c.born.is_some_and(|t| t.elapsed() > EARLY)) { return self.news_click(k, Hit::Button(0)); }
        if self.fresh.at.is_none_or(|t| t > Instant::now()) { return; } self.fresh.at = Some(Instant::now() + Duration::from_secs(3600)); if self.prefs.get("versiones") == "no" || self.prefs.get("version-dia").parse().is_ok_and(|d: u64| d > today() && d <= today() + LATER) || !matches!(self.fresh.now, Now::Quiet | Now::Found) { return; } self.news_ask(false);
    }
    /// Pregunta a GitHub cuál es la última. No se le dice nada más que lo que dice cualquier petición.
    pub(super) fn news_ask(&mut self, by: bool) {
        if !renew::on() || matches!(self.fresh.now, Now::Asking | Now::Loading | Now::Checking) { return; } if by && matches!(self.fresh.now, Now::Found | Now::Ready) { return self.news_card(); } (self.fresh.now, self.fresh.asked) = (Now::Asking, by); if by { self.told = "Mirando si hay una versión nueva…".into(); }
        self.net.fetch(Request { url: whence(renew::PAPER, None), kind: Kind::List, idx: PAPER, ..Default::default() });
    }
    pub(super) fn news_got(&mut self, r: Response) {
        let ok = r.error.is_empty() && r.status == 200; if r.req.idx == THING { if self.fresh.now == Now::Loading { let f = self.guard.dir.join(renew::FILE); if ok && crate::kept::write(&f, Some(&renew::pack(&self.fresh.paper, &r.body))) && self.split.farm.as_mut().is_some_and(|f| f.nest.renew(false)) { self.fresh.now = Now::Checking; } else { self.news_fail(); } } return; }
        if self.fresh.now != Now::Asking { return; } self.fresh.now = Now::Quiet; let w = if ok { renew::read(&r.body) } else { Err(()) }; if w.is_ok() { self.prefs.set("version-dia", &(today() + 1).to_string()); }
        let say = match w { Err(()) => "No se ha podido mirar si hay una versión nueva. Prueba más tarde.", Ok(None) => "Tienes la última versión.", Ok(Some(n)) => { (self.fresh.paper, self.fresh.new, self.fresh.now) = (r.body, Some(n), Now::Found); self.news_card(); "" } };
        if std::mem::take(&mut self.fresh.asked) { for i in 0..self.tabs.len() { if self.tabs[i].url == "about:ajustes" { self.told = say.into(); self.navigate(i, "about:ajustes", vec![], false); } } }
    }
    /// Lo que ha contestado el lanzador.
    pub(super) fn news_said(&mut self, n: u64) {
        match n {
            renew::GOOD if cfg!(target_os = "android") => { self.fresh.now = Now::Found; self.news_shut(); if let Some(f) = self.split.farm.as_mut() { f.nest.renew(true); } }   // de aquí en adelante pregunta Android
            renew::GOOD => { self.fresh.now = Now::Ready; self.news_card(); } renew::GO => { self.prefs.set("volver", "si"); self.cmd(Cmd::Quit); } renew::OTHERS => self.news_note("Hay otra ventana de Plume abierta".into(), "La versión nueva se pondrá cuando las cierres todas.", &["Entendido"]), _ => self.news_fail() }
    }
    fn news_fail(&mut self) { self.fresh.now = Now::Failed; self.news_card(); }
    /// La nota, según por dónde vaya.
    fn news_card(&mut self) {
        let v = self.fresh.new.as_ref().map_or("", |n| &n.v).to_string(); match self.fresh.now {
            Now::Found if cfg!(target_os = "ios") => self.news_note(format!("Plume {v} está disponible"), "La tienes en GitHub.", &["Ver", "Luego"]), Now::Found => self.news_note(format!("Plume {v} está disponible"), "Se descarga de GitHub y se comprueba que es auténtica. Tus pestañas, contraseñas y ajustes se quedan como están.", &["Actualizar", "Luego"]),
            Now::Loading => self.news_note(format!("Descargando Plume {v}…"), "Puedes seguir navegando.", &[]), Now::Ready => self.news_note(format!("Plume {v} está lista"), "Se pondrá cuando cierres el navegador. Si lo reinicias ahora, vuelven las mismas pestañas.", &["Reiniciar", "Al cerrar"]),
            Now::Failed => self.news_note("No se ha podido actualizar".into(), "Todo sigue como estaba. También puedes descargar la versión nueva tú.", &["Abrir la página", "Cerrar"]), _ => {} }
    }
    fn news_note(&mut self, title: String, text: &str, buttons: &[&str]) { self.news_shut(); self.new_card(Card { news: true, stay: true, title: loc(&title).into(), text: loc(text).into(), buttons: buttons.iter().map(|b| loc(b).into()).collect(), ..Default::default() }); }
    fn news_shut(&mut self) { while let Some(k) = self.hub.cards.iter().position(|c| c.news) { self.hub.drop_card(k); self.cmd(Cmd::View); } }
    pub(super) fn news_click(&mut self, k: usize, h: Hit) {
        let c = &self.hub.cards[k]; if h == Hit::Body || h == Hit::Button(0) && c.born.is_none_or(|t| t.elapsed() < EARLY) { return; } let yes = h == Hit::Button(0) && c.buttons.len() > 1; let now = self.fresh.now;
        if yes && now == Now::Ready { if !self.stay() && !self.split.farm.as_mut().is_some_and(|f| f.nest.renew(true)) { self.news_fail(); } return; } self.news_shut();
        match now {
            Now::Found if yes && cfg!(not(target_os = "ios")) => { let Some(n) = &self.fresh.new else { return }; let url = whence(&n.file, Some(&n.v)); self.fresh.now = Now::Loading; self.net.fetch(Request { url, kind: Kind::List, idx: THING, ..Default::default() }); self.news_card(); }
            Now::Found | Now::Failed => { self.fresh.now = Now::Quiet; if yes { self.open(&format!("{}/latest", renew::SITE), true); } else if now == Now::Found { self.prefs.set("version-dia", &(today() + LATER).to_string()); } } _ => {} }
    }
}
/// «Luego» son tres días.
const LATER: u64 = 3;

/// De la pregunta al cierre, con sus tropiezos. Lo que no está firmado no se enseña ni se baja.
#[cfg(test)] #[test] fn nota_de_version() {
    use renew::tests::PAPER as P; type Said = Arc<std::sync::Mutex<(Vec<bool>, std::collections::VecDeque<u64>)>>; struct Hand(Said); impl super::split::Nest for Hand { fn born(&mut self, _: u32) -> Option<wire::Pipe> { None } fn sheet(&mut self, _: u32, _: usize, _: u32) {} fn ready(&mut self) -> Option<(u32, u64, u64)> { None } fn kill(&mut self, _: u32) {} fn renew(&mut self, l: bool) -> bool { self.0.lock().unwrap().0.push(l); true } fn filed(&mut self) -> Option<super::saves::Filed> { self.0.lock().unwrap().1.pop_front().map(super::saves::Filed::New) } }
    let d = crate::tests::dir("nota"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let said = Said::default(); let mut a = App::new(&d, false); a.set_size(800, 600); a.split_by(Box::new(Hand(said.clone()))); a.open(HOME, true); let got = |a: &mut App, idx: usize, status: u16, b: &[u8]| a.on_response(Response { req: Request { kind: Kind::List, idx, ..Default::default() }, status, body: b.to_vec(), ..Default::default() });
    let card = |a: &App| a.hub.cards.iter().map(|c| format!("{}|{}", c.title, c.buttons.join(","))).collect::<Vec<_>>().join(" "); let press = |a: &mut App, h: Hit| { a.hub.cards[0].born = Some(Instant::now() - EARLY * 2); a.card_click(0, h); }; let tell = |a: &mut App, n: u64| { said.lock().unwrap().1.push_back(n); a.saves_in(); };
    // lo que no es de fiar, o no contesta: ni una palabra, y se vuelve a mirar
    for (s, b) in [(404, P.to_vec()), (200, b"<html>".to_vec()), (200, { let mut x = P.to_vec(); x[7] ^= 1; x })] { a.news_ask(false); got(&mut a, news::PAPER, s, &b); assert_eq!((card(&a), a.prefs.get("version-dia")), ("".into(), "")); } got(&mut a, news::PAPER, 200, P); assert_eq!(card(&a), "");   // nadie lo ha pedido
    a.news_ask(false); got(&mut a, news::PAPER, 200, P); assert_eq!(card(&a), "Plume 9.1.0 está disponible|Actualizar,Luego"); assert_eq!(a.prefs.get("version-dia"), (today() + 1).to_string());
    a.hub.cards[0].born = None; a.card_click(0, Hit::Button(0)); a.card_click(0, Hit::Body); assert!(a.fresh.now == Now::Found); press(&mut a, Hit::Button(1)); assert_eq!((card(&a), a.prefs.get("version-dia")), ("".into(), &(today() + LATER).to_string()[..])); a.fresh.at = Some(Instant::now()); a.news_tick(); assert!(a.fresh.now == Now::Quiet);
    // a la segunda sí; el archivo llega mal, y luego bien
    for (f, want) in [(&b"malo"[..], renew::BAD), (b"hola", renew::GOOD)] { a.fresh.now = Now::Quiet; a.hub.cards.clear(); a.news_ask(true); got(&mut a, news::PAPER, 200, P); press(&mut a, Hit::Button(0)); assert_eq!(card(&a), "Descargando Plume 9.1.0…|"); got(&mut a, THING, 200, f); assert_eq!((said.lock().unwrap().0.pop(), std::fs::read(d.join(renew::FILE)).unwrap()), (Some(false), renew::pack(P, f))); tell(&mut a, want); assert_eq!(card(&a), if want == renew::BAD { "No se ha podido actualizar|Abrir la página,Cerrar" } else { "Plume 9.1.0 está lista|Reiniciar,Al cerrar" }); }
    let quit = |a: &mut App| a.cmds.drain(..).any(|c| matches!(c, Cmd::Quit)); press(&mut a, Hit::Button(0)); assert_eq!(said.lock().unwrap().0.pop(), Some(true)); tell(&mut a, renew::OTHERS); assert!(!quit(&mut a) && card(&a).starts_with("Hay otra ventana")); press(&mut a, Hit::Button(0)); assert_eq!(card(&a), ""); a.news_ask(true); press(&mut a, Hit::Button(0)); tell(&mut a, renew::GO); assert!(quit(&mut a)); assert_eq!(a.prefs.get("volver"), "si");
}
