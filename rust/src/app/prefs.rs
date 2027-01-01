//! Lo que ha decidido la persona (`about:ajustes`), el menú del botón de la barra y el de cada pestaña. Se guarda en `datos/ajustes.txt`, una cosa por línea.
use super::*;
use super::bring::args;
use super::ext_ui::Pick;
use std::collections::BTreeMap;

/// Buscadores: nombre y dirección, con `%s` donde va lo que se busca. El primero es el de siempre.
const FINDERS: [(&str, &str); 8] = [("DuckDuckGo sin adornos", "https://html.duckduckgo.com/html/?q=%s"), ("DuckDuckGo", "https://duckduckgo.com/?q=%s"), ("Google", "https://www.google.com/search?q=%s"), ("Bing", "https://www.bing.com/search?q=%s"), ("Brave", "https://search.brave.com/search?q=%s"), ("Startpage", "https://www.startpage.com/do/search?q=%s"), ("Ecosia", "https://www.ecosia.org/search?q=%s"), ("Qwant", "https://www.qwant.com/?q=%s")];
#[derive(Default)] pub(super) struct Prefs { at: PathBuf, m: BTreeMap<String, String>, /** cómo está puesto en Windows: `1`, es el predeterminado; `0`, está apuntado; vacío, no se sabe o no está */ pub sys: Option<String> }
impl Prefs {
    pub fn load(dir: &Path) -> Prefs { let at = dir.join("datos/ajustes.txt"); let t = std::fs::read(&at).map_or(String::new(), |b| b.text()); Prefs { at, m: t.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().into(), v.trim().into())).collect(), sys: None } }
    pub fn get(&self, k: &str) -> &str { self.m.get(k).map_or("", |v| v) }
    pub fn set(&mut self, k: &str, v: &str) {
        let v: String = v.chars().filter(|c| !c.is_control()).take(1000).collect(); if self.get(k) == v { return; } if v.is_empty() { self.m.remove(k); } else { self.m.insert(k.into(), v); }
        if self.at.as_os_str().is_empty() { return; } let t: String = self.m.iter().map(|(k, v)| format!("{k}={v}\n")).collect(); crate::kept::write(&self.at, Some(t.as_bytes()));
    }
    /// Lo que empieza por `k`, sin ese principio.
    pub fn all(&self, k: &str) -> impl Iterator<Item = (&str, &str)> { self.m.iter().filter_map(move |(n, v)| Some((n.strip_prefix(k)?, v.as_str()))) }
    /// Desde ahora los cambios son solo de esta ventana.
    pub fn freeze(&mut self) { self.at = PathBuf::new(); }
    /// Dónde se busca.
    pub fn finder(&self) -> &str { let f = self.get("buscador"); if web(f) && f.contains("%s") { f } else { FINDERS[0].1 } }
    pub fn search(&self, s: &str) -> String { self.finder().replacen("%s", &enc(s), 1) }
    /// Lo que se abre en una pestaña nueva.
    pub fn home(&self) -> &str { let h = self.get("portada"); if web(h) { h } else { HOME } }
    /// ¿Con fondo oscuro? Si no lo ha dicho, como lo tenga en Windows.
    pub fn dark(&self) -> bool { match self.get("tema") { "oscuro" => true, "claro" => false, _ => plat::night() } }
    pub fn keep_keys(&self) -> bool { self.get("claves") != "no" }
    pub fn zoom(&self) -> f32 { self.get("zoom").parse::<f32>().ok().filter(|z| (30. ..=400.).contains(z)).map_or(1., |z| z / 100.) }
}
pub(super) fn item(s: &str) -> Item { Item { text: s.into(), ..Default::default() } }
pub(super) fn bar() -> (Item, Pick) { (Item { sep: true, ..Default::default() }, Pick::None) }

impl App {
    /// La persona ha cambiado el tema aquí o en Windows.
    pub fn retheme(&mut self) { let on = self.prefs.dark(); self.paint_it(on); }
    pub(super) fn paint_it(&mut self, on: bool) { if crate::css::DARK.swap(on, Ordering::Relaxed) != on { for t in &mut self.tabs { if let Some(p) = &mut t.page { p.env.vw = -1.; } } self.cmd(Cmd::View); } }
    /// Lo primero que se ve: las pestañas de la última vez, la portada, o lo que ha pedido otro programa.
    pub fn begin(&mut self, open: Option<&str>) { self.retheme(); if !self.restore() || open.is_some() { self.cur = self.tabs.len().saturating_sub(1); let h = if open.is_some() { HOME } else { self.prefs.home() }.to_string(); self.open(&h, true); } if let Some(u) = open { self.go(u); } }
    pub(super) fn blank(&mut self) { let h = self.prefs.home().to_string(); self.open(&h, true); self.cmd(Cmd::FocusAddr); }
    /// Otro programa ha pedido abrir una dirección y ya había una ventana.
    pub fn handed(&mut self, u: &str) { if web(u) && u.len() < 1 << 16 { self.open(u, true); } }
    /// La persona vuelve a la ventana: si estaba en los ajustes, puede venir de cambiar algo en Windows.
    pub fn back_here(&mut self) { if self.tabs.get(self.cur).is_some_and(|t| t.url == "about:ajustes") { self.setup(0); } }
    /// El botón del final de la barra.
    pub(super) fn main_menu(&mut self) {
        let own = |s: &str, u: &str| (item(s), Pick::Own(u.into())); let key = |s: &str, k: Key, on: bool| (Item { off: !on, ..item(s) }, Pick::Ctrl(k)); let page = web(&self.tabs[self.cur].url); let z = format!("Tamaño: {} %", (self.zoom * 100.).round());
        let mut o = self.phone_lines(); o.push(key("Pestaña nueva\tCtrl+T", Key::Char('T'), true)); if !super::hands::touch() { o.push(key("Ventana nueva\tCtrl+N", Key::Char('N'), true)); } if !cfg!(target_os = "ios") { o.push((item("Ventana privada\tCtrl+Mayús+N"), Pick::Tab(Tabby::Private))); } o.extend([bar(), key("Buscar en la página\tCtrl+F", Key::Char('F'), true), key("Imprimir\tCtrl+P", Key::Char('P'), true), key("Guardar la página\tCtrl+S", Key::Char('S'), page), bar(), (item(&z), Pick::None)]); for (s, k) in [("Más grande\tCtrl y +", Key::Plus), ("Más pequeño\tCtrl y -", Key::Minus), ("Normal\tCtrl+0", Key::Char('0'))] { let mut l = key(s, k, true); l.0.depth = 1; o.push(l); }
        o.extend([bar(), own("Favoritos", "about:favoritos"), own("Historial\tCtrl+H", "about:historial"), own("Descargas\tCtrl+J", "about:descargas"), own("Contraseñas", "about:claves"), own("Extensiones", "about:extensiones"), own("Bloqueador de anuncios", "about:bloqueador"), own("Sesiones y datos guardados", "about:datos"), bar(), key(if self.starred() { "Quitar de favoritos\tCtrl+D" } else { "Guardar en favoritos\tCtrl+D" }, Key::Char('D'), page), own("Ajustes", "about:ajustes")]);
        let x = self.win_w; self.pop_menu(o, String::new(), x, 0);
    }
    /// Botón derecho en una pestaña.
    pub(super) fn tab_menu(&mut self, i: usize, x: i32) {
        if i != self.cur { self.select(i); } let (n, hush) = (self.tabs.len(), self.hushed(self.tabs[i].id)); let on = |s: &str, on: bool, w: Tabby| (Item { off: !on, ..item(s) }, Pick::Tab(w));
        self.pop_menu(vec![on("Volver a cargar", true, Tabby::Load), on("Duplicar", true, Tabby::Twin), on(if hush { "Quitar el silencio a este sitio\tCtrl+M" } else { "Silenciar este sitio\tCtrl+M" }, web(&self.tabs[i].url), Tabby::Hush), bar(), on("Cerrar\tCtrl+W", true, Tabby::Shut), on("Cerrar las demás", n > 1, Tabby::Rest), on("Cerrar las de la derecha", i + 1 < n, Tabby::Right), bar(), on("Recuperar la última cerrada\tCtrl+Mayús+T", self.log_shut(), Tabby::Back)], String::new(), x, self.tab_h() - self.chrome_h());
    }
    pub(super) fn tabby(&mut self, w: Tabby) {
        let i = self.cur; match w {
            Tabby::Load => self.reload(), Tabby::Go(id) => if let Some(i) = self.tabs.iter().position(|t| t.id == id) { self.select(i); }, Tabby::Fore => self.hist_go(false), Tabby::Halt => self.stop(), Tabby::Guard => self.shield(), Tabby::Shut => self.close(i), Tabby::Back => self.reopen(), Tabby::Hush => self.hush_tab(i), Tabby::Private => self.setup(5), Tabby::Right => while self.tabs.len() > i + 1 { self.close(self.tabs.len() - 1); }, Tabby::Rest => { while self.tabs.len() > self.cur + 1 { self.close(self.tabs.len() - 1); } while self.cur > 0 { self.close(0); } }
            Tabby::Twin => { let u = self.t().url.clone(); self.open(&u, true); }
        }
    }

    // ---------- about:ajustes ----------
    pub(super) fn prefs_go(&mut self, arg: &str) {
        match arg { "windows" => return self.setup(1), "accesos" => return self.setup(2), "quitar" => return self.setup(3), "version" => return self.news_ask(true), _ => {} } let mut home = None; let mut f = None; let mut tongue = false;
        for (k, v) in args(arg) { let v = v.trim(); match &k[..] {
            "buscador" => f = Some(v.to_string()), "otro" if f.as_deref() == Some("otro") => f = Some(v.into()), "portada" => home = Some(if v.is_empty() || v.starts_with("about:") { String::new() } else if web(v) { v.into() } else { format!("https://{v}") }),
            "avisos" => self.bell_forget(v), "idioma" => { let v = if crate::say::ALL.iter().any(|l| l.0 == v) { v } else { "" }; tongue = self.prefs.get("idioma") != v; self.prefs.set("idioma", v); } "tema" if matches!(v, "claro" | "oscuro" | "windows") => { self.prefs.set("tema", v); self.retheme(); } "abrir" if matches!(v, "pestanas" | "nueva") => self.prefs.set("abrir", v), "claves" | "versiones" if matches!(v, "si" | "no") => self.prefs.set(&k, v), "barra" if matches!(v, "si" | "no") => { self.prefs.set("barra", v); self.cmd(Cmd::Bar); } "zoom" if v.parse::<u32>().is_ok_and(|z| (30..=400).contains(&z)) => { self.prefs.set("zoom", v); self.rezoom(); } _ => {} } }
        if let Some(h) = home { self.prefs.set("portada", &h); } let mut told = "Guardado."; if tongue { told = "Guardado. El idioma cambia al volver a abrir Plume."; } if let Some(f) = f { if web(&f) && f.contains("%s") { self.prefs.set("buscador", &f); } else { told = "Para usar otro buscador, pega su dirección con %s donde iría lo que buscas. Lo demás se ha guardado."; } } self.told = told.into();
    }
    /// Pone o quita la fila de favoritos.
    pub(super) fn shelf_flip(&mut self) { let on = self.prefs.get("barra") == "si"; self.prefs.set("barra", if on { "no" } else { "si" }); self.cmd(Cmd::Bar); }
    pub(super) fn setup(&mut self, what: u8) { if let Some(f) = self.split.farm.as_mut() { f.nest.setup(what); } }
    /// Cómo ha quedado en Windows.
    pub(super) fn was_setup(&mut self, s: String) { let new = self.prefs.sys.as_deref() != Some(&s); self.prefs.sys = Some(s); if new { for i in 0..self.tabs.len() { if self.tabs[i].url == "about:ajustes" { self.navigate(i, "about:ajustes", vec![], false); } } } }
    pub(super) fn prefs_doc(&mut self) -> Vec<u8> {
        self.setup(0); let p = &self.prefs; let pick = |k: &str, now: &str, l: &[(&str, &str)]| format!("<select name={k}>{}</select>", l.iter().map(|(v, t)| format!("<option value=\"{}\"{}>{}</option>", escape_html(v), if *v == now { " selected" } else { "" }, escape_html(t))).collect::<String>());
        let now = p.finder(); let known = FINDERS.iter().any(|f| f.1 == now); let mut l: Vec<(&str, &str)> = FINDERS.iter().map(|f| (f.1, f.0)).collect(); l.push(("otro", "Otro…")); let z = (p.zoom() * 100.).round().to_string(); let zooms: Vec<String> = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300].map(|z| z.to_string()).to_vec(); let zl: Vec<(String, String)> = zooms.iter().cloned().chain((!zooms.contains(&z)).then(|| z.clone())).map(|v| (v.clone(), format!("{v} %"))).collect(); let zl: Vec<(&str, &str)> = zl.iter().map(|x| (&x.0[..], &x.1[..])).collect();
        let sys = match p.sys.as_deref() { Some("1") => "<p>Es tu navegador predeterminado: los enlaces de otros programas se abren aquí.</p>".into(), Some("0") => "<p>Windows ya lo conoce. Falta que tú lo elijas: en su ventana, pulsa <b>Establecer como predeterminado</b>.</p><p><a href=\"about:ajustes?windows\">Abrir esa ventana</a></p>".into(), Some(_) if cfg!(not(windows)) => "<p>Para que los enlaces de otros programas se abran aquí.</p><p><a href=\"about:ajustes?windows\">Hacerlo mi navegador predeterminado</a></p>".into(), Some(_) => String::from("<p>Para que los enlaces de otros programas se abran aquí. Al pulsar se abre la ventana de Windows donde se elige; nada cambia hasta que lo elijas tú allí.</p><p><a href=\"about:ajustes?windows\">Hacerlo mi navegador predeterminado</a></p>"), None => String::new() };
        let mut h = format!("<h1>Ajustes</h1>{}", std::mem::take(&mut self.told)); if h.len() > 16 { h = h.replacen("</h1>", "</h1><p class=e>", 1) + "</p>"; } let p = &self.prefs;
        h += &format!("<form class=f action=\"about:ajustes\"><label>Buscador{}</label><label>Dirección de otro buscador<input name=otro value=\"{}\" placeholder=\"https://ejemplo.com/buscar?q=%s\"></label><label>Página de inicio y de las pestañas nuevas<input name=portada value=\"{}\" placeholder=\"La del navegador\"></label><label>Al abrir el navegador{}</label><label>Tema de las webs{}</label><label>Tamaño de las webs{}</label><label>Contraseñas{}</label><label>Fila de favoritos bajo la barra (Ctrl+Mayús+B){}</label><label>Idioma{}</label>{}<p><button>Guardar</button></p></form>",
            pick("buscador", if known { now } else { "otro" }, &l), if known { String::new() } else { escape_html(now) }, escape_html(p.get("portada")), pick("abrir", if p.get("abrir") == "nueva" { "nueva" } else { "pestanas" }, &[("pestanas", "Recuperar las pestañas de la última vez"), ("nueva", "Empezar de cero")]), pick("tema", match p.get("tema") { "" => "windows", t => t }, &[("windows", "Como Windows"), ("claro", "Claro"), ("oscuro", "Oscuro")]), pick("zoom", &z, &zl), pick("claves", if p.keep_keys() { "si" } else { "no" }, &[("si", "Preguntar si se guardan"), ("no", "No preguntar nunca")]), pick("barra", if p.get("barra") == "si" { "si" } else { "no" }, &[("no", "Escondida"), ("si", "A la vista")]), pick("idioma", p.get("idioma"), &[("", "Como Windows")].into_iter().chain(crate::say::ALL.map(|l| (l.0, l.1))).collect::<Vec<_>>()), if crate::renew::on() { format!("<label>Versiones nuevas{}</label>", pick("versiones", if p.get("versiones") == "no" { "no" } else { "si" }, &[("si", "Avisar cuando haya una (se mira en GitHub una vez al día)"), ("no", "No mirar nunca")])) } else { String::new() });
        if !sys.is_empty() { h += &format!("<h2>Navegador predeterminado</h2>{sys}"); }
        if !sys.is_empty() && cfg!(any(windows, target_os = "linux")) { h += &format!("<h2>Accesos directos</h2>{}<p><a href=\"about:ajustes?accesos\">Crear los accesos directos</a></p><p class=g><a href=\"about:ajustes?quitar\">Quitar de Windows lo que ha puesto el navegador</a></p>", if cfg!(windows) { "<p>Pone uno en el escritorio y otro en el menú Inicio.</p>" } else { "" }); }
        h += &self.bell_list(); doc("Ajustes", &(h + "<h2>Lo demás</h2><p><a href=\"about:favoritos\">Favoritos</a> · <a href=\"about:historial\">Historial</a> · <a href=\"about:descargas\">Descargas</a> · <a href=\"about:claves\">Contraseñas</a> · <a href=\"about:extensiones\">Extensiones</a> · <a href=\"about:bloqueador\">Bloqueador de anuncios</a> · <a href=\"about:datos\">Sesiones y datos guardados</a></p><p class=g>Plume " + env!("CARGO_PKG_VERSION") + if crate::renew::on() { " · <a href=\"about:ajustes?version\">Buscar una versión nueva</a>" } else { "" } + " · <a href=\"https://github.com/mrtinotano/Plume\">GitHub</a> · <a href=\"https://ko-fi.com/adriamartin\">♥ Ko-fi</a></p>"))
    }
}
/// Lo que se le hace a una pestaña desde su menú.
#[derive(Clone, Copy, PartialEq, Debug)] pub(super) enum Tabby { /** ir a esa */ Go(u32), Fore, Halt, /** el bloqueador, en esta web */ Guard, Load, Twin, Shut, Rest, Right, Back, Hush, Private }

#[cfg(test)] #[test] fn ajustes() {
    let d = crate::tests::dir("ajustes"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let new = || { let mut a = App::new(&d, false); a.set_size(800, 600); a }; let mut a = new(); assert!(a.prefs.search("dos palabras").starts_with("https://html.duckduckgo.com/html/?q=dos")); a.open(HOME, true); let i = a.cur;
    a.navigate(i, "about:ajustes?buscador=otro&otro=https%3A%2F%2Fbusca.example%2F%3Fq%3D%25s%26x%3D1&portada=uno.example&tema=oscuro&abrir=nueva&zoom=125&claves=no&raro=1", vec![], true); assert_eq!((a.tabs[i].url.as_str(), a.zoom), ("about:ajustes", 1.25)); assert!(crate::css::DARK.load(Ordering::Relaxed));
    let b = new(); assert_eq!((b.prefs.search("a b&c"), b.prefs.home(), b.prefs.keep_keys(), b.zoom, b.prefs.get("raro")), ("https://busca.example/?q=a+b%26c&x=1".into(), "https://uno.example", false, 1.25, "")); a.navigate(i, "about:ajustes?buscador=otro&otro=javascript:alert(%25s)&tema=claro&zoom=9000&portada=", vec![], true); assert_eq!((a.prefs.finder(), a.prefs.home(), a.zoom), ("https://busca.example/?q=%s&x=1", HOME, 1.25)); assert!(!crate::css::DARK.load(Ordering::Relaxed));
    // el menú de la pestaña
    for u in ["about:datos", "about:favoritos", "about:claves"] { a.open(u, true); } a.select(1); a.tabby(Tabby::Twin); let l = |a: &App| a.tabs.iter().map(|t| t.url.trim_start_matches("about:").to_string()).collect::<Vec<_>>().join(" "); assert_eq!((l(&a), a.cur), ("ajustes datos datos favoritos claves".into(), 2)); a.tabby(Tabby::Right); assert_eq!((l(&a), a.cur), ("ajustes datos datos".into(), 2)); a.select(1); a.tabby(Tabby::Rest); assert_eq!((l(&a), a.cur), ("datos".into(), 0));
}
