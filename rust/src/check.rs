//! Qué le falta a cada campo de un formulario para poder enviarse, y cómo se le dice a la persona.
use crate::dial::{num, off};
use crate::html::*;
use crate::js::dom::form;
use crate::js::num::to_str;
use crate::page::Page;
use crate::util::*;
use crate::{a, is, sw};

/// Cada falta, en el mismo orden que `flaw` en `pagina.js`.
pub const MISSING: u32 = 1; pub const TYPE: u32 = 2; pub const PATTERN: u32 = 4; pub const LONG: u32 = 8; pub const SHORT: u32 = 16; pub const UNDER: u32 = 32; pub const OVER: u32 = 64; pub const STEP: u32 = 128; pub const BAD: u32 = 256; pub const CUSTOM: u32 = 512;
fn kind(d: &Dom, n: Id) -> Atom { atom(d.attr(n, a!("type"))) }
/// Los que no se escriben a mano sino que se eligen: su valor siempre tiene esa forma y se compara como texto.
fn dated(ty: Atom) -> bool { crate::dates::kind(ty).is_some() }
/// ¿Se le mira algo a este elemento?
pub fn counts(d: &Dom, n: Id) -> bool {
    let k = kind(d, n); let free = !d.has(n, a!("readonly")); (sw!(d.n[n].tag; "input" => !is!(k, "hidden" | "button" | "reset") && (free || is!(k, "checkbox" | "radio" | "file" | "color" | "range")), "textarea" => free, "select" => true, "button" => !is!(k, "button" | "reset"), _ => false)) && !off(d, n) && !d.up(n).any(|p| is!(d.n[p].tag, "datalist"))
}
pub fn flaws(p: &mut Page, n: Id) -> u32 {
    if !counts(&p.dom, n) { return 0; } let own = if p.scold.contains_key(&n) { CUSTOM } else { 0 }; let c = p.ctl(n); let (v, on) = (c.value.clone(), c.checked); let hand = p.by_hand(n); let d = &p.dom; let need = d.has(n, a!("required")); let miss = |b: bool| if b { MISSING } else { 0 }; let ty = kind(d, n);
    own | sw!(d.n[n].tag; "select" => miss(need && crate::page::chosen(d, p.ctls.get(&n), n).first().is_none_or(|&o| d.attr_opt(o, a!("value")).map_or_else(|| d.text_of(o).trim_ascii().is_empty(), |v| v.is_empty()))), "button" => 0, "textarea" => miss(need && v.is_empty()) | length(d, n, &v, hand), _ => sw!(ty; "submit" | "image" | "range" | "color" => 0, "checkbox" => miss(need && !on), "file" => miss(need && v.is_empty()),
        "radio" => { let (nm, f) = (d.attr(n, a!("name")).to_vec(), form(d, n)); let l: Vec<Id> = if nm.is_empty() { vec![n] } else { d.all(d.tree(n)).filter(|&k| is!(d.n[k].tag, "input") && ieq(d.attr(k, a!("type")), b"radio") && d.attr(k, a!("name")) == nm && form(d, k) == f).collect() }; let need = l.iter().any(|&k| d.has(k, a!("required"))); miss(need && !l.iter().any(|k| p.ctls.get(k).map_or(d.has(*k, a!("checked")), |c| c.checked))) },
        _ => {
            if v.is_empty() { return own | miss(need); } let at = |k: Atom| d.attr(n, k); let mut o = length(d, n, &v, hand); let many = is!(ty, "email") && d.has(n, a!("multiple")); let l: Vec<&str> = if many { v.split(',').map(str::trim).collect() } else { vec![v.trim()] };
            if is!(ty, "email") && !l.iter().all(|s| mail(s)) || is!(ty, "url") && !crate::app::web(l[0]) && l[0].split_once(':').is_none_or(|(s, r)| s.is_empty() || r.is_empty() || !s.bytes().all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)) || ieq(s.as_bytes(), b"http") || ieq(s.as_bytes(), b"https")) { o |= TYPE; }
            if is!(ty, "number") { let Some(x) = num(v.trim().as_bytes()) else { return o | own | BAD }; let (lo, hi) = (num(at(a!("min"))), num(at(a!("max")))); if lo.is_some_and(|m| x < m) { o |= UNDER; } if hi.is_some_and(|m| x > m) { o |= OVER; } if near(d, n, x).is_some() { o |= STEP; } }
            else if dated(ty) { let v = v.as_bytes(); let (lo, hi) = (at(a!("min")), at(a!("max"))); if !lo.is_empty() && v < lo { o |= UNDER; } if !hi.is_empty() && v > hi { o |= OVER; } }
            else if let Some(k) = d.attr_opt(n, a!("pattern")).filter(|k| !k.is_empty()) { let k = k.text(); if !l.iter().all(|s| crate::js::regexp::whole(&k, s)) { o |= PATTERN; } } o
        }))
}
/// Los límites de largo solo cuentan para lo que ha escrito la persona.
fn length(d: &Dom, n: Id, v: &str, hand: bool) -> u32 { if !hand || v.is_empty() { return 0; } let q = v.encode_utf16().count(); let lim = |k: Atom| std::str::from_utf8(d.attr(n, k)).ok().and_then(|s| s.trim().parse::<usize>().ok()); (if lim(a!("maxlength")).is_some_and(|m| q > m) { LONG } else { 0 }) | if lim(a!("minlength")).is_some_and(|m| q < m) { SHORT } else { 0 } }
/// Los dos valores permitidos entre los que cae este número (nada: está permitido).
fn near(d: &Dom, n: Id, x: f64) -> Option<(f64, f64)> {
    let at = |k: Atom| num(d.attr(n, k)); let s = d.attr(n, a!("step")); if ieq(s, b"any") { return None; } let q = num(s).filter(|&q| q > 0.).unwrap_or(1.); let base = at(a!("min")).or(at(a!("value"))).unwrap_or(0.); let k = (x - base) / q; if (k - k.round()).abs() <= 1e-9 * k.abs().max(1.) { return None; }
    let tidy = |v: f64| (v * 1e9).round() / 1e9; Some((tidy(base + k.floor() * q), tidy(base + k.ceil() * q)))
}
/// ¿Tiene forma de dirección de correo?
fn mail(s: &str) -> bool { let Some((who, at)) = s.split_once('@') else { return false }; !who.is_empty() && who.bytes().all(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&c)) && at.split('.').all(|l| !l.is_empty() && l.len() < 64 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')) }
/// Lo que se le dice a la persona; vacío si está bien.
pub fn why(p: &mut Page, n: Id) -> String { let s = told(p, n); if flaws(p, n) & CUSTOM != 0 { s } else { crate::say::say(&s).into() } }   // lo que ha puesto la página, tal cual
fn told(p: &mut Page, n: Id) -> String {
    let f = flaws(p, n); if f == 0 { return String::new(); } if f & CUSTOM != 0 { return p.scold.get(&n).cloned().unwrap_or_default(); } let v = p.ctl(n).value.clone(); let d = &p.dom; let ty = kind(d, n); let at = |k: Atom| d.attr(n, k).text(); let q = v.encode_utf16().count(); let lim = |k: Atom| at(k).trim().parse::<usize>().unwrap_or(0); let some = |k: usize| if k == 1 { "1 letra".to_string() } else { format!("{k} letras") };
    if f & MISSING != 0 { return (sw!(d.n[n].tag; "select" => "Elige algo de la lista.", "input" => sw!(ty; "checkbox" => "Marca esta casilla para seguir.", "radio" => "Elige una de las opciones.", "file" => "Elige un archivo.", _ => "Rellena este campo."), _ => "Rellena este campo.")).into(); }
    if f & BAD != 0 { return "Escribe un número.".into(); }
    if f & TYPE != 0 { return if is!(ty, "url") { "Escribe una dirección web completa, con https:// delante.".into() } else if v.contains('@') { "Escribe una dirección de correo completa.".into() } else { format!("A «{}» le falta una arroba (@).", v.chars().take(60).collect::<String>()) }; }
    if f & PATTERN != 0 { let t = at(a!("title")); return if t.is_empty() { "No tiene la forma que pide esta web.".into() } else { format!("No tiene la forma que pide esta web: {t}") }; }
    if f & LONG != 0 { return format!("Es demasiado largo: como mucho, {} (ahora tiene {q}).", some(lim(a!("maxlength")))); } if f & SHORT != 0 { return format!("Es demasiado corto: como mínimo, {} (ahora tiene {q}).", some(lim(a!("minlength")))); }
    if f & UNDER != 0 { let day = |k: Atom| crate::dates::kind(ty).map_or(String::new(), |t| crate::dates::show(t, &at(k))); return if dated(ty) { format!("No puede ser antes de {}.", day(a!("min"))) } else { format!("Tiene que ser {} o más.", at(a!("min"))) }; } if f & OVER != 0 { let day = |k: Atom| crate::dates::kind(ty).map_or(String::new(), |t| crate::dates::show(t, &at(k))); return if dated(ty) { format!("No puede ser después de {}.", day(a!("max"))) } else { format!("Tiene que ser {} o menos.", at(a!("max"))) }; }
    match num(v.trim().as_bytes()).and_then(|x| near(d, n, x)) { Some((a, b)) => format!("Los valores más cercanos son {} y {}.", to_str(a, 10), to_str(b, 10)), None => "No vale lo que hay escrito.".into() }
}
/// Los controles de un formulario, en orden.
pub fn of(p: &Page, f: Id) -> Vec<Id> { let d = &p.dom; d.all(d.tree(f)).filter(|&c| is!(d.n[c].tag, "input" | "textarea" | "select" | "button") && form(d, c) == f).collect() }
/// Se intenta enviar sin JavaScript: el primero que está mal, si hay alguno y la página no ha pedido que no se mire.
pub fn first(p: &mut Page, f: Id, by: Id) -> Option<Id> { if f == NONE || p.dom.has(f, a!("novalidate")) || (by != NONE && p.dom.has(by, a!("formnovalidate"))) { return None; } let l = of(p, f); for &n in &l { p.dom.used.insert(n, ()); } p.layout_dirty = true; l.into_iter().find(|&n| flaws(p, n) != 0) }
/// Apunta cuáles están mal, para `:invalid` y compañía. ¿Ha cambiado algo?
pub fn judge(p: &mut Page) -> bool {
    let l: Vec<Id> = p.dom.page().filter(|&n| is!(p.dom.n[n].tag, "input" | "textarea" | "select")).collect(); let mut bad: Map<Id, ()> = Map::default(); for n in l { if flaws(p, n) != 0 { bad.insert(n, ()); let d = &p.dom; let f = form(d, n); if f != NONE { bad.insert(f, ()); } for k in d.up(n) { if is!(d.n[k].tag, "fieldset") { bad.insert(k, ()); } } } }
    let k = (p.dom.used.len(), bad.len()); if p.dom.bad.len() == bad.len() && bad.keys().all(|n| p.dom.bad.contains_key(n)) && p.judged == k { return false; } p.judged = k; p.dom.bad = bad; true
}
