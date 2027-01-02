//! Leer y escribir documentos de XML.
use crate::html::{CDATA, COMMENT, DOCTYPE, Dom, FRAG, HTML_NS, Name, PI, RAN, XML_NS, XMLNS_NS};
use crate::util::*;
use crate::{a, is};
use std::collections::HashMap;

fn starts(c: char) -> bool { matches!(c, ':' | '_' | 'A'..='Z' | 'a'..='z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}' | '\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}') }
fn goes(c: char) -> bool { starts(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}' | '\u{2040}') }
/// ¿Vale como nombre?
pub fn name(s: &str) -> bool { let mut i = s.chars(); i.next().is_some_and(starts) && i.all(goes) }
fn fine(c: char) -> bool { matches!(c, '\t' | '\n' | '\r' | ' '..='\u{FFFD}' | '\u{10000}'..) }
fn blank(s: &str) -> bool { s.bytes().all(ws) }

// ---------- leer ----------
/// Dónde se ha torcido y por qué.
type P<T = ()> = Result<T, (usize, String)>;
fn no<T>(at: usize, why: &str) -> P<T> { Err((at, why.into())) }
/// `open`: dónde se mete lo de dentro de cada elemento abierto, cómo se llama y cuántos espacios de nombres había antes. `signs`: valen los signos con nombre de HTML. `spent`: cuánto han crecido los textos con nombre.
struct Reader<'a> { d: &'a mut Dom, doc: Id, open: Vec<(Id, String, usize)>, ns: Vec<(String, Option<String>)>, own: HashMap<String, String>, signs: bool, spent: usize, ran: bool, root: bool, typed: bool }
/// Los doctypes que traen los signos con nombre de HTML.
const WITH_SIGNS: &[&str] = &["-//W3C//DTD XHTML 1.0 Transitional//EN", "-//W3C//DTD XHTML 1.1//EN", "-//W3C//DTD XHTML 1.0 Strict//EN", "-//W3C//DTD XHTML 1.0 Frameset//EN", "-//W3C//DTD XHTML Basic 1.0//EN", "-//W3C//DTD XHTML 1.1 plus MathML 2.0//EN", "-//W3C//DTD XHTML 1.1 plus MathML 2.0 plus SVG 1.1//EN", "-//W3C//DTD MathML 2.0//EN", "-//WAPFORUM//DTD XHTML Mobile 1.0//EN", "-//WAPFORUM//DTD XHTML Mobile 1.1//EN", "-//WAPFORUM//DTD XHTML Mobile 1.2//EN"];

impl Reader<'_> {
    fn word<'s>(&self, s: &'s str, p: usize) -> P<&'s str> { let e = s[p..].find(|c| !goes(c)).map_or(s.len(), |e| p + e); if name(&s[p..e]) { Ok(&s[p..e]) } else { no(p, "Falta un nombre.") } }
    fn skip(&self, s: &str, mut p: usize) -> usize { while p < s.len() && ws(s.as_bytes()[p]) { p += 1; } p }
    fn until(&self, s: &str, p: usize, end: &str) -> P<usize> { s[p..].find(end).map(|e| p + e).ok_or((p, format!("Falta «{end}»."))) }
    fn quoted<'s>(&self, s: &'s str, p: usize) -> P<(&'s str, usize)> { let q = match s.as_bytes().get(p) { Some(b'"') => "\"", Some(b'\'') => "'", _ => return no(p, "Faltan unas comillas.") }; let e = self.until(s, p + 1, q)?; Ok((&s[p + 1..e], e + 1)) }
    /// Un signo escrito con su número (`#…`).
    fn number(&self, w: &str, at: usize) -> P<char> { let n = match w.strip_prefix("#x") { Some(h) => u32::from_str_radix(h, 16), None => w[1..].parse() }; n.ok().and_then(char::from_u32).filter(|&c| fine(c)).ok_or((at, format!("«&{w};» no es ningún signo."))) }
    /// Lo que hay entre `&` y `;`, y dónde sigue.
    fn token<'s>(&self, s: &'s str, p: usize) -> P<(&'s str, usize)> { let e = self.until(s, p, ";")?; let w = &s[p + 1..e]; if w.starts_with('#') || name(w) { Ok((w, e + 1)) } else { no(p, "Un «&» suelto.") } }
    /// Lo que dice un texto con nombre: ya puesto (un signo), o para leerlo (`true`).
    fn named(&mut self, w: &str, at: usize) -> P<(String, bool)> {
        let one = match w { "lt" => "<", "gt" => ">", "amp" => "&", "apos" => "'", "quot" => "\"", _ => "" }; if !one.is_empty() { return Ok((one.into(), false)); } if w.starts_with('#') { return Ok((self.number(w, at)?.into(), false)); }
        if let Some(v) = self.own.get(w) { self.spent += v.len() + 1; if self.spent > 1 << 20 { return no(at, "Los textos con nombre crecen demasiado."); } return Ok((v.clone(), true)); }
        if self.signs && let Some(v) = crate::html::sign(w.as_bytes()) { return Ok((v.0.split(' ').filter_map(|c| char::from_u32(u32::from_str_radix(c, 16).ok()?)).collect(), false)); } no(at, &format!("No se sabe qué es «&{w};»."))
    }
    /// El valor de un atributo.
    fn value(&mut self, s: &str, at: usize, deep: u32, o: &mut String) -> P {
        if deep > 20 { return no(at, "Un texto con nombre se contiene a sí mismo."); } let mut p = 0; while let Some(i) = s[p..].find(['&', '<', '\t', '\n', '\r']) { o.push_str(&s[p..p + i]); p += i; match s.as_bytes()[p] { b'<' => return no(at + p, "No puede haber un «<» en un atributo."), b'&' => { let (w, e) = self.token(s, p).map_err(|x| (at + x.0, x.1))?; let (v, read) = self.named(w, at + p)?; if read { self.value(&v, at, deep + 1, o)?; } else { o.push_str(&v); } p = e; } _ => { o.push(' '); p += 1; } } } o.push_str(&s[p..]); Ok(())
    }
    fn space(&self, prefix: &str) -> Option<&Option<String>> { self.ns.iter().rev().find(|x| x.0 == prefix).map(|x| &x.1) }
    fn up(&self) -> Id { self.open.last().map_or(self.doc, |x| x.0) }
    fn add(&mut self, n: Id) { let up = self.up(); self.d.insert(up, n, NONE); }
    fn text(&mut self, t: &mut String, at: usize) -> P { if t.is_empty() { return Ok(()); } if self.open.is_empty() { if !blank(t) { return no(at, if self.root { "Sobra algo al final." } else { "El documento no empieza por una etiqueta." }); } } else { let n = self.d.create_text(t.as_bytes(), 0); self.add(n); } t.clear(); Ok(()) }
    /// Lo que va dentro de un elemento, o de un texto con nombre: cada etiqueta que se abre tiene que cerrarse aquí mismo.
    fn content(&mut self, s: &str, deep: u32) -> P {
        if deep > 20 { return no(0, "Un texto con nombre se contiene a sí mismo."); } let (base, mut p, mut t) = (self.open.len(), 0, String::new()); while p < s.len() {
            let e = s[p..].find(['<', '&']).map_or(s.len(), |e| p + e); if s[p..e].contains("]]>") && !self.open.is_empty() { return no(p, "No puede haber un «]]>» suelto."); } t.push_str(&s[p..e]); let from = p; p = e; if p >= s.len() { break; }
            if s.as_bytes()[p] == b'&' { let (w, e) = self.token(s, p)?; if self.open.is_empty() { return no(p, "Aquí no puede haber texto."); } let (v, read) = self.named(w, p)?; if !read { t.push_str(&v); } else if v.contains(['<', '&']) { self.text(&mut t, from)?; self.content(&v, deep + 1).map_err(|x| (p, x.1))?; } else { t.push_str(&v); } p = e; continue; }
            self.text(&mut t, from)?; let r = &s[p..];
            if r.starts_with("<!--") { let e = self.until(s, p + 4, "--")?; if !s[e..].starts_with("-->") { return no(e, "Un comentario no puede llevar «--»."); } let n = self.d.create_text(&s.as_bytes()[p + 4..e], COMMENT); self.add(n); p = e + 3; }
            else if r.starts_with("<![CDATA[") { if self.open.is_empty() { return no(p, "Aquí no puede haber texto."); } let e = self.until(s, p + 9, "]]>")?; let n = self.d.create_text(&s.as_bytes()[p + 9..e], 0); self.d.n[n].kind = CDATA; self.add(n); p = e + 3; }
            else if r.starts_with("<?") { let w = self.word(s, p + 2)?; if w.eq_ignore_ascii_case("xml") { return no(p, "«<?xml» solo puede ir al principio de todo."); } let a = p + 2 + w.len(); let e = self.until(s, a, "?>")?; let b = self.skip(s, a).min(e); if b == a && e > a { return no(a, "Falta un espacio."); } let n = self.d.create_text(&s.as_bytes()[b..e], COMMENT); self.d.n[n].kind = PI; self.d.call(n, Name::new(None, None, w)); self.add(n); p = e + 2; }
            else if r.starts_with("<!DOCTYPE") && self.open.is_empty() && !self.root && !self.typed { p = self.doctype(s, p + 9)?; }
            else if r.starts_with("</") { let w = self.word(s, p + 2)?; if self.open.len() <= base || self.open.last().is_none_or(|x| x.1 != w) { return no(p, &format!("«</{w}>» no cierra lo que toca.")); } let e = self.skip(s, p + 2 + w.len()); if !s[e..].starts_with('>') { return no(e, "Falta «>»."); } let k = self.open.pop().unwrap().2; self.ns.truncate(k); p = e + 1; }
            else { p = self.start(s, p + 1)?; }
        } self.text(&mut t, p)?; if self.open.len() > base { return no(s.len(), &format!("Falta cerrar «<{}>».", self.open.last().unwrap().1)); } Ok(())
    }
    fn split<'s>(&self, w: &'s str, at: usize) -> P<(Option<&'s str>, &'s str)> { match w.split_once(':') { None => Ok((None, w)), Some((p, l)) if name(p) && name(l) && !l.contains(':') => Ok((Some(p), l)), _ => no(at, &format!("«{w}» no vale como nombre.")) } }
    fn start(&mut self, s: &str, at: usize) -> P<usize> {
        let w = self.word(s, at)?; if self.open.is_empty() && std::mem::replace(&mut self.root, true) { return no(at, "Solo puede haber un elemento que lo contenga todo."); } if self.open.len() > 5000 { return no(at, "Hay demasiados elementos unos dentro de otros."); } let (mut p, mut list, k) = (at + w.len(), vec![], self.ns.len());
        let shut = loop { let q = self.skip(s, p); if s[q..].starts_with("/>") { p = q + 2; break true; } if s[q..].starts_with('>') { p = q + 1; break false; } if q == p { return no(q, "Una etiqueta sin acabar."); } let a = self.word(s, q)?; let e = self.skip(s, q + a.len()); if !s[e..].starts_with('=') { return no(e, &format!("Al atributo «{a}» le falta el valor.")); } let b = self.skip(s, e + 1); let (v, e) = self.quoted(s, b)?; let mut o = String::new(); self.value(v, b + 1, 0, &mut o)?; if list.iter().any(|x: &(&str, String)| x.0 == a) { return no(q, &format!("El atributo «{a}» está repetido.")); } list.push((a, o)); p = e; };
        for (a, v) in &list { let pre = if *a == "xmlns" { "" } else if let Some(p) = a.strip_prefix("xmlns:") { if v.is_empty() || p == "xmlns" || (p == "xml") != (v == XML_NS) { return no(at, &format!("«{p}» no puede ser «{v}».")); } p } else { continue }; self.ns.push((pre.into(), (!v.is_empty()).then(|| v.clone()))); }
        let (pre, local) = self.split(w, at)?; let Some(ns) = self.space(pre.unwrap_or("")).cloned().or(pre.is_none().then_some(None)) else { return no(at, &format!("No se sabe qué es «{}».", pre.unwrap())) }; let n = self.d.element(Name::new(ns.as_deref(), pre, local)); if self.ran && is!(self.d.n[n].tag, "script") { self.d.n[n].fl |= RAN; } let mut seen = vec![];
        for (a, v) in &list { let (pre, local) = self.split(a, at)?; let ns = if *a == "xmlns" || pre == Some("xmlns") { Some(XMLNS_NS.to_string()) } else if let Some(p) = pre { match self.space(p) { Some(u) => u.clone(), None => return no(at, &format!("No se sabe qué es «{p}».")) } } else { None }; let (key, odd) = self.d.attr_key(n, &Name::new(ns.as_deref(), pre, local)); if seen.contains(&key) { return no(at, &format!("El atributo «{a}» está repetido.")); } seen.push(key); self.d.set_odd(n, key, odd, v.as_bytes()); }
        self.add(n); if shut { self.ns.truncate(k); } else { let to = if is!(self.d.n[n].tag, "template") && !self.d.foreign(n) { self.d.content(n) } else { n }; self.open.push((to, w.into(), k)); } Ok(p)
    }
    /// El doctype, con los textos con nombre que declare. Lo demás que pueda decir no se usa.
    fn doctype(&mut self, s: &str, at: usize) -> P<usize> {
        self.typed = true; let p = self.skip(s, at); let w = self.word(s, p)?; let (mut public, mut system) = (String::new(), String::new()); let mut p = self.skip(s, p + w.len()); let both = s[p..].starts_with("PUBLIC"); if both || s[p..].starts_with("SYSTEM") { let mut q = self.skip(s, p + 6); if both { let (v, e) = self.quoted(s, q)?; public = v.into(); q = self.skip(s, e); } let (v, e) = self.quoted(s, q)?; system = v.into(); p = self.skip(s, e); }
        self.signs = WITH_SIGNS.contains(&&*public); if s[p..].starts_with('[') { p += 1; loop {
            p = self.skip(s, p); let r = &s[p..]; if r.is_empty() { return no(p, "Falta «]»."); } if r.starts_with(']') { p = self.skip(s, p + 1); break; } if r.starts_with("<!--") { p = self.until(s, p + 4, "-->")? + 3; continue; } if r.starts_with("<?") { p = self.until(s, p, "?>")? + 2; continue; } if r.starts_with('%') { p = self.until(s, p, ";")? + 1; continue; } if !r.starts_with("<!") { return no(p, "El doctype está mal escrito."); }
            if r.starts_with("<!ENTITY") { let q = self.skip(s, p + 8); if !s[q..].starts_with('%') { let w = self.word(s, q)?; let q = self.skip(s, q + w.len()); if s[q..].starts_with(['"', '\'']) { let (v, e) = self.quoted(s, q)?; let (mut o, mut i) = (String::new(), 0); while let Some(k) = v[i..].find("&#") { o.push_str(&v[i..i + k]); let (w, e) = self.token(v, i + k).map_err(|x| (q, x.1))?; o.push(self.number(w, q)?); i = e; } o.push_str(&v[i..]); self.own.entry(w.into()).or_insert(o); p = e; } } }
            loop { match s[p..].find(['"', '\'', '>']).map(|i| p + i) { None => return no(p, "Falta «>»."), Some(i) if s.as_bytes()[i] == b'>' => { p = i + 1; break; } Some(i) => p = self.quoted(s, i)?.1 } }
        } } if !s[p..].starts_with('>') { return no(p, "El doctype está mal escrito."); } let n = self.d.doctype(w, &public, &system); self.add(n); Ok(p + 1)
    }
}
fn reader(d: &mut Dom, doc: Id, ran: bool) -> Reader<'_> { Reader { d, doc, open: vec![], ns: vec![("xml".into(), Some(XML_NS.into()))], own: HashMap::new(), signs: false, spent: 0, ran, root: false, typed: false } }
/// Un salto de línea es siempre uno solo, y lo que no puede estar corta ahí el texto.
fn clean(s: &str) -> (String, bool) { let s = s.replace("\r\n", "\n").replace('\r', "\n"); match s.find(|c| !fine(c)) { Some(i) => (s[..i].into(), true), None => (s, false) } }
/// Lee un documento entero dentro de `doc`, que está vacío. Si está mal escrito, se queda con lo leído hasta ahí y dice qué pasa. `ran`: sus guiones no se ejecutan.
pub fn read(d: &mut Dom, doc: Id, s: &str, ran: bool) -> Result<(), String> {
    let (s, cut) = clean(s.strip_prefix('\u{FEFF}').unwrap_or(s)); let mut r = reader(d, doc, ran); let mut p = 0; if s.starts_with("<?xml") && s[5..].starts_with(|c: char| c.is_ascii_whitespace()) { p = match s.find("?>") { Some(e) if s[5..e].trim_start().starts_with("version") => e + 2, _ => 0 }; }
    let bad = match r.content(&s[p..], 0) { Err((at, why)) => (p + at, why), Ok(()) if cut => (s.len(), "Un signo que no puede estar.".into()), Ok(()) if !r.root => (s.len(), "El documento está vacío.".into()), Ok(()) => return Ok(()) };
    let up = &s.as_bytes()[..bad.0.min(s.len())]; let line = up.iter().filter(|&&c| c == b'\n').count(); let col = up.iter().rev().take_while(|&&c| c != b'\n').count(); Err(format!("{}:{}: {}", line + 1, col + 1, bad.1))
}
/// Lee un trozo como si estuviera dentro de `ctx`, con los espacios de nombres que valen ahí.
pub fn fragment(d: &mut Dom, ctx: Id, s: &str) -> Option<Id> {
    let mut ns = vec![]; let l: Vec<Id> = d.up(ctx).filter(|&n| d.n[n].tag != 0 && !is!(d.n[n].tag, "#document" | "#document-fragment")).collect(); for n in l.into_iter().rev() { ns.push((d.odd_of(n).and_then(|k| k.prefix.as_deref()).unwrap_or("").to_string(), d.ns_of(n).map(str::to_string))); for (k, a) in d.attr_names(n) { if a.ns.as_deref() == Some(XMLNS_NS) { let v = d.attr(n, k).text(); ns.push((if a.prefix.is_some() { a.local.to_string() } else { String::new() }, (!v.is_empty()).then_some(v))); } } }
    let f = d.create(a!("#document-fragment"), FRAG); let (s, cut) = clean(s); let mut r = reader(d, f, true); r.ns.extend(ns); r.root = true; r.open.push((f, String::new(), 0)); if cut || r.content(&s, 0).is_err() { None } else { Some(f) }
}

// ---------- escribir ----------
type Names = HashMap<Option<String>, Vec<String>>;
/// `strict`: si algo no se puede escribir bien, nada.
struct Writer<'a> { d: &'a Dom, o: String, strict: bool, next: u32 }
fn safe(s: &str, attr: bool, o: &mut String) { for c in s.chars() { match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' if attr => o.push_str("&quot;"), '\t' if attr => o.push_str("&#9;"), '\n' if attr => o.push_str("&#xA;"), '\r' if attr => o.push_str("&#xD;"), c => o.push(c) } } }
fn prefer(p: Option<&str>, map: &Names, ns: &Option<String>) -> Option<String> { let l = map.get(ns)?; l.iter().find(|x| Some(x.as_str()) == p).or(l.last()).cloned() }
impl Writer<'_> {
    fn fresh(&mut self, map: &mut Names, ns: &Option<String>) -> String { let p = format!("ns{}", self.next); self.next += 1; map.entry(ns.clone()).or_default().push(p.clone()); p }
    fn attr(&mut self, name: &str, v: &str) { self.o.push(' '); self.o.push_str(name); self.o.push_str("=\""); safe(v, true, &mut self.o); self.o.push('"'); }
    fn node(&mut self, n: Id, ns: &Option<String>, map: &Names) -> Option<()> {
        let d = self.d; let x = &d.n[n]; let data = || d.data(n).text(); if x.tag == 0 { match x.kind {
            DOCTYPE => { let k = d.odd_of(n)?; let (p, s) = (k.prefix.as_deref().unwrap_or(""), k.ns.as_deref().unwrap_or("")); if self.strict && (p.contains(|c: char| !(c.is_ascii_alphanumeric() || " \r\n-'()+,./:=?;!*#@$_%".contains(c))) || (s.contains('"') && s.contains('\'')) || !s.chars().all(fine)) { return None; } self.o += "<!DOCTYPE "; self.o += &k.local; if !p.is_empty() { self.o += &format!(" PUBLIC \"{p}\""); } else if !s.is_empty() { self.o += " SYSTEM"; } if !s.is_empty() { self.o += &format!(" \"{s}\""); } self.o.push('>'); }
            PI => { let t = &d.odd_of(n)?.local; let s = data(); if self.strict && (t.contains(':') || t.eq_ignore_ascii_case("xml") || !s.chars().all(fine) || s.contains("?>")) { return None; } self.o += &format!("<?{t} {s}?>"); } CDATA => self.o += &format!("<![CDATA[{}]]>", data()),
            _ if x.fl & COMMENT != 0 => { let s = data(); if self.strict && (!s.chars().all(fine) || s.contains("--") || s.ends_with('-')) { return None; } self.o += &format!("<!--{s}-->"); } _ => { let s = data(); if self.strict && !s.chars().all(fine) { return None; } safe(&s, false, &mut self.o); }
        } return Some(()); }
        if is!(x.tag, "#document" | "#document-fragment") { if self.strict && is!(x.tag, "#document") && !d.kids(n).any(|c| d.n[c].tag != 0) { return None; } for c in d.kids(n).collect::<Vec<_>>() { self.node(c, ns, map)?; } return Some(()); }
        let name = d.odd_of(n).cloned().unwrap_or_else(|| Name::new(d.ns_of(n), None, d.local_of(n))); let (local, prefix, mine) = (&*name.local, name.prefix.as_deref(), name.ns.as_ref().map(|s| s.to_string())); if self.strict && (local.contains(':') || !self::name(local)) { return None; }
        let list = d.attr_names(n); let (mut map, mut near, mut def): (Names, HashMap<String, String>, Option<String>) = (map.clone(), HashMap::new(), None); for (k, a) in &list { if a.ns.as_deref() != Some(XMLNS_NS) { continue; } let v = d.attr(n, *k).text(); if a.prefix.is_none() { def = Some(v); continue; } if v == XML_NS { continue; } let u = (!v.is_empty()).then(|| v.clone()); let l = map.entry(u).or_default(); if l.iter().any(|p| **p == *a.local) { continue; } l.push(a.local.to_string()); near.insert(a.local.to_string(), v); }
        let (mut under, mut quiet) = (ns.clone(), false); let full; self.o.push('<'); let later = |under: &mut Option<String>| if let Some(v) = &def && v != XML_NS { *under = (!v.is_empty()).then(|| v.clone()); };
        if *ns == mine { quiet = def.is_some(); full = if mine.as_deref() == Some(XML_NS) { format!("xml:{local}") } else { local.to_string() }; self.o += &full; } else {
            let mut c = prefer(prefix, &map, &mine); if prefix == Some("xmlns") { if self.strict { return None; } c = Some("xmlns".into()); }
            if let Some(p) = c { full = format!("{p}:{local}"); later(&mut under); self.o += &full; }
            else if let Some(p) = prefix { let p = if near.contains_key(p) { self.fresh(&mut map, &mine) } else { map.entry(mine.clone()).or_default().push(p.into()); p.to_string() }; near.insert(p.clone(), mine.clone().unwrap_or_default()); full = format!("{p}:{local}"); self.o += &full; self.attr(&format!("xmlns:{p}"), mine.as_deref().unwrap_or("")); later(&mut under); }
            else if def.is_none() || def.as_deref() != Some(mine.as_deref().unwrap_or("")) { quiet = true; full = local.to_string(); under = mine.clone(); self.o += &full; self.attr("xmlns", mine.as_deref().unwrap_or("")); } else { full = local.to_string(); under = mine.clone(); self.o += &full; }
        }
        let mut seen = vec![]; for (k, a) in &list {
            let v = d.attr(n, *k).text(); let u = a.ns.as_ref().map(|s| s.to_string()); if self.strict && (seen.contains(&(&a.ns, &a.local)) || a.local.contains(':') || !self::name(&a.local) || !v.chars().all(fine) || (u.is_none() && &*a.local == "xmlns")) { return None; } seen.push((&a.ns, &a.local)); let mut c = None; if u.is_some() {
                c = prefer(a.prefix.as_deref(), &map, &u); if u.as_deref() == Some(XMLNS_NS) {
                    if v == XML_NS || (a.prefix.is_none() && quiet) || (a.prefix.is_some() && near.get(&*a.local) != Some(&v) && map.get(&(!v.is_empty()).then(|| v.clone())).is_some_and(|l| l.iter().any(|p| **p == *a.local))) { continue; } if self.strict && (v == XMLNS_NS || v.is_empty() && a.prefix.is_some()) { return None; } if a.prefix.as_deref() == Some("xmlns") { c = Some("xmlns".into()); }
                } else if c.is_none() { let p = match &a.prefix { Some(p) if near.get(&**p).is_none_or(|x| Some(x) == u.as_ref()) => { map.entry(u.clone()).or_default().push(p.to_string()); near.insert(p.to_string(), u.clone().unwrap()); p.to_string() } _ => self.fresh(&mut map, &u) }; self.attr(&format!("xmlns:{p}"), u.as_deref().unwrap_or("")); c = Some(p); }
            } self.attr(&match c { Some(p) => format!("{p}:{}", a.local), None => a.local.to_string() }, &v);
        }
        let html = mine.as_deref() == Some(HTML_NS); let inner = if html && is!(x.tag, "template") { d.inside(n) } else { None }; let kids: Vec<Id> = d.kids(inner.unwrap_or(n)).collect(); if kids.is_empty() { if !html { self.o += "/>"; return Some(()); } if is!(x.tag, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr" | "basefont" | "bgsound" | "frame" | "keygen" | "param") { self.o += " />"; return Some(()); } }
        self.o.push('>'); for c in kids { self.node(c, &under, &map)?; } self.o += "</"; self.o += &full; self.o.push('>'); Some(())
    }
}
/// Un nodo escrito en XML, con todo lo que lleva dentro. `inner`: solo lo de dentro.
// límite: por dentro va por llamadas; lo muy anidado (más de 3000) no se escribe
pub fn write(d: &Dom, n: Id, strict: bool, inner: bool) -> Option<String> {
    let mut l = vec![(n, 0u32)]; while let Some((n, k)) = l.pop() { if k > 3000 { return None; } l.extend(d.kids(n).filter(|&c| d.n[c].first != NONE).map(|c| (c, k + 1))); }
    let mut w = Writer { d, o: String::new(), strict, next: 1 }; let map: Names = [(Some(XML_NS.to_string()), vec!["xml".to_string()])].into(); if inner { for c in d.kids(n).collect::<Vec<_>>() { w.node(c, &None, &map)?; } } else { w.node(n, &None, &map)?; } Some(w.o)
}
