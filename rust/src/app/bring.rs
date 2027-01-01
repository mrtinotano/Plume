//! Traer de otro navegador los favoritos (el HTML que exportan todos) y las contraseñas (su CSV). Solo se lee el archivo que elige la persona; al otro navegador no se le toca nada.
use super::*;
use super::past::{FOLD, mark_of};
use std::io::Read;

/// Qué se espera del cuadro de elegir archivos cuando no lo pide una web.
pub(super) const OWN: u32 = u32::MAX; pub(super) const STARS: Id = 1; pub(super) const KEYS: Id = 2; pub(super) const EXT: Id = 3;
/// ¿Se añaden las extensiones eligiendo su archivo? Donde la ventana va encerrada y solo puede leer, no: se copia su carpeta.
pub(super) const BY_FILE: bool = cfg!(not(any(windows, target_os = "linux")));
const BIG: u64 = 64 << 20; const MOST: usize = 10_000;

/// Favoritos de un HTML de los de siempre: dirección y nombre, con su carpeta delante.
fn stars(b: &[u8]) -> Vec<(String, String)> {
    let (mut o, mut dirs, mut next): (Vec<(String, String)>, Vec<String>, String) = Default::default(); let mut p = 0;
    let text = |a: usize, tag: &[u8]| { let e = b.ifind(tag, a).unwrap_or(b.len()); (crate::html::plain(b.cut(a, e)).split_whitespace().collect::<Vec<_>>().join(" "), e) };
    while let Some(a) = b.findc(b'<', p) {
        let e = b.findc(b'>', a).unwrap_or(b.len()); let t = b.cut(a + 1, e); p = e + 1; if o.len() >= MOST { break; }
        if istarts(t, b"h3") { let (s, q) = text(p, b"</h3"); next = if t.has(b"PERSONAL_TOOLBAR_FOLDER=\"true\"") { String::new() } else { s.replace(['/', FOLD], " ").chars().take(80).collect() }; p = q; }   // lo de la barra queda suelto, a la vista
        else if istarts(t, b"/dl") { dirs.pop(); } else if istarts(t, b"dl") { if dirs.len() < 200 { dirs.push(std::mem::take(&mut next)); } }
        else if istarts(t, b"a ") { let (name, q) = text(p, b"</a"); p = q; let Some(h) = t.ifind(b"href=\"", 0) else { continue }; let u = crate::html::plain(t.cut(h + 6, t.findc(b'"', h + 6).unwrap_or(t.len()))); if !web(&u) || u.len() > 2000 { continue; }
            let dir = dirs.iter().filter(|d| !d.is_empty()).take(6).map(|d| &d[..]).collect::<Vec<_>>().join("/"); let name: String = name.chars().filter(|&c| c != FOLD).take(200).collect(); if !o.iter().any(|s| s.0 == u) { o.push((u, if dir.is_empty() { name } else { format!("{dir}{FOLD}{name}") })); } }
    } o
}
/// Las filas de un CSV, con sus comillas.
fn rows(t: &str) -> Vec<Vec<String>> {
    let (mut o, mut row, mut s, mut q): (Vec<Vec<String>>, Vec<String>, String, bool) = Default::default(); let mut it = t.trim_start_matches('\u{FEFF}').chars().peekable();
    while let Some(c) = it.next() { match c { '"' if q && it.peek() == Some(&'"') => { s.push('"'); it.next(); } '"' if q => q = false, '"' if s.is_empty() => q = true, ',' if !q => row.push(std::mem::take(&mut s)), '\r' if !q => {} '\n' if !q => { row.push(std::mem::take(&mut s)); o.push(std::mem::take(&mut row)); } c => s.push(c) } if o.len() > MOST { return o; } }
    if !s.is_empty() || !row.is_empty() { row.push(s); o.push(row); } o
}
/// Contraseñas de un CSV: sitio, usuario y contraseña. Las columnas se conocen por su nombre.
fn keys(t: &str) -> Vec<(String, String, String)> {
    let l = rows(t); let Some(head) = l.first() else { return vec![] }; let col = |names: &[&str]| head.iter().position(|h| names.contains(&&h.trim().to_ascii_lowercase()[..])); let (Some(u), Some(p)) = (col(&["url", "login_uri", "website", "web site", "origin"]), col(&["password", "login_password", "contraseña"])) else { return vec![] }; let n = col(&["username", "login_username", "login", "usuario", "user"]);
    let mut o: Vec<(String, String, String)> = vec![]; for r in &l[1..] { let (Some(u), Some(p)) = (r.get(u), r.get(p)) else { continue }; if !web(u) || p.is_empty() || p.len() > 1000 { continue; } let k = (net::origin(u), n.and_then(|n| r.get(n)).map_or(String::new(), |s| s.trim().chars().take(300).collect()), p.clone()); if net::host(&k.0).is_empty() || o.iter().any(|x| (&x.0, &x.1) == (&k.0, &k.1)) { continue; } o.push(k); } o
}
fn count(n: usize, one: &str, many: &str) -> String { format!("{n} {}", loc(if n == 1 { one } else { many })) }

impl App {
    /// Pregunta por el archivo.
    pub(super) fn bring(&mut self, what: Id) { self.page_picks((0, 0, OWN), what, match what { STARS => ".html,.htm", EXT => ".zip,.crx", _ => ".csv" }, false, ""); }
    /// Ya lo ha elegido.
    pub(super) fn brought(&mut self, what: Id, l: Vec<wire::Chosen>) {
        let Some((name, f)) = l.into_iter().next().and_then(|(h, n, len, _)| Some((n, plat::given(h).filter(|_| len <= BIG)?))) else { return }; let mut b = vec![]; if f.take(BIG).read_to_end(&mut b).is_err() { return; } if what == EXT { self.told = match self.guard.exts.add_file(&name, &b) { Some(n) => format!("Añadida: {n}. Mira lo que pide y, si te parece bien, actívala."), None => "Ese archivo no es una extensión.".into() }; self.ext_sync(); return self.repaint("about:extensiones"); } let Some(k) = &self.kept else { return };
        let (page, told) = if what == STARS {
            let (all, now) = (stars(&b), &mut self.log.stars); let n = all.len(); let l: Vec<_> = all.into_iter().filter(|s| !now.iter().any(|x| x.0 == s.0)).collect(); for (u, s) in &l { k.star(u, Some(s.clone())); } let had = n - l.len(); let new = l.len(); now.extend(l); k.now();
            ("about:favoritos", if n == 0 { "En ese archivo no hay favoritos. Tiene que ser el HTML que sale al exportarlos.".into() } else { format!("Hecho: {}{}", count(new, "favorito nuevo", "favoritos nuevos"), if had > 0 { loc(&format!(", y {} que ya tenías.", had)).into_owned() } else { ".".into() }) })
        } else {
            let (all, now) = (keys(&String::from_utf8_lossy(&b)), k.keys()); let n = all.len(); let l: Vec<_> = all.into_iter().filter(|s| !now.iter().any(|x| (&x.0, &x.1) == (&s.0, &s.1))).collect(); let (new, had) = (l.len(), n - l.len()); k.keys_in(l);
            ("about:claves", if n == 0 { "En ese archivo no hay contraseñas. Tiene que ser el CSV que sale al exportarlas.".into() } else { format!("Hecho: {}{} Ahora borra ese archivo, y vacía la papelera: lleva tus contraseñas sin cifrar.", count(new, "contraseña nueva", "contraseñas nuevas"), if had > 0 { loc(&format!(", y {} que ya estaban y no he tocado.", had)).into_owned() } else { ".".into() }) })
        };
        self.told = told; self.repaint(page);
    }
    /// Vuelve a pintar esa página propia, si está abierta.
    fn repaint(&mut self, page: &str) { for i in 0..self.tabs.len() { if self.tabs[i].url == page { self.navigate(i, page, vec![], false); break; } } self.cmd(Cmd::Chrome); }
    /// Lo que se pulsa en about:extensiones.
    pub(super) fn exts_go(&mut self, arg: &str) { if BY_FILE && arg == "traer" { return self.bring(EXT); } if let Some(id) = arg.strip_prefix("quitar=").filter(|_| BY_FILE) { if self.guard.exts.list.iter().any(|e| e.id == id && e.on) { self.guard.exts.toggle(id); self.ext_sync(); } self.guard.exts.remove(id); } else { self.guard.exts.toggle(arg); } self.ext_sync(); }
    /// El aviso de lo que se acaba de hacer: sale una vez.
    pub(super) fn say_told(&mut self) -> String { let t = std::mem::take(&mut self.told); if t.is_empty() { t } else { format!("<p class=e>{}</p>", escape_html(&t)) } }

    // ---------- about:favoritos ----------
    /// Los favoritos: los sueltos y, detrás, los de cada carpeta, plegadas.
    pub(super) fn star_list(&self, cut: bool) -> String {
        let mut dirs: Vec<(&str, String, usize)> = vec![]; let mut o = String::new();
        for (u, s) in &self.log.stars {
            let (dir, name) = s.split_once(FOLD).unwrap_or(("", s)); let row = format!("<div class=e><div><a href=\"{}\"><b>{}</b></a><br><span class=g>{}</span></div>{}</div>", escape_html(u), escape_html(if name.is_empty() { u } else { name }), escape_html(&super::past::bare(u).chars().take(90).collect::<String>()), if cut { let m = mark_of(u); format!("<a href=\"about:favoritos?editar={m}\">Cambiar</a><a href=\"about:favoritos?quitar={m}\">Quitar</a>") } else { String::new() });
            if dir.is_empty() { o += &row; } else { match dirs.iter_mut().find(|d| d.0 == dir) { Some(d) => { d.1 += &row; d.2 += 1; } None => dirs.push((dir, row, 1)) } }
        }
        dirs.sort_by_key(|d| d.0.to_lowercase()); for (d, l, n) in dirs { o += &format!("<details><summary><b>{}</b> <span class=g>{n}</span></summary>{l}</details>", escape_html(&d.replace('/', " › "))); } o
    }
    pub(super) fn stars_doc(&mut self) -> Vec<u8> {
        let mut h = format!("<h1>Favoritos</h1>{}", self.say_told()); let m = std::mem::take(&mut self.edit_star);
        if let Some((u, s)) = self.log.stars.iter().find(|s| mark_of(&s.0) == m) {
            let (dir, name) = s.split_once(FOLD).unwrap_or(("", s)); let mut dirs: Vec<&str> = self.log.stars.iter().filter_map(|s| Some(s.1.split_once(FOLD)?.0)).collect(); dirs.sort_unstable(); dirs.dedup();
            h += &format!("<form class=f action=\"about:favoritos\"><p class=g>{}</p><input type=hidden name=m value=\"{m}\"><label>Nombre<input name=nombre value=\"{}\"></label><label>Carpeta<input name=carpeta value=\"{}\" placeholder=\"Ninguna\"></label><p class=g>{}</p><p><button>Guardar</button> <a href=\"about:favoritos\">Cancelar</a></p></form>", escape_html(&u.chars().take(200).collect::<String>()), escape_html(name), escape_html(dir), if dirs.is_empty() { "Escribe un nombre y se crea la carpeta.".into() } else { format!("Las que hay: {}.", escape_html(&dirs.join(", "))) });
            return doc("Favoritos", &h);
        }
        h += &if self.log.stars.is_empty() && self.phone() { "<p>No tienes ninguno. Para guardar la web que estás viendo, elige «Guardar en favoritos» en el menú.</p>".into() } else if self.log.stars.is_empty() { "<p>No tienes ninguno. Para guardar la web que estás viendo, pulsa la estrella de la barra o Ctrl+D.</p>".into() } else { self.star_list(true) };
        doc("Favoritos", &(h + "<h2>Traer los de otro navegador</h2><p class=g>En Chrome: menú de los tres puntos › Marcadores y listas › Administrador de marcadores; allí, los tres puntos de arriba a la derecha › Exportar marcadores. Después elige aquí ese archivo. En los demás navegadores es parecido.</p><p><a href=\"about:favoritos?traer\">Elegir el archivo</a></p>"))
    }
    pub(super) fn stars_go(&mut self, arg: &str) {
        let of = |a: &App, m: &str| a.log.stars.iter().find(|s| mark_of(&s.0) == m).cloned();
        if arg == "traer" { self.bring(STARS); } else if let Some(m) = arg.strip_prefix("quitar=") { if let Some(s) = of(self, m) { self.star_set(&s.0, None); } } else if let Some(m) = arg.strip_prefix("editar=") { self.edit_star = m.into(); }
        else { let q = args(arg); let get = |k: &str| q.iter().find(|x| x.0 == k).map_or("", |x| x.1.trim()); if let Some(s) = of(self, get("m")) { let clean = |s: &str| s.chars().filter(|&c| c != FOLD && !c.is_control()).take(200).collect::<String>(); let dir = clean(get("carpeta")).split('/').map(str::trim).filter(|d| !d.is_empty()).collect::<Vec<_>>().join("/"); let name = clean(get("nombre")); self.star_set(&s.0, Some(if dir.is_empty() { name } else { format!("{dir}{FOLD}{name}") })); } }
    }
}
/// Lo que manda un formulario de las páginas propias.
pub(super) fn args(s: &str) -> Vec<(String, String)> { let t = |s: &str| String::from_utf8_lossy(&net::unpct(s.replace('+', " ").as_bytes())).into_owned(); s.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (t(k), t(v))).collect() }

#[cfg(test)] #[test] fn traer_de_otro() {
    let h = "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n<DT><H3 ADD_DATE=\"1\" PERSONAL_TOOLBAR_FOLDER=\"true\">Barra</H3>\n<DL><p>\n<DT><A HREF=\"https://uno.example/?a=1&amp;b=2\" ICON=\"data:x\">Uno &amp; <b>m&aacute;s</b></A>\n<DT><H3>Tra/bajo</H3>\n<DL><p>\n<DT><A HREF=\"https://dos.example/\">Dos</A>\n<DT><H3>Dentro</H3><DL><p><DT><A HREF=\"https://tres.example/\">Tres</A></DL><p>\n</DL><p>\n<DT><A HREF=\"javascript:alert(1)\">no</A>\n<DT><A HREF=\"https://dos.example/\">repetido</A>\n</DL><p>\n<DT><H3>Vacía</H3><DL><p></DL><p><DT><A HREF=\"http://cuatro.example/\"></A>\n</DL><p>";
    let e = |a: &str, b: &str| (a.to_string(), b.replace('|', "\u{1f}")); assert_eq!(stars(h.as_bytes()), [e("https://uno.example/?a=1&b=2", "Uno & más"), e("https://dos.example/", "Tra bajo|Dos"), e("https://tres.example/", "Tra bajo/Dentro|Tres"), e("http://cuatro.example/", "")]); assert!(stars(b"<a href=\"https://x").len() < 2 && stars(b"<dl><dl><a <h3").is_empty());
    let k = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string()); assert_eq!(keys("\u{feff}name,url,username,password,note\r\nuno,https://www.uno.example/entrar?x=1,ana,\"a,\"\"b\"\"\nc\",\r\nandroid,android://abc@com.x/,ana,x,\r\n,https://www.uno.example/otra,ana,vieja,\r\nsin,https://dos.example/,,luna,"), [k("https://www.uno.example", "ana", "a,\"b\"\nc"), k("https://dos.example", "", "luna")]);
    assert_eq!(keys("\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://uno.example\",\"eva\",\"z\",\"\""), [k("https://uno.example", "eva", "z")]); for t in [h, "url,username,password\nhttps://a.example,\"b\"\"ñ,c\n\"\",\n"] { for i in 0..=t.len() { stars(&t.as_bytes()[..i]); stars(&t.as_bytes()[i..]); if let (Some(a), Some(b)) = (t.get(..i), t.get(i..)) { keys(a); keys(b); } } } let t0 = std::time::Instant::now(); stars("<dl><dt><h3>x".repeat(100_000).as_bytes()); stars("<a href=\"https://x/".repeat(100_000).as_bytes()); keys(&format!("url,username,password\n{}", "\"".repeat(1 << 20))); assert!(t0.elapsed().as_secs() < 5, "{:?}", t0.elapsed());
    assert!(keys("a,b\n1,2").is_empty() && keys("").is_empty()); assert_eq!(args("a=1+2&b=%C3%B1"), [("a".into(), "1 2".into()), ("b".into(), "ñ".into())]);
}
