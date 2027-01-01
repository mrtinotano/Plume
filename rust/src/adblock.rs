//! Bloqueador de anuncios con listas en formato EasyList. Pensado para ocupar poco: los dominios se guardan como
//! números de 8 bytes y las reglas de cada web se quedan en el disco, con solo un índice en memoria.
use crate::ext::{parents, under, url_match};
use crate::html::{DOC, Dom};
use crate::net::{Kind, Url, parse, site};
use crate::util::*;
use crate::wire::Veil;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const LISTS: [(&str, &str); 2] = [("easylist.txt", "https://easylist.to/easylist/easylist.txt"), ("easylist-es.txt", "https://easylist-downloads.adblockplus.org/easylistspanish.txt")];
/// Las listas que lleva dentro el programa, para cuando no hay otras en la carpeta. En Windows van siempre en ella.
#[cfg(any(windows, test))] const OWN: [&[u8]; 2] = [b"", b""];
#[cfg(not(any(windows, test)))] const OWN: [&[u8]; 2] = [include_bytes!("../../listas/easylist.txt"), include_bytes!("../../listas/easylist-es.txt")];
const REQS: u16 = Kind::Css as u16 | Kind::Img as u16 | Kind::Frame as u16 | Kind::Script as u16 | Kind::Xhr as u16 | Kind::Font as u16 | Kind::Media as u16;
// Excepciones para una página entera
const DOCUMENT: u16 = 0x1000; const HIDE: u16 = 0x200; const GENERIC_HIDE: u16 = 0x400; const OTHER: u16 = 0x800;

/// Reglas de red guardadas como texto y agrupadas por una palabra que tiene que aparecer en la dirección.
#[derive(Default)]
struct Rules { text: String, by_word: Vec<(u32, Span)> }
#[derive(Default)]
pub struct Adblock {
    dir: PathBuf, own: [&'static [u8]; 2],
    /// `||dominio^` sin más condiciones, y las que solo valen para terceros.
    hosts: Vec<u64>, hosts3: Vec<u64>, block: Rules, allow: Rules, page: Rules,
    /// Clases e identificadores que se ocultan en cualquier web, selectores más complejos, y dónde están las reglas de cada dominio.
    names: Vec<Atom>, complex: String, by_host: Vec<(u32, u32)>,
    pub total: usize, pub versions: Vec<String>, off: Vec<String>, off_path: PathBuf,
}
/// Lo que hay que ocultar en una página concreta.
#[derive(Default)]
pub struct Hide { pub css: Vec<u8>, pub names: Vec<Atom> }

/// Los identificadores se guardan con los bits invertidos para distinguirlos de las clases.
pub fn id_name(id: Atom) -> Atom { !id }
fn h32(s: &[u8]) -> u32 { let h = atom(s); (h ^ h >> 32) as u32 }
fn word(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'%' }
fn words(s: &[u8]) -> impl Iterator<Item = (usize, &[u8])> { let mut p = 0; std::iter::from_fn(move || { while p < s.len() && !word(s[p]) { p += 1; } let b = p; while p < s.len() && word(s[p]) { p += 1; } (p > b).then(|| (b, &s[b..p])) }) }
/// La palabra más larga que la dirección tendrá entera; 0 si no hay ninguna fiable.
fn key(f: &str) -> u32 {
    let b = f.as_bytes(); let anchored = b.starts_with(b"|");
    words(b).filter(|&(p, w)| { let e = p + w.len(); (p > 0 && b[p - 1] != b'*' || p == 0 && anchored) && (e < b.len() && b[e] != b'*') && !matches!(w, b"http" | b"https" | b"www" | b"com") }).max_by_key(|w| w.1.len()).map_or(0, |w| h32(w.1).max(1))
}
fn split_opts(r: &str) -> (&str, &str) { match r.rfind('$') { Some(d) if d + 1 < r.len() && r[d + 1..].bytes().all(|c| c.is_ascii_alphanumeric() || b"~,=|.-_*".contains(&c)) => (&r[..d], &r[d + 1..]), _ => (r, "") } }
/// Tipos de recurso a los que se aplica una regla. `None`: opción que no entendemos, así que se ignora la regla.
fn kinds(opts: &str) -> Option<u16> {
    let (mut yes, mut no) = (0, 0);
    for o in opts.split(',').filter(|o| !o.is_empty()) {
        let (neg, o) = o.strip_prefix('~').map_or((false, o), |o| (true, o));
        let k = match o { "image" => Kind::Img as u16, "stylesheet" => Kind::Css as u16, "subdocument" => Kind::Frame as u16, "script" => Kind::Script as u16, "xmlhttprequest" => Kind::Xhr as u16, "font" => Kind::Font as u16, "media" => Kind::Media as u16, "document" => DOCUMENT, "elemhide" => HIDE, "generichide" => GENERIC_HIDE, "third-party" | "match-case" => continue, _ if o.starts_with("domain=") => continue,
            "object" | "websocket" | "webrtc" | "ping" | "other" | "popup" | "genericblock" | "specifichide" => OTHER, _ => return None };
        if neg { no |= k; } else { yes |= k; }
    }
    Some(if yes != 0 { yes } else { REQS & !no })
}
/// "a.com|~b.a.com": ¿vale para esta web?
fn for_host(list: &str, sep: char, h: &str) -> bool {
    let (mut any, mut best, mut ok) = (false, 0, false);
    for d in list.split(sep).filter(|d| !d.is_empty()) { let (neg, d) = d.strip_prefix('~').map_or((false, d), |d| (true, d)); any |= !neg; if under(h, d) && d.len() > best { best = d.len(); ok = !neg; } }
    if best > 0 { ok } else { !any }
}
/// ¿Puede aplicarse este selector en la página? Descarta, sin analizar CSS, los que nombran clases o valores que no existen (casi todos).
fn possible(s: &str, names: &Map<Atom, ()>, vals: &[&[u8]]) -> bool {
    let b = s.as_bytes(); if s.contains([',', '\\', '\'']) { return true; } let mut i = 0;
    while i < b.len() {
        match b[i] {
            b':' => return true,
            b'.' | b'#' => { let e = (i + 1..b.len()).find(|&k| !(b[k].is_ascii_alphanumeric() || b"-_".contains(&b[k]) || b[k] >= 128)).unwrap_or(b.len()); let h = exact(&b[i + 1..e]); if !names.contains_key(&if b[i] == b'#' { id_name(h) } else { h }) { return false; } i = e; }
            b'[' => {
                let Some(q) = (i..b.len()).find(|&k| b[k] == b'"' || b[k] == b']') else { return true }; if b[q] == b']' { i = q + 1; continue; } let Some(e) = b.findc(b'"', q + 1) else { return true };
                if b.at(e + 1) == b']' && !b"*$~|".contains(&b[q - 2]) { let v = &b[q + 1..e]; if !vals.get(vals.partition_point(|x| *x < v)).is_some_and(|x| x.starts_with(v)) { return false; } } i = e + 1;
            }
            _ => i += 1,
        }
    }
    true
}
impl Rules {
    fn add(&mut self, r: &str) { let s = Span { o: self.text.len() as u32, l: r.len() as u32 }; self.text += r; self.by_word.push((key(split_opts(r).0), s)); }
    fn seal(&mut self) { self.by_word.sort_unstable_by_key(|r| r.0); self.by_word.shrink_to_fit(); self.text.shrink_to_fit(); }
    /// Reglas que coinciden: tipos y texto.
    fn find(&self, url: &str, page: &str, third: bool, k: u16) -> Option<u16> {
        let mut found = 0; let ws: Vec<u32> = std::iter::once(0).chain(words(url.as_bytes()).map(|w| h32(w.1).max(1))).collect();
        for (i, w) in ws.iter().enumerate() {
            if ws[..i].contains(w) { continue; } let a = self.by_word.partition_point(|r| r.0 < *w);
            for &(_, s) in self.by_word[a..].iter().take_while(|r| r.0 == *w) {
                let (f, opts) = split_opts(&self.text[s.o as usize..(s.o + s.l) as usize]); let ks = kinds(opts).unwrap_or(0); if ks & k == 0 { continue; }
                if opts.split(',').all(|o| match o { "third-party" => third, "~third-party" => !third, _ => o.strip_prefix("domain=").is_none_or(|d| for_host(d, '|', page)) }) && url_match(f, url) { found |= ks & k; }
            }
        }
        (found != 0).then_some(found)
    }
}

impl Adblock {
    pub fn load(dir: &Path, data: &Path) -> Adblock { Self::open(dir, data, OWN) }
    pub fn open(dir: &Path, data: &Path, own: [&'static [u8]; 2]) -> Adblock {
        let off_path = data.join("bloqueador-excepciones.txt"); let off = std::fs::read_to_string(&off_path).unwrap_or_default().lines().map(str::to_string).filter(|l| !l.is_empty()).collect();
        let mut x = Adblock { dir: dir.into(), own, off_path, off, ..Default::default() };
        for (i, (name, _)) in LISTS.iter().enumerate() { match std::fs::read_to_string(dir.join(name)) { Ok(t) => x.list(&t, i as u32), Err(_) => x.list(std::str::from_utf8(own[i]).unwrap_or(""), i as u32) } }
        for v in [&mut x.hosts, &mut x.hosts3, &mut x.names] { v.sort_unstable(); v.dedup(); v.shrink_to_fit(); } x.by_host.sort_unstable(); x.by_host.shrink_to_fit(); for r in [&mut x.block, &mut x.allow, &mut x.page] { r.seal(); } x.complex.shrink_to_fit(); x
    }
    fn list(&mut self, t: &str, file: u32) {
        let mut at = 0u32;
        for line in t.split_inclusive('\n') {
            let o = at; at += line.len() as u32; let l = line.trim();
            if l.is_empty() || l.starts_with('[') { continue; } if let Some(c) = l.strip_prefix('!') { if let Some(v) = c.trim().strip_prefix("Version:") { self.versions.push(v.trim().into()); } continue; }
            if let Some(p) = l.find('#') {   // reglas de ocultación
                let (hosts, r) = l.split_at(p);
                if r.contains(['{', '}']) { continue; }   // un selector no puede traer consigo reglas de estilo
                if r.starts_with("##") || r.starts_with("#@#") {
                    if r.starts_with("##+") || r.starts_with("##^") { continue; } self.total += 1;
                    if hosts.split(',').any(|h| !h.is_empty() && !h.starts_with('~')) { for h in hosts.split(',').filter(|h| !h.starts_with('~')) { self.by_host.push((h32(h.as_bytes()), o << 1 | file)); } }
                    else if let Some(s) = r.strip_prefix("##") { if hosts.is_empty() { self.generic(s); } else { self.complex += l; self.complex.push('\n'); } }
                    continue;
                }
                if r.starts_with("#?#") || r.starts_with("#$#") || r.starts_with("#%#") { continue; }   // necesitan JavaScript
            }
            let (l, allow) = l.strip_prefix("@@").map_or((l, false), |l| (l, true)); let (f, opts) = split_opts(l); if f.len() > 1 && f.starts_with('/') && f.ends_with('/') { continue; }   // límite: expresiones regulares pendientes (son pocas)
            let Some(k) = kinds(opts) else { continue }; if allow && k & (DOCUMENT | HIDE | GENERIC_HIDE) != 0 { self.page.add(l); self.total += 1; }
            if k & REQS == 0 { continue; } self.total += 1; if allow { self.allow.add(l); continue; }
            if let Some(h) = f.strip_prefix("||").and_then(|f| f.strip_suffix('^')).filter(|h| h.bytes().all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))) { if opts.is_empty() { self.hosts.push(atom(h.as_bytes())); continue; } if opts == "third-party" { self.hosts3.push(atom(h.as_bytes())); continue; } }
            self.block.add(l);
        }
    }
    fn generic(&mut self, s: &str) {
        let simple = s.len() > 1 && s[1..].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') && !s.as_bytes()[1].is_ascii_digit();
        match s.as_bytes()[0] { b'.' if simple => self.names.push(exact(s[1..].as_bytes())), b'#' if simple => self.names.push(id_name(exact(s[1..].as_bytes()))), _ => { self.complex += "##"; self.complex += s; self.complex.push('\n'); } }
    }

    // ---------- desactivarlo en una web ----------
    pub fn is_off(&self, host: &str) -> bool { let s = site(host); self.off.iter().any(|x| x == s) }
    pub fn sites_off(&self) -> &[String] { &self.off }
    /// `keep`: que siga así la próxima vez. En una ventana privada no: quedaría escrito qué web era.
    pub fn toggle(&mut self, host: &str, keep: bool) {
        let s = site(host).to_string(); if let Some(i) = self.off.iter().position(|x| *x == s) { self.off.remove(i); } else { self.off.push(s); }
        if keep { crate::kept::write(&self.off_path, Some(self.off.join("\n").as_bytes())); }
    }

    // ---------- consultas ----------
    /// Excepciones de la página entera: (sin bloqueo, sin ocultar, sin ocultación genérica).
    fn page_flags(&self, url: &str, host: &str) -> u16 { self.page.find(url, host, false, DOCUMENT | HIDE | GENERIC_HIDE).unwrap_or(0) }
    /// ¿Hay que aplicar el bloqueador en esta página?
    pub fn active(&self, url: &str, host: &str) -> bool { !host.is_empty() && !self.is_off(host) && self.page_flags(url, host) & DOCUMENT == 0 }
    pub fn blocked(&self, url: &str, u: &Url, page: &str, k: Kind) -> bool {
        if !u.web() { return false; } let third = site(&u.host) != site(page);
        let host = parents(&u.host).any(|h| { let a = atom(h.as_bytes()); self.hosts.binary_search(&a).is_ok() || (third && self.hosts3.binary_search(&a).is_ok()) });
        (host || self.block.find(url, page, third, k as u16).is_some()) && self.allow.find(url, page, third, k as u16).is_none()
    }
    /// Las reglas de ocultación que tocan a una página, sin mirar aún qué hay en ella.
    pub fn rules(&self, url: &str) -> Veil {
        let mut r = Veil::default(); let Some(u) = parse(url.as_bytes()) else { return r }; let host = &u.host[..]; let fl = self.page_flags(url, host); if fl & HIDE != 0 { return r; } r.on = true; r.generic = fl & GENERIC_HIDE == 0; let mut lines: Vec<u32> = parents(host).flat_map(|h| { let k = h32(h.as_bytes()); let a = self.by_host.partition_point(|e| e.0 < k); self.by_host[a..].iter().take_while(move |e| e.0 == k).map(|e| e.1) }).collect(); lines.sort_unstable(); lines.dedup();
        for l in self.read(&lines) { let Some(p) = l.find('#') else { continue }; let (hs, s) = l.split_at(p); if !for_host(hs, ',', host) { continue; } if let Some(s) = s.strip_prefix("#@#") { r.not.push(s.into()); } else if let Some(s) = s.strip_prefix("##") { r.sels.push(s.into()); } } r
    }
    /// Las reglas generales (nombres y selectores), para que el proceso de una web no tenga que cargar las listas, y al revés.
    pub fn general(&self) -> (Vec<Atom>, String) { (self.names.clone(), self.complex.clone()) }
    pub fn of(names: Vec<Atom>, complex: String) -> Adblock { Adblock { names, complex, ..Default::default() } }
    /// Lo que hay que ocultar en una página de `host` con lo que tiene ahora mismo.
    pub fn hide(&self, q: &Veil, host: &str, d: &Dom) -> Hide {
        let mut r = Hide::default(); if !q.on { return r; } let (mut sels, not) = (q.sels.clone(), &q.not);
        if q.generic {
            let skip: Vec<Atom> = not.iter().filter(|s| s.len() > 1).map(|s| { let h = exact(&s.as_bytes()[1..]); if s.starts_with('#') { id_name(h) } else { h } }).collect(); let mut seen: Map<Atom, ()> = Map::default();
            for n in d.all(DOC) { let id = d.n[n].id; for c in d.classes(n).iter().copied().chain((id != 0).then(|| id_name(id))) { if seen.insert(c, ()).is_none() && self.names.binary_search(&c).is_ok() && !skip.contains(&c) { r.names.push(c); } } }
            let mut vals: Vec<&[u8]> = d.values().collect(); vals.sort_unstable();
            for l in self.complex.lines() { let Some((hs, s)) = l.split_once("##") else { continue }; if possible(s, &seen, &vals) && (hs.is_empty() || for_host(hs, ',', host)) && !not.iter().any(|x| x == s) { sels.push(s.into()); } }
        }
        for s in sels { if !not.contains(&s) { r.css.extend_from_slice(s.as_bytes()); r.css.extend_from_slice(b"{display:none!important}\n"); } } r
    }
    /// Lee del disco las líneas que empiezan en esas posiciones (el último bit dice de qué lista son).
    fn read(&self, at: &[u32]) -> Vec<String> {
        let mut o = vec![];
        for (i, (name, _)) in LISTS.iter().enumerate() {
            let mut it = at.iter().filter(|&&a| (a & 1) as usize == i).peekable(); if it.peek().is_none() { continue; } let mut f = File::open(self.dir.join(name)).ok().map(|f| BufReader::with_capacity(1024, f));
            for a in it { let mut l = vec![]; let Some(f) = &mut f else { if let Some(l) = self.own[i].get((a >> 1) as usize..) { o.push(l.split(|&c| c == b'\n').next().unwrap_or(b"").trim_ascii().text()); } continue }; if f.seek(SeekFrom::Start((a >> 1) as u64)).is_ok() && f.read_until(b'\n', &mut l).is_ok() { o.push(l.trim_ascii().text()); } }
        }
        o
    }
    /// Guarda una lista recién descargada; false si no parece una lista.
    pub fn save(&self, i: usize, body: &[u8]) -> bool {
        let old = std::fs::metadata(self.dir.join(LISTS[i].0)).map_or(self.own[i].len(), |m| m.len() as usize); if !body.starts_with(b"[Adblock Plus") || body.len() < old / 2 || std::str::from_utf8(body).is_err() { return false; }
        crate::kept::write(&self.dir.join(LISTS[i].0), Some(body))
    }
    pub fn bytes(&self) -> usize { (self.hosts.len() + self.hosts3.len() + self.names.len() + self.by_host.len()) * 8 + self.complex.len() + [&self.block, &self.allow, &self.page].iter().map(|r| r.text.len() + r.by_word.len() * 12).sum::<usize>() }
}
