//! Extensiones con el mismo formato que Chrome: manifiesto, permisos, CSS y JavaScript para las páginas, y reglas declarativeNetRequest.
//! Lo que pueden pedir sus scripts está en `app/ext_api.rs`.
use crate::net::{self, Kind, Url, site};
use crate::util::*;
use crate::wire::Guest;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default, Debug, PartialEq)]
pub enum J { #[default] Null, Bool(bool), Num(f64), Str(String), Arr(Vec<J>), Obj(Vec<(String, J)>) }
static NULL: J = J::Null;
impl J {
    pub fn get(&self, k: &str) -> &J { if let J::Obj(o) = self { o.iter().find(|e| e.0 == k).map_or(&NULL, |e| &e.1) } else { &NULL } }
    pub fn arr(&self) -> &[J] { if let J::Arr(a) = self { a } else { &[] } }
    pub fn str(&self) -> &str { if let J::Str(s) = self { s } else { "" } }
    fn strs(&self) -> Vec<String> { self.arr().iter().map(|e| e.str().to_ascii_lowercase()).collect() }
    pub fn texts(&self) -> Vec<String> { self.arr().iter().map(|e| e.str().to_string()).filter(|s| !s.is_empty()).collect() }
    pub fn is(&self, b: bool) -> bool { *self == J::Bool(b) }
}
struct Json<'a> { s: &'a [u8], p: usize, d: u32 }
/// Las entradas de un objeto con el valor tal como está escrito, sin interpretarlo.
pub fn entries(s: &[u8]) -> Option<Vec<(String, String)>> { let mut j = Json { s, p: 0, d: 0 }; let mut o = vec![]; if j.sp() != b'{' { return None; } j.p += 1; if j.sp() == b'}' { return Some(o); } loop { if j.sp() != b'"' { return None; } let k = j.string()?; if j.sp() != b':' { return None; } j.p += 1; j.sp(); let at = j.p; j.val()?; o.push((k, s[at..j.p].text())); if !j.more(b'}')? { return Some(o); } } }
/// Escribe un texto como lo quiere JSON.
pub fn quote(s: &str) -> String { let mut r = String::with_capacity(s.len() + 2); r.push('"'); for c in s.chars() { match c { '"' => r += "\\\"", '\\' => r += "\\\\", c if (c as u32) < 32 || c == '\u{2028}' || c == '\u{2029}' => r += &format!("\\u{:04x}", c as u32), c => r.push(c) } } r.push('"'); r }
pub fn json(s: &[u8]) -> Option<J> { Json { s: s.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(s), p: 0, d: 0 }.val() }
impl Json<'_> {
    fn sp(&mut self) -> u8 { while ws(self.s.at(self.p)) { self.p += 1; } self.s.at(self.p) }
    fn hex(&mut self) -> u32 { let mut v = 0; for _ in 0..4 { v = v * 16 + hexv(self.s.at(self.p)).unwrap_or(0); self.p += 1; } v }
    fn string(&mut self) -> Option<String> {
        let mut r = vec![]; self.p += 1;
        loop {
            let c = *self.s.get(self.p)?; self.p += 1; if c == b'"' { return Some(r.text()); } if c != b'\\' { r.push(c); continue; }
            let c = *self.s.get(self.p)?; self.p += 1;
            match c { b'n' => r.push(b'\n'), b't' => r.push(b'\t'), b'r' => r.push(b'\r'), b'b' => r.push(8), b'f' => r.push(12), b'u' => { let mut v = self.hex(); if (0xD800..0xDC00).contains(&v) && self.s.from(self.p).starts_with(b"\\u") { self.p += 2; v = 0x10000 + ((v - 0xD800) << 10) + (self.hex() & 0x3FF); } put_utf8(&mut r, v); } _ => r.push(c) }
        }
    }
    /// Tras un elemento: ¿sigue otro? (`None` = mal formado)
    fn more(&mut self, close: u8) -> Option<bool> { let c = self.sp(); self.p += 1; if c == b',' { Some(true) } else if c == close { Some(false) } else { None } }
    fn val(&mut self) -> Option<J> {
        self.d += 1; if self.d > 64 { return None; } let c = self.sp(); let lit = |w: &[u8]| self.s.from(self.p).starts_with(w);
        let j = match c {
            b'"' => J::Str(self.string()?),
            b'[' => { self.p += 1; let mut a = vec![]; if self.sp() == b']' { self.p += 1; } else { loop { a.push(self.val()?); if !self.more(b']')? { break; } } } J::Arr(a) }
            b'{' => { self.p += 1; let mut o = vec![]; if self.sp() == b'}' { self.p += 1; } else { loop { if self.sp() != b'"' { return None; } let k = self.string()?; if self.sp() != b':' { return None; } self.p += 1; o.push((k, self.val()?)); if !self.more(b'}')? { break; } } } J::Obj(o) }
            _ if lit(b"true") => { self.p += 4; J::Bool(true) } _ if lit(b"false") => { self.p += 5; J::Bool(false) } _ if lit(b"null") => { self.p += 4; J::Null }
            b'-' | b'0'..=b'9' => { let b = self.p; while self.s.at(self.p).is_ascii_digit() || b"+-.eE".contains(&self.s.at(self.p)) { self.p += 1; } J::Num(self.s[b..self.p].text().parse().ok()?) }
            _ => return None,
        };
        self.d -= 1; Some(j)
    }
}

// ---------- filtros ----------
fn glob(p: &[u8], s: &[u8]) -> bool {
    let (mut i, mut j, mut st) = (0, 0, None);
    while j < s.len() { if p.get(i) == Some(&b'*') { st = Some((i, j)); i += 1; } else if i < p.len() && p[i] == s[j] { i += 1; j += 1; } else if let Some((a, b)) = st { i = a + 1; j = b + 1; st = Some((a, j)); } else { return false; } }
    p[i..].iter().all(|&c| c == b'*')
}
fn match_at(f: &[u8], u: &[u8], mut p: usize, end: bool, depth: u32) -> bool {
    for (i, &c) in f.iter().enumerate() {
        if c == b'*' { let r = &f[i + 1..]; return (r.is_empty() && !end) || (depth < 8 && (p..=u.len()).any(|k| match_at(r, u, k, end, depth + 1))); }
        if c == b'^' { if p == u.len() { return i + 1 == f.len(); } if u[p].is_ascii_alphanumeric() || b"_-.%".contains(&u[p]) { return false; } p += 1; continue; }
        if p >= u.len() || !u[p].eq_ignore_ascii_case(&c) { return false; } p += 1;
    }
    !end || p == u.len()
}
/// Sintaxis de Adblock Plus, que es también la de `urlFilter`: `||dominio^`, `|inicio`, `fin|`, `*`.
pub fn url_match(f: &str, u: &str) -> bool {
    let (f, u) = (f.as_bytes(), u.as_bytes()); if f.is_empty() { return true; } let (f, end) = if f.len() > 1 { f.strip_suffix(b"|").map_or((f, false), |f| (f, true)) } else { (f, false) };
    if let Some(f) = f.strip_prefix(b"||") { let Some(h) = u.find(b"://", 0).map(|h| h + 3) else { return false }; let he = u[h..].iter().position(|c| b"/?#".contains(c)).map_or(u.len(), |e| h + e); return (h..he).any(|p| (p == h || u[p - 1] == b'.') && match_at(f, u, p, end, 0)); }
    if let Some(f) = f.strip_prefix(b"|") { return match_at(f, u, 0, end, 0); } (0..=u.len()).any(|p| match_at(f, u, p, end, 0))
}
/// `h` es `d` o un subdominio suyo.
pub fn under(h: &str, d: &str) -> bool { h.strip_suffix(d).is_some_and(|r| r.is_empty() || r.ends_with('.')) }
/// El dominio y todos los que lo contienen: a.b.com, b.com, com.
pub fn parents(h: &str) -> impl Iterator<Item = &str> { std::iter::successors(Some(h), |h| h.split_once('.').map(|x| x.1)) }
/// Patrones "https://*.ejemplo.com/*"
pub fn pattern(p: &str, u: &Url) -> bool {
    if p == "<all_urls>" { return u.web() || u.scheme == "file"; } let Some((sc, r)) = p.split_once("://") else { return false }; let (h, path) = r.split_at(r.find('/').unwrap_or(r.len())); let h = &h.to_ascii_lowercase()[..];
    if sc == "*" { if !u.web() { return false; } } else if sc != u.scheme { return false; }
    (h == "*" || h.strip_prefix("*.").map_or(h == u.host, |h| under(&u.host, h))) && glob(if path.is_empty() { b"/*" } else { path.as_bytes() }, u.path.as_bytes())
}

/// ¿Cabe el patrón `p` dentro de `big`? Se prueba con una dirección que cumple `p` y no se parece a nada.
pub fn within(p: &str, big: &str) -> bool { p == big || (p == "<all_urls>" && big == "*://*/*") || (p != "<all_urls>" && ["http", "https"].iter().filter(|s| p.starts_with('*') || p.starts_with(&format!("{s}://"))).all(|s| { let r = p.split_once("://").map_or("", |x| x.1); net::parse(format!("{s}://{}", r.replace('*', "zqzq")).as_bytes()).is_some_and(|u| u.web() && pattern(big, &u)) }) && (p.starts_with("*://") || p.starts_with("http://") || p.starts_with("https://"))) }

// ---------- carga ----------
/// Cuándo entra un script en la página: antes que los suyos, con el documento leído, o después.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum When { Start, End, Idle }
/// Scripts para las páginas que casen; `main`, en el mundo de la propia página en vez de en el suyo.
pub struct Script { hit: Vec<String>, not: Vec<String>, pub files: Vec<String>, pub when: When, pub main: bool }
impl Script {
    /// El que una extensión registra sobre la marcha con `scripting.registerContentScripts`.
    pub fn of(j: &J) -> Script { Script { hit: j.get("matches").texts(), not: j.get("excludeMatches").texts(), files: j.get("js").texts(), when: match j.get("runAt").str() { "document_start" => When::Start, "document_end" => When::End, _ => When::Idle }, main: j.get("world").str() == "MAIN" } }
    pub fn fits(&self, u: &Url) -> bool { fits(&self.hit, &self.not, u) }
}
/// El guion de fondo: sus archivos o su página, si son módulos, y si pide estar siempre en marcha.
#[derive(Default)] pub struct Back { pub files: Vec<String>, pub page: String, pub module: bool, pub always: bool }
#[derive(Default)]
pub struct Extension { /** carpeta */ pub id: String, /** identificador de 32 letras, el de sus direcciones */ pub host: String, pub dir: PathBuf, pub name: String, pub version: String, pub desc: String, pub on: bool, /** ya no es como cuando la persona la encendió */ pub changed: bool, pub nrules: usize, pub ncss: usize,
    pub manifest: String, pub scripts: Vec<Rc<Script>>, /** del formato antiguo del manifiesto */ pub v2: bool, pub back: Option<Back>, /** permisos, y webs a las que puede pedir cosas */ pub perms: Vec<String>, pub hosts: Vec<String>, /** archivos que puede leer una web, y cuáles webs */ open: Vec<(Vec<String>, Vec<String>)>, /** páginas suyas: la de su botón y la de opciones */ pub popup: String, pub options: String, pub lang: String, /** su botón en la barra: 0 no tiene, 1 siempre a la vista, 2 solo cuando lo pide */ pub button: u8, pub icon: String, /** permisos y webs que puede pedir más adelante, y los que la persona ya le ha dado */ pub optional: Vec<String>, pub extra: std::cell::RefCell<Vec<String>> }
impl Extension {
    pub fn has(&self, p: &str) -> bool { self.perms.iter().any(|x| x == p) || self.extra.borrow().iter().any(|x| x == p) }
    /// ¿Tiene permiso sobre esta dirección?
    pub fn may(&self, url: &str) -> bool { net::parse(url.as_bytes()).is_some_and(|u| (u.web() || u.scheme == "file") && self.hosts.iter().chain(self.extra.borrow().iter()).any(|p| pattern(p, &u))) }
    /// Webs en las que entran sus scripts.
    pub fn places(&self) -> impl Iterator<Item = &str> { self.scripts.iter().flat_map(|s| s.hit.iter().map(|h| &h[..])) }
    pub fn url(&self, path: &str) -> String { format!("{}://{}/{}", net::EXT, self.host, path.trim_start_matches('/')) }
    /// Un archivo suyo, si existe y no se sale de su carpeta.
    pub fn file(&self, path: &str) -> Option<PathBuf> { let p = net::unpct(path.split(['?', '#']).next().unwrap_or("").as_bytes()).text(); let p = p.trim_start_matches('/'); if !safe(p) { return None; } let f = self.dir.join(p); (f.is_file() && f.canonicalize().ok()?.starts_with(self.dir.canonicalize().ok()?)).then_some(f) }
    pub fn read(&self, path: &str) -> Option<Vec<u8>> { if let Some(l) = crate::wire::link() { return l.ask(crate::wire::Out::File((self.host.clone(), path.into()))); } std::fs::read(self.file(path)?).ok() }
    /// Lo que hace falta de ella dentro del proceso de una web, y al revés.
    pub fn guest(&self) -> Guest { Guest { host: self.host.clone(), id: self.id.clone(), name: self.name.clone(), manifest: self.manifest.clone(), lang: self.lang.clone(), perms: self.perms.iter().chain(self.extra.borrow().iter()).cloned().collect(), v2: self.v2 } }
    pub fn of(g: Guest) -> Extension { Extension { host: g.host, id: g.id, name: g.name, manifest: g.manifest, lang: g.lang, perms: g.perms, v2: g.v2, on: true, ..Default::default() } }
    /// Los textos del manifiesto pueden ser `__MSG_clave__`, según el idioma.
    fn local(&self, s: &str) -> String { let Some(k) = s.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) else { return s.into() }; [&crate::say::locale().replace('-', "_")[..], crate::say::code(), &self.lang].iter().filter_map(|l| json(&self.read(&format!("_locales/{l}/messages.json"))?)).find_map(|j| if let J::Obj(o) = j { o.into_iter().find(|e| e.0.eq_ignore_ascii_case(k)).map(|e| e.1.get("message").str().to_string()) } else { None }).unwrap_or(k.into()) }
}
/// Identificador estable a partir de la carpeta, con la forma de los de Chrome.
fn host_id(id: &str) -> String { [exact(id.as_bytes()), exact(format!("{id}/2").as_bytes())].iter().flat_map(|h| h.to_be_bytes()).flat_map(|b| [b >> 4, b & 15]).map(|b| (b'a' + b) as char).collect() }
struct Rule { filter: String, req: Vec<String>, no_req: Vec<String>, ini: Vec<String>, no_ini: Vec<String>, types: u8, /** 1 terceros, 2 propios */ party: u8, allow: bool, prio: i32 }
struct Css { hit: Vec<String>, not: Vec<String>, text: Vec<u8>, /** la extensión es un bloqueador */ net: bool }
#[derive(Default)]
pub struct Exts { dir: PathBuf, pub list: Vec<Rc<Extension>>, rules: Vec<Rule>, css: Vec<Css>, by_host: Map<u64, Vec<u32>>, generic: Vec<u32> }

/// En los estilos, el identificador de la propia extensión.
pub const MY_ID: &str = "__MSG_@@extension_id__";
fn safe(p: &str) -> bool { !p.is_empty() && !p.contains("..") && !p.contains(':') && !p.starts_with(['\\', '/']) }   // los manifiestos no salen de su carpeta
/// De los tamaños que haya, el menor que se ve bien en la barra o, si no, el mayor.
fn icon(j: &J) -> String { let J::Obj(l) = j else { return j.str().into() }; let mut l: Vec<(u32, &str)> = l.iter().map(|(k, v)| (k.parse().unwrap_or(0), v.str())).collect(); l.sort_unstable(); l.iter().find(|x| x.0 >= 32).or(l.last()).map_or(String::new(), |x| x.1.into()) }
fn types(j: &J) -> u8 { j.arr().iter().map(|e| match e.str() { "stylesheet" => Kind::Css as u8, "image" => Kind::Img as u8, "main_frame" => Kind::Doc as u8, "sub_frame" => Kind::Frame as u8, "script" => Kind::Script as u8, "xmlhttprequest" => Kind::Xhr as u8, "font" => Kind::Font as u8, _ => 0 }).fold(0, |a, b| a | b) }
fn key(h: &str) -> u64 { exact(h.as_bytes()) }

/// Lo que lleva dentro un .zip, o un .crx, que es lo mismo con una firma delante. `None`: está mal, va cifrado o es enorme.
pub fn unpack(b: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    use crate::pics::{crc, le16, le32, unzip}; const MOST: usize = 256 << 20;
    let from = b.len().saturating_sub(65_557); let end = from + b.get(from..)?.windows(4).rposition(|w| w == b"PK\x05\x06")?; b.get(end..end + 22 + le16(b, end + 20)?)?; let (n, size, off) = (le16(b, end + 10)?, le32(b, end + 12)?, le32(b, end + 16)?);
    let mut at = end.checked_sub(size)?; let base = at.checked_sub(off)?; let (mut o, mut left) = (vec![], MOST);
    for _ in 0..n {
        if b.get(at..at + 4)? != b"PK\x01\x02" || le16(b, at + 8)? & 1 > 0 { return None; } let (how, sum, packed, full, long) = (le16(b, at + 10)?, le32(b, at + 16)?, le32(b, at + 20)?, le32(b, at + 24)?, le16(b, at + 28)?);
        let name = String::from_utf8_lossy(b.get(at + 46..at + 46 + long)?).into_owned(); let head = base.checked_add(le32(b, at + 42)?)?; at += 46 + long + le16(b, at + 30)? + le16(b, at + 32)?;
        if name.contains(['\\', ':']) || name.split('/').any(|p| p.is_empty() || p.starts_with('.')) || name.chars().any(char::is_control) { continue; }
        if b.get(head..head + 4)? != b"PK\x03\x04" { return None; } let from = head + 30 + le16(b, head + 26)? + le16(b, head + 28)?; let d = b.get(from..from.checked_add(packed)?)?;
        let d = match how { 0 => d.to_vec(), 8 => unzip(d, "deflate-raw", left.min(full))?, _ => return None }; if d.len() != full || crc(&d) as usize != sum { return None; } left = left.checked_sub(d.len())?; o.push((name, d));
    } Some(o)
}

impl Exts {
    /// Añade la que viene en ese archivo, apagada; si ya estaba, la cambia por esta. Devuelve cómo se llama.
    pub fn add_file(&mut self, file: &str, b: &[u8]) -> Option<String> {
        let all = unpack(b)?; let root = all.iter().filter_map(|f| f.0.strip_suffix("manifest.json").filter(|r| r.is_empty() || r.ends_with('/'))).min_by_key(|r| r.len())?.to_string(); let of = |p: &str| all.iter().find(|f| f.0.strip_prefix(&root[..]) == Some(p)).and_then(|f| json(&f.1));
        let m = of("manifest.json")?; let name = m.get("name").str(); if name.is_empty() { return None; }
        let name = match name.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) { None => name.to_string(), Some(k) => match of(&format!("_locales/{}/messages.json", m.get("default_locale").str())) { Some(J::Obj(o)) => o.into_iter().find(|e| e.0.eq_ignore_ascii_case(k)).map(|e| e.1.get("message").str().to_string()), _ => None }.unwrap_or_else(|| file.rsplit_once('.').map_or(file, |f| f.0).into()) };
        let id = crate::save::tidy(&name.replace(['/', '.'], " ")); let (old, d) = (self.dir.join(&id), self.dir.join(".nueva")); let _ = std::fs::remove_dir_all(&d);
        let ok = all.iter().filter_map(|f| Some((f.0.strip_prefix(&root[..])?, &f.1))).all(|(p, b)| { let f = d.join(p); f.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(f, b).is_ok() }) && { let _ = std::fs::remove_dir_all(&old); std::fs::rename(&d, &old).is_ok() };
        if !ok { let _ = std::fs::remove_dir_all(&d); return None; } *self = Exts::load(&self.dir); self.list.iter().find(|e| e.id == id).map(|e| e.name.clone())
    }
    /// La quita, con lo que tenía guardado.
    pub fn remove(&mut self, id: &str) {
        let Some(e) = self.list.iter().find(|e| e.id == id) else { return }; let _ = std::fs::remove_dir_all(&e.dir); let kept = format!("{id}."); if let Some(d) = self.passes().parent() { for f in std::fs::read_dir(d).into_iter().flatten().flatten() { if f.file_name().to_string_lossy().starts_with(&kept) { crate::kept::write(&f.path(), None); } } } *self = Exts::load(&self.dir);
    }
    pub fn load(dir: &Path) -> Exts {
        let mut x = Exts { dir: dir.into(), ..Default::default() }; let f = x.passes(); if !f.exists() && x.dir.join("bloqueador").exists() { crate::kept::write(&f, Some(x.pass("bloqueador").as_bytes())); }   // la que viene con el navegador empieza encendida
        let ok = std::fs::read_to_string(f).unwrap_or_default(); let mut ds: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.ends_with(".nueva")).collect(); ds.sort();
        for d in ds {
            let Some(m) = std::fs::read(d.join("manifest.json")).ok() else { continue }; let Some(j) = json(&m) else { continue }; let id = d.file_name().unwrap_or_default().to_string_lossy().into_owned(); let get = |k: &str| j.get(k).str().to_string();
            let on = ok.lines().any(|l| l == x.pass(&id)); let mut e = Extension { host: host_id(&id), dir: d.clone(), id, version: get("version"), on, manifest: m.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&m).text(), lang: get("default_locale"), v2: *j.get("manifest_version") == J::Num(2.), ..Default::default() };
            e.changed = !e.on && ok.lines().any(|l| l.split_once(' ').is_some_and(|l| l.1 == e.id)); e.name = Some(e.local(&get("name"))).filter(|n| !n.is_empty()).unwrap_or(e.id.clone()); e.desc = e.local(&get("description"));
            for p in ["permissions", "host_permissions"].iter().flat_map(|k| j.get(k).texts()) { if p.contains("://") || p == "<all_urls>" { e.hosts.push(p); } else { e.perms.push(p); } }
            e.optional = ["optional_permissions", "optional_host_permissions"].iter().flat_map(|k| j.get(k).texts()).collect();
            let b = j.get("background"); if *b != J::Null { let sw = b.get("service_worker").str(); let files = if sw.is_empty() { b.get("scripts").texts() } else { vec![sw.to_string()] }; e.back = Some(Back { files, page: b.get("page").str().into(), module: b.get("type").str() == "module", always: e.v2 && !b.get("persistent").is(false) }).filter(|b| b.files.iter().chain([&b.page]).any(|f| !f.is_empty())); }
            for r in j.get("web_accessible_resources").arr() { if let J::Str(s) = r { e.open.push((vec![s.clone()], vec!["<all_urls>".into()])); } else { e.open.push((r.get("resources").texts(), r.get("matches").texts())); } }
            let any = |l: [&str; 2]| l.into_iter().find(|p| !p.is_empty()).unwrap_or("").to_string(); e.options = any([j.get("options_ui").get("page").str(), j.get("options_page").str()]);
            for (k, n) in [("page_action", 2), ("browser_action", 1), ("action", 1)] { let b = j.get(k); if *b != J::Null { e.button = n; e.popup = b.get("default_popup").str().into(); e.icon = icon(b.get("default_icon")); } } if e.icon.is_empty() { e.icon = icon(j.get("icons")); }
            for c in j.get("content_scripts").arr() {
                let (hit, not) = (c.get("matches").texts(), c.get("exclude_matches").texts()); let js = c.get("js").texts(); if !js.is_empty() { e.scripts.push(Rc::new(Script { hit: hit.clone(), not: not.clone(), files: js, when: match c.get("run_at").str() { "document_start" => When::Start, "document_end" => When::End, _ => When::Idle }, main: c.get("world").str() == "MAIN" })); } let files = c.get("css").arr(); if files.is_empty() { continue; } e.ncss += 1; if !e.on { continue; }
                x.css.push(Css { hit, not, text: files.iter().filter_map(|f| e.read(f.str())).collect::<Vec<_>>().join(&b'\n').text().replace(MY_ID, &e.host).into_bytes(), net: *j.get("declarative_net_request") != J::Null });
            }
            if e.on { for r in j.get("declarative_net_request").get("rule_resources").arr() { let p = r.get("path").str(); if safe(p) && *r.get("enabled") != J::Bool(false) { if let Some(j) = std::fs::read(d.join(p)).ok().and_then(|t| json(&t)) { e.nrules += x.add(&j); } } } }
            x.list.push(Rc::new(e));
        }
        x
    }
    fn add(&mut self, all: &J) -> usize {
        let mut n = 0;
        for r in all.arr() {
            let allow = match r.get("action").get("type").str() { "allow" | "allowAllRequests" => true, "block" => false, _ => continue }; let c = r.get("condition"); if *c.get("regexFilter") != J::Null { continue; }   // límite: regexFilter pendiente
            n += 1; let kinds = if c.get("resourceTypes").arr().is_empty() { (Kind::Css as u8 | Kind::Img as u8 | Kind::Frame as u8 | Kind::Script as u8 | Kind::Xhr as u8 | Kind::Font as u8) & !types(c.get("excludedResourceTypes")) } else { types(c.get("resourceTypes")) }; if kinds == 0 { continue; }
            let x = Rule { filter: c.get("urlFilter").str().into(), req: c.get("requestDomains").strs(), no_req: c.get("excludedRequestDomains").strs(), ini: c.get("initiatorDomains").strs(), no_ini: c.get("excludedInitiatorDomains").strs(), types: kinds, party: match c.get("domainType").str() { "thirdParty" => 1, "firstParty" => 2, _ => 0 }, allow, prio: if let J::Num(p) = r.get("priority") { *p as i32 } else { 1 } };
            let id = self.rules.len() as u32; let anchored = x.filter.strip_prefix("||").and_then(|f| { let e = f.find(['^', '/', '*', '|', ':', '?'])?; (e > 0 && f.as_bytes()[e] != b'*').then(|| f[..e].to_ascii_lowercase()) });
            if !x.req.is_empty() { for h in &x.req { self.by_host.entry(key(h)).or_default().push(id); } } else if let Some(h) = anchored { self.by_host.entry(key(&h)).or_default().push(id); } else { self.generic.push(id); }
            self.rules.push(x);
        }
        n
    }
    /// Las encendidas, con la huella que tenían entonces. Una carpeta nueva, o que alguien haya cambiado, no hace nada hasta que la persona la encienda.
    fn passes(&self) -> PathBuf { self.dir.with_file_name("datos").join("extensiones").join("encendidas.txt") }
    /// Huella de una extensión: su manifiesto y el nombre, el tamaño y la fecha de cada archivo.
    fn pass(&self, id: &str) -> String {
        let top = self.dir.join(id); let (mut all, mut todo) = (vec![], vec![top.clone()]); while let Some(d) = todo.pop() { for f in std::fs::read_dir(d).into_iter().flatten().flatten() { let Ok(m) = f.metadata() else { continue }; if m.is_dir() { if todo.len() < 10_000 { todo.push(f.path()); } } else { all.push(format!("{}|{}|{}", f.path().strip_prefix(&top).unwrap_or(&top).display(), m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs()))); } } }
        all.sort(); all.push(std::fs::read(top.join("manifest.json")).unwrap_or_default().text()); format!("{:016x} {id}", exact(all.join("\n").as_bytes()))
    }
    pub fn toggle(&mut self, id: &str) {
        let Some(e) = self.list.iter().find(|e| e.id == id) else { return }; let f = self.passes(); let mut l: Vec<String> = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| l.split_once(' ').is_none_or(|l| l.1 != id)).map(str::to_string).collect(); if !e.on { l.push(self.pass(id)); }
        crate::kept::write(&f, Some(l.join("\n").as_bytes())); *self = Exts::load(&self.dir);
    }
    pub fn blocked(&self, url: &str, u: &Url, page_host: &str, k: Kind) -> bool {
        if self.rules.is_empty() { return false; } let third = site(&u.host) != site(page_host); let inside = |v: &[String], h: &str| v.iter().any(|d| under(h, d)); let (mut best, mut block) = (0, false);
        for &i in parents(&u.host).filter_map(|h| self.by_host.get(&key(h))).flatten().chain(&self.generic) {
            let r = &self.rules[i as usize]; if r.types & k as u8 == 0 || (r.party == 1 && !third) || (r.party == 2 && third) || r.prio < best || (r.prio == best && !r.allow && !block && best > 0) { continue; }
            if (!r.req.is_empty() && !inside(&r.req, &u.host)) || inside(&r.no_req, &u.host) || (!r.ini.is_empty() && !inside(&r.ini, page_host)) || inside(&r.no_ini, page_host) || !url_match(&r.filter, url) { continue; } best = r.prio; block = !r.allow;
        }
        block
    }
    /// CSS para esta página; sin `blockers`, solo el de extensiones que no bloquean nada (temas, por ejemplo).
    pub fn page_css(&self, url: &str, blockers: bool) -> Vec<u8> {
        let mut o = vec![]; let Some(u) = net::parse(url.as_bytes()) else { return o };
        for c in &self.css { if (blockers || !c.net) && fits(&c.hit, &c.not, &u) { o.extend_from_slice(&c.text); o.push(b'\n'); } } o
    }
    /// Extensiones con scripts para esta página.
    pub fn page_js(&self, url: &str) -> Vec<(Rc<Extension>, Vec<Rc<Script>>)> { let Some(u) = net::parse(url.as_bytes()) else { return vec![] }; self.list.iter().filter(|e| e.on).map(|e| (e.clone(), e.scripts.iter().filter(|s| s.fits(&u)).cloned().collect::<Vec<_>>())).filter(|e| !e.1.is_empty()).collect() }
    /// Extensión encendida a la que pertenece una dirección `chrome-extension:`.
    pub fn owner(&self, url: &str) -> Option<&Rc<Extension>> { let u = net::parse(url.as_bytes()).filter(|u| u.scheme == net::EXT)?; self.list.iter().find(|e| e.on && e.host == u.host) }
    /// Archivo de una extensión que se puede dar a `page`: todos a la propia extensión y, a las webs, solo los que declara.
    pub fn lend(&self, url: &str, page: &str) -> Option<PathBuf> {
        if !url.starts_with(net::EXT) { return None; }
        let e = self.owner(url)?; let path = net::parse(url.as_bytes())?.path; let own = self.owner(page).is_some_and(|o| o.host == e.host); let p = net::parse(page.as_bytes());
        let name = path.split('?').next().unwrap_or(""); if own || p.is_some_and(|u| e.open.iter().any(|(r, m)| m.iter().any(|m| pattern(m, &u)) && r.iter().any(|r| glob(format!("/{}", r.trim_start_matches('/')).as_bytes(), name.as_bytes())))) { e.file(&path) } else { None }
    }
}
/// ¿Está la dirección en la lista de patrones y no en la de excepciones? Nunca lo están las páginas del navegador ni las de otras extensiones.
fn fits(hit: &[String], not: &[String], u: &Url) -> bool { (u.web() || u.scheme == "file") && hit.iter().any(|p| pattern(p, u)) && !not.iter().any(|p| pattern(p, u)) }

#[cfg(test)] #[test] fn permisos_dentro_de_permisos() {
    for (p, big, want) in [("https://a.uno.com/*", "https://*.uno.com/*", true), ("https://uno.com/*", "*://*.uno.com/*", true), ("*://uno.com/*", "https://uno.com/*", false), ("https://*.uno.com/*", "https://a.uno.com/*", false), ("https://*/*", "https://*.uno.com/*", false), ("https://*/*", "<all_urls>", true), ("<all_urls>", "*://*/*", true), ("<all_urls>", "https://*/*", false), ("https://uno.com@dos.com/*", "https://uno.com/*", false), ("https://uno.com.dos.com/*", "https://*.uno.com/*", false), ("https://uno.com/a/*", "https://uno.com/*", true), ("https://uno.com/*", "https://uno.com/a/*", false), ("file:///*", "<all_urls>", false), ("tabs", "tabs", true), ("tabs", "<all_urls>", false), ("nada://uno.com/*", "*://*/*", false)] { assert_eq!(within(p, big), want, "{p} en {big}"); }
}

/// Extensiones desde su archivo: un .crx con su carpeta dentro y rutas que intentan salirse, y su versión nueva en un .zip.
#[cfg(test)] #[test] fn de_un_archivo() {
    let (one, two): (&[u8], &[u8]) = (b"Cr24\x03\x00\x00\x00\x04\x00\x00\x00abcdPK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x00\x00\x00\x00\x02\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x00uno-1.2/\x03\x00PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x1a\xf7@\xfaZ\x00\x00\x00i\x00\x00\x00\x15\x00\x00\x00uno-1.2/manifest.json=\xca;\x0a\x800\x10\x05\xc0\xbb\xbc:\x08j\x97\x0bXYY\x8a,\x8bn$\x90\x8fd\xa3\x8dxw\xb1\xb1\x9e\xb9\x119y'Z\xe9\x92\xa2>'\xd8\xde q\x14X\x10\x8d\xd3@\x89\x08\x06?\xa3m:\x18l\xe2\xf8\x0c\x95B^9|Y\x14\x06\x87\x94\xe8\xf5\x8b\x0a;Ck.\xbc\x0b\x96\xe7\x05PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x90\x8dU6#\x00\x00\x00!\x00\x00\x00!\x00\x00\x00uno-1.2/_locales/es/messages.json\xabV\xf2S\xb2\xaaV\xcaM-.NLOU\xb2R\x0a\xcd\xcbW\xd0W8\xbc11/\xe5\xf0.\xa5\xdaZ\x00PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\xf4\xf6\xac\x87\x05\x00\x00\x00\x03\x00\x00\x00\x17\x00\x00\x00uno-1.2/../../fuera.txt\xcbM\xcc\x01\x00PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5czU\xf5\xa7\x06\x00\x00\x00&\x00\x00\x00\x0f\x00\x00\x00uno-1.2/js/a.jsKL$\x06\x00\x00PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x1f(\xaag\x04\x00\x00\x00\x02\x00\x00\x00\x0e\x00\x00\x00uno-1.2/.git/x\xcb\xcb\x07\x00PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x1f(\xaag\x04\x00\x00\x00\x02\x00\x00\x00\x09\x00\x00\x00otra/b.js\xcb\xcb\x07\x00PK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x00\x00\x00\x00\x02\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\x00\x00\x00\x00uno-1.2/PK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x1a\xf7@\xfaZ\x00\x00\x00i\x00\x00\x00\x15\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01(\x00\x00\x00uno-1.2/manifest.jsonPK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x90\x8dU6#\x00\x00\x00!\x00\x00\x00!\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\xb5\x00\x00\x00uno-1.2/_locales/es/messages.jsonPK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\xf4\xf6\xac\x87\x05\x00\x00\x00\x03\x00\x00\x00\x17\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\x17\x01\x00\x00uno-1.2/../../fuera.txtPK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5czU\xf5\xa7\x06\x00\x00\x00&\x00\x00\x00\x0f\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01Q\x01\x00\x00uno-1.2/js/a.jsPK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x1f(\xaag\x04\x00\x00\x00\x02\x00\x00\x00\x0e\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\x84\x01\x00\x00uno-1.2/.git/xPK\x01\x02\x14\x00\x14\x00\x00\x00\x08\x00\x00\x00!\x5c\x1f(\xaag\x04\x00\x00\x00\x02\x00\x00\x00\x09\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\xb4\x01\x00\x00otra/b.jsPK\x05\x06\x00\x00\x00\x00\x07\x00\x07\x00\xbd\x01\x00\x00\xdf\x01\x00\x00\x00\x00", b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00!\x5c\xbf\xf3\xfe\xd1;\x00\x00\x00;\x00\x00\x00\x0d\x00\x00\x00manifest.json{\x22manifest_version\x22:3,\x22name\x22:\x22Uno / \xc3\xb1and\xc3\xba\x22,\x22version\x22:\x222\x22}PK\x01\x02\x14\x00\x14\x00\x00\x00\x00\x00\x00\x00!\x5c\xbf\xf3\xfe\xd1;\x00\x00\x00;\x00\x00\x00\x0d\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\x00\x00\x00\x00manifest.jsonPK\x05\x06\x00\x00\x00\x00\x01\x00\x01\x00;\x00\x00\x00f\x00\x00\x00\x00\x00");
    let d = crate::tests::dir("de_archivo"); let _ = std::fs::remove_dir_all(d.join("datos/extensiones")); let l = d.join("extensiones"); let _ = std::fs::remove_dir_all(&l); let mut x = Exts::load(&l); assert_eq!(x.add_file("uno-1.2.crx", one).as_deref(), Some("Uno / ñandú"));
    let e = &x.list[0]; let id = e.id.clone(); assert!(x.list.len() == 1 && !e.on && e.version == "1.2" && e.file("js/a.js").is_some() && e.file(".git/x").is_none() && e.file("b.js").is_none()); assert!(!d.join("fuera.txt").exists() && !l.join("fuera.txt").exists() && e.dir.parent() == Some(&l)); x.toggle(&id); assert!(x.list[0].on);
    let kept = d.join("datos/extensiones").join(format!("{id}.sync.json")); std::fs::write(&kept, "{}").unwrap(); assert!(x.add_file("otro nombre.zip", two).is_some()); let e = &x.list[0]; assert!(x.list.len() == 1 && e.id == id && e.version == "2" && !e.on && e.changed && e.file("js/a.js").is_none() && kept.exists());   // la nueva no hereda el permiso de la vieja
    for b in [one, two] { for i in 0..b.len() { assert!(unpack(&b[..i]).is_none(), "{i}"); let mut c = b.to_vec(); c[i] ^= 0x55; let _ = unpack(&c); } } assert!(x.add_file("x.zip", b"PK").is_none() && x.list.len() == 1); x.remove(&id); assert!(x.list.is_empty() && !kept.exists() && std::fs::read_dir(&l).unwrap().count() == 0);
}
