//! Los textos del navegador en el idioma de la persona. En el código están en español, y `datos/idiomas.txt` tiene cómo se dice cada uno en los demás: una línea por texto, con una columna por idioma en el orden de `ALL`.
//! En esa tabla `{}` es lo que cambia, y va tal cual; `{!}` en la traducción, lo mismo pero traducido también.
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Código, cómo se llama a sí mismo y cómo se le dice a las webs.
pub const ALL: [(&str, &str, &str); 11] = [("es", "Español", "es-ES"), ("en", "English", "en-US"), ("fr", "Français", "fr-FR"), ("de", "Deutsch", "de-DE"), ("it", "Italiano", "it-IT"), ("pt", "Português (Brasil)", "pt-BR"), ("ru", "Русский", "ru-RU"), ("ja", "日本語", "ja-JP"), ("ko", "한국어", "ko-KR"), ("zh", "简体中文", "zh-CN"), ("zh-TW", "繁體中文", "zh-TW")];
#[cfg(not(test))] static NOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)] thread_local! { static NOW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; pub static MISS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) }; }
#[cfg(not(test))] fn now() -> usize { NOW.load(std::sync::atomic::Ordering::Relaxed) }
#[cfg(test)] fn now() -> usize { NOW.get() }
/// Se pone una vez, al arrancar. Lo que no es un código de los de arriba no cambia nada.
pub fn set(code: &str) { if let Some(k) = ALL.iter().position(|l| l.0 == code) { #[cfg(not(test))] NOW.store(k, std::sync::atomic::Ordering::Relaxed); #[cfg(test)] NOW.set(k); } }
pub fn code() -> &'static str { ALL[now()].0 }
/// `es-ES`: el de los números, las fechas y `navigator.language`.
pub fn locale() -> &'static str { ALL[now()].2 }
/// `Accept-Language`.
pub fn wanted() -> String { let l = locale(); let s = l.split('-').next().unwrap_or(l); if s == "en" { format!("{l},en;q=0.9") } else { format!("{l},{s};q=0.9,en;q=0.7") } }
/// De cómo lo escriben los demás sistemas: `es_ES.UTF-8`, `zh-Hant-TW`…
#[cfg(not(windows))] pub fn of_name(s: &str) -> &'static str { let s = s.to_ascii_lowercase().replace('_', "-"); if s.starts_with("zh") { return if ["hant", "-tw", "-hk", "-mo"].iter().any(|x| s.contains(x)) { "zh-TW" } else { "zh" }; } ALL.iter().map(|l| l.0).find(|c| s.get(..2) == Some(c)).unwrap_or("en") }
/// El que corresponde al que tiene puesto Windows (`GetUserDefaultUILanguage`).
pub fn of_windows(id: u16) -> &'static str { match id & 0x3FF { 0x0A | 0x03 | 0x56 | 0x2D => "es", 0x0C => "fr", 0x07 => "de", 0x10 => "it", 0x16 => "pt", 0x19 => "ru", 0x11 => "ja", 0x12 => "ko", 0x04 => if matches!(id, 0x0404 | 0x0C04 | 0x1404 | 0x7C04) { "zh-TW" } else { "zh" }, _ => "en" } }
/// ¿Los decimales van con punto?
fn dot() -> bool { matches!(code(), "en" | "ja" | "ko" | "zh" | "zh-TW") }
/// Un número con decimales, como se escribe en ese idioma.
pub fn num(s: String) -> String { if dot() { s } else { s.replace('.', ",") } }
/// El año delante, con qué se separa.
fn order() -> (bool, char) { match code() { "en" | "ko" => (true, '-'), "ja" | "zh" | "zh-TW" => (true, '/'), "de" | "ru" => (false, '.'), _ => (false, '/') } }
pub fn date(y: i64, m: u32, d: u32) -> String { let (back, c) = order(); if back { format!("{y:04}{c}{m:02}{c}{d:02}") } else { format!("{d:02}{c}{m:02}{c}{y:04}") } }
pub fn month(y: i64, m: u32) -> String { let (back, c) = order(); if back { format!("{y:04}{c}{m:02}") } else { format!("{m:02}{c}{y:04}") } }

#[derive(Default)] struct Table { exact: HashMap<&'static str, &'static str>, pats: Vec<(Vec<&'static str>, &'static str)> }
static TEXT: &str = include_str!("datos/idiomas.txt");
fn table(l: usize) -> &'static Table {
    static T: [OnceLock<Table>; ALL.len()] = [const { OnceLock::new() }; ALL.len()];
    T[l].get_or_init(|| { let mut t = Table::default(); for line in TEXT.lines() { let mut c = line.split('|'); let (Some(k), Some(v)) = (c.next(), c.nth(l - 1)) else { continue }; if k.contains("{}") { t.pats.push((k.split("{}").collect(), v)); } else { t.exact.insert(k, v); } } t })
}
/// Lo que cae en cada hueco, si `s` tiene esa forma.
fn fits<'a>(k: &[&str], s: &'a str) -> Option<Vec<&'a str>> {
    let mut s = s.strip_prefix(k[0])?; let mut o = vec![]; let n = k.len();
    for (i, p) in k.iter().enumerate().skip(1) { let at = if i + 1 == n { s.len().checked_sub(p.len()).filter(|_| s.ends_with(p))? } else { s.find(p)? }; o.push(&s[..at]); s = &s[at + p.len()..]; } Some(o)
}
fn known(l: usize, s: &str) -> Option<Cow<'static, str>> {
    let t = table(l); if let Some(v) = t.exact.get(s) { return Some(Cow::Borrowed(v)); }
    // los de un menú: el texto y, tras el tabulador, su tecla
    if let Some((a, b)) = s.split_once('\t') { let b = known(l, b).unwrap_or(Cow::Owned(b.into())); return known(l, a).map(|a| Cow::Owned(format!("{a}\t{}", if ALL[l].0 == "de" { b.replace("Ctrl+", "Strg+") } else { b.into_owned() }))); }
    let (v, c) = t.pats.iter().find_map(|(k, v)| Some((*v, fits(k, s)?)))?; let mut c = c.into_iter(); let mut o = String::with_capacity(v.len() + s.len()); let mut v = v;
    while let Some(i) = v.find('{') { o += &v[..i]; let deep = v[i..].starts_with("{!}"); let x = c.next().unwrap_or(""); if deep { o += &known(l, x).unwrap_or(Cow::Owned(x.into())); } else { o += x; } v = &v[i + 2 + deep as usize..]; } Some(Cow::Owned(o + v))
}
/// El sistema en el que está. Los textos dicen Windows; en los demás, el suyo.
const HERE: &str = if cfg!(any(windows, test)) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else if cfg!(target_os = "ios") { "iOS" } else if cfg!(target_os = "android") { "Android" } else { "Linux" };
fn here(s: Cow<'_, str>) -> Cow<'_, str> { if cfg!(any(windows, test)) || !s.contains("Windows") { s } else { Cow::Owned(s.replace("Windows", HERE)) } }
/// Un texto del navegador, en el idioma de la persona. Si no está en la tabla, tal cual.
pub fn say(s: &str) -> Cow<'_, str> {
    let l = now(); if l == 0 || !s.bytes().any(|c| c.is_ascii_alphabetic() || c > 127) { return here(Cow::Borrowed(s)); }
    match known(l, s) { Some(v) => here(v), None => { #[cfg(test)] MISS.with_borrow_mut(|m| m.push(s.into())); here(Cow::Borrowed(s)) } }
}
/// Una página propia entera: cada trozo de texto entre etiquetas, y los `title` y `placeholder`. No toca lo que no es del navegador: los enlaces a webs, lo que ha escrito una página ni los dibujos.
pub fn page(h: String) -> String {
    if now() == 0 && (HERE == "Windows" || !h.contains("Windows")) { return h; } let mut o = String::with_capacity(h.len() + h.len() / 4); let (mut from, mut at) = (0, 0);   // `from`: donde empieza el trozo que se está juntando; `<b>` y `<code>` no lo cortan
    while let Some(i) = h[at..].find('<').map(|i| at + i) {
        let Some(end) = h[i..].find('>').map(|e| i + e + 1) else { break }; let tag = &h[i..end]; if matches!(tag, "<b>" | "</b>" | "<code>" | "</code>") { at = end; continue; }
        piece(&mut o, &h[from..i]); let close = if tag.starts_with("<style") { "</style>" } else if tag.starts_with("<pre") { "</pre>" } else if tag.starts_with("<svg") { "</svg>" } else if tag.starts_with("<a href=\"http") { "</a>" } else { "" };
        let end = if close.is_empty() { end } else { h[end..].find(close).map_or(h.len(), |e| end + e + close.len()) }; if close.is_empty() { attrs(&mut o, tag); } else { o += &h[i..end]; } (from, at) = (end, end);
    }
    piece(&mut o, &h[from..]); o
}
fn piece(o: &mut String, s: &str) {
    let t = s.trim(); if t.is_empty() { *o += s; return; } let (a, b) = (s.len() - s.trim_start().len(), s.trim_end().len()); *o += &s[..a];
    if t.contains('<') && now() > 0 && known(now(), t).is_none() { let mut r = t; while let Some(i) = r.find('<') { let e = r[i..].find('>').map_or(r.len(), |e| i + e + 1); piece(o, &r[..i]); *o += &r[i..e]; r = &r[e..]; } piece(o, r); } else { *o += &say(t); } *o += &s[b..];
}
fn attrs(o: &mut String, tag: &str) {
    let mut r = tag; while let Some((i, n)) = [" title=\"", " placeholder=\""].iter().filter_map(|k| Some((r.find(k)?, k.len()))).min() { let Some(e) = r[i + n..].find('"').map(|e| i + n + e) else { break }; *o += &r[..i + n]; *o += &say(&r[i + n..e]); r = &r[e..]; } *o += r;
}

#[cfg(test)] mod tests {
    use super::*;
    /// Cada texto está en los once, con los mismos huecos y etiquetas y sin nada que rompa una página o una orden.
    #[test] fn la_tabla_esta_entera() {
        let mut seen = std::collections::HashSet::new();
        for (n, line) in TEXT.lines().enumerate() {
            let c: Vec<&str> = line.split('|').collect(); assert_eq!(c.len(), ALL.len(), "línea {}: {line}", n + 1); assert!(seen.insert(c[0]), "repetido: {}", c[0]); let shape = |s: &str| (s.matches("{}").count() + s.matches("{!}").count(), s.matches('{').count(), s.matches("<b>").count(), s.matches("</b>").count(), s.matches("<code>").count(), s.matches('<').count());
            for t in &c { assert!(!t.trim().is_empty() && t.trim() == *t && !t.contains(['"', '&', '\t']), "línea {}: {t}", n + 1); assert_eq!(shape(t), shape(c[0]), "línea {}: {t}", n + 1); }
        }
    }
    #[test] fn se_traduce_lo_nuestro_y_nada_mas() {
        assert_eq!(say("Abrir"), "Abrir"); set("en"); assert_eq!((code(), locale(), &wanted()[..]), ("en", "en-US", "en-US,en;q=0.9"));
        assert_eq!((&say("Abrir")[..], &say("Ventana privada\tCtrl+Mayús+N")[..], &say("Es demasiado largo: como mucho, 1 letra (ahora tiene 3).")[..]), ("Open", "Private window\tCtrl+Shift+N", "Too long: at most 1 letter (it has 3 now)."));
        assert_eq!(page("<title>Historial</title><style>a{x:Abrir}</style><a href=\"http://a.b/\"><b>Abrir</b></a><input placeholder=\"Buscar en la web\" value=\"Abrir\"><p> Abrir </p><pre>Abrir</pre>".into()), "<title>History</title><style>a{x:Abrir}</style><a href=\"http://a.b/\"><b>Abrir</b></a><input placeholder=\"Search the web\" value=\"Abrir\"><p> Open </p><pre>Abrir</pre>");
        set("de"); assert_eq!(say("Imprimir\tCtrl+P"), "Drucken\tStrg+P"); assert_eq!((date(2026, 1, 5), num("1.5".into())), ("05.01.2026".into(), "1,5".into())); set("ja"); assert_eq!((date(2026, 1, 5), num("1.5".into())), ("2026/01/05".into(), "1.5".into())); set("../x"); assert_eq!(code(), "ja"); set("es");
        assert_eq!([0x0C0A, 0x0409, 0x0404, 0x0804, 0x0416, 0x0403, 0x041D].map(of_windows), ["es", "en", "zh-TW", "zh", "pt", "es", "en"]);
    }
}
