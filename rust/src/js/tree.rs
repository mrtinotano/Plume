//! El árbol del documento según la norma del DOM: qué nombres valen, qué se puede meter dónde, atributos con su espacio de nombres, rangos y lo seleccionado.
use super::dom::{Fns, Host, Live, Q, arg, arg_opt, bytes, dex, dm, dr, entered, find, get_attr, host, id, insert, is_frag, left, live_of, node, node_list, nodes, pg, place, put_odd, record, remove, replace_all, set_text, sibling, take, text, detach};
use super::heap::*;
use super::{A, Nf, Vm};
use crate::html::{ATTR, CDATA, COMMENT, DOCTYPE, Dom, Ends, FRAG, HTML_NS, MATH, MATH_NS, MINE, Name, ODD, OTHER, PI, PLAIN_DOC, QUIRKS, SVG, SVG_NS, Spot, Trek, XML, XML_NS, XMLNS_NS};
use crate::util::*;
use crate::{a, is, sw};
use std::sync::Arc;

// ---------- nombres ----------
fn stops(c: char) -> bool { matches!(c, '\0' | '\t' | '\n' | '\x0C' | '\r' | ' ' | '/' | '>') }
pub fn tag_ok(s: &str) -> bool { let mut i = s.chars(); match i.next() { None => false, Some(c) if c.is_ascii_alphabetic() => !i.any(stops), Some(c) => (matches!(c, ':' | '_') || c >= '\u{80}') && i.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':' | '_') || c >= '\u{80}') } }
pub fn attr_ok(s: &str) -> bool { !s.is_empty() && !s.contains(|c| stops(c) || c == '=') }
fn kind_ok(s: &str) -> bool { !s.contains(|c| c != '/' && stops(c)) }
fn bad<T>(vm: &mut Vm, s: &str) -> R<T> { dex(vm, "InvalidCharacterError", &format!("'{s}' is not a valid name.")) }
/// Un espacio de nombres que da la web: nada, o vacío, es ninguno.
fn space(vm: &mut Vm, a: A, i: usize) -> R<Option<String>> { let v = vm.a(a, i); if v.nullish() { return Ok(None); } let s = vm.text(v)?; Ok((!s.is_empty()).then_some(s)) }
/// Parte un nombre con prefijo, comprobando que valga y que su espacio de nombres sea el que toca.
pub fn split_name(vm: &mut Vm, ns: Option<&str>, q: &str, attr: bool) -> R<Name> {
    let (p, l) = match q.split_once(':') { Some((p, l)) => { if p.is_empty() || p.contains(stops) { return bad(vm, q); } (Some(p), l) } None => (None, q) }; if !(if attr { attr_ok(l) } else { tag_ok(l) }) { return bad(vm, q); } let xmlns = q == "xmlns" || p == Some("xmlns");
    if (p.is_some() && ns.is_none()) || (p == Some("xml") && ns != Some(XML_NS)) || xmlns != (ns == Some(XMLNS_NS)) { return dex(vm, "NamespaceError", &format!("'{q}' cannot be used with that namespace.")); } Ok(Name::new(ns, p, l))
}
/// Faltan argumentos.
fn need(vm: &mut Vm, a: A, n: u32) -> R<()> { if (a.n as u32) < n { return vm.te(format!("{n} argument{} required, but only {} present.", if n == 1 { "" } else { "s" }, a.n)); } Ok(()) }
fn u32_of(vm: &mut Vm, a: A, i: usize) -> R<u32> { let v = vm.a(a, i); Ok(vm.to_i32(v)? as u32) }
fn opt(vm: &mut Vm, s: Option<&str>) -> V { s.map_or(V::Null, |s| vm.new_str(s)) }

// ---------- qué es cada nodo ----------
pub fn type_of(d: &Dom, n: Id) -> u8 { let x = &d.n[n]; if x.tag == 0 { match x.kind { 0 if x.fl & COMMENT != 0 => 8, 0 => 3, k => k } } else { sw!(x.tag; "#document" => 9, "#document-fragment" => 11, _ => 1) } }
/// Lleva texto: también los comentarios, las instrucciones y los CDATA.
fn chars(d: &Dom, n: Id) -> bool { matches!(type_of(d, n), 3 | 4 | 7 | 8) }
fn is_text(d: &Dom, n: Id) -> bool { matches!(type_of(d, n), 3 | 4) }
/// Un elemento de HTML en un documento de HTML: sus nombres no distinguen mayúsculas.
fn loose(d: &Dom, n: Id) -> bool { !d.foreign(n) && (!d.strict || (d.ns_of(n) == Some(HTML_NS) && !d.is_xml(n))) }
fn node_name(vm: &mut Vm, this: V, _: A) -> R { let n = id(vm, this)?; let d = &dr!(vm); let s = match type_of(d, n) { 1 => { let s = d.full_of(n); if loose(d, n) { s.to_ascii_uppercase() } else { s } } 2 => d.odd_of(n).map_or(String::new(), Name::full), 3 => "#text".into(), 4 => "#cdata-section".into(), 7 | 10 => d.local_of(n).into(), 8 => "#comment".into(), 9 => "#document".into(), _ => "#document-fragment".into() }; Ok(vm.new_str(&s)) }
pub fn value(vm: &mut Vm, this: V, _: A) -> R { let n = id(vm, this)?; let d = &vm.d.pg.as_ref().unwrap().dom; Ok(if d.n[n].tag == 0 && d.n[n].kind != DOCTYPE { V::Str(vm.h.bstr(d.value(n))) } else { V::Null }) }
pub fn set_value(vm: &mut Vm, this: V, a: A) -> R { let n = id(vm, this)?; let v = vm.a(a, 0); let t = type_of(&dr!(vm), n); if matches!(t, 1 | 9..) { return Ok(V::Undef); } let s = if v == V::Null { String::new() } else { vm.text(v)? }; if t == 2 { put_value(vm, n, &s)?; } else { set_text(vm, n, &s)?; } Ok(V::Undef) }
/// Cambia lo que vale un atributo, esté o no puesto en un elemento.
fn put_value(vm: &mut Vm, n: Id, s: &str) -> R<()> { let (e, k) = { let x = &dr!(vm).n[n]; (x.form, x.id) }; if e != NONE { put_odd(vm, e, k, 0, Some(s)) } else { dm!(vm).set_text(n, s.as_bytes()); Ok(()) } }
fn root_kid(d: &Dom, doc: Id) -> Id { d.kids(doc).find(|&c| d.n[c].tag != 0).unwrap_or(NONE) }

// ---------- qué se puede meter dónde ----------
/// Comprueba que `n` pueda ir en `par` delante de `at`, o en su lugar.
pub fn fits(vm: &mut Vm, par: Id, n: Id, at: Id, swap: bool) -> R<()> {
    let d = &dr!(vm); let (p, t) = (type_of(d, par), type_of(d, n)); if !matches!(p, 1 | 9 | 11) { return dex(vm, "HierarchyRequestError", "This node type does not support this method."); }
    if d.within(n, par) { return dex(vm, "HierarchyRequestError", "The new child element contains the parent."); } if at != NONE && d.n[at].parent != par { return dex(vm, "NotFoundError", "The node before which the new node is to be inserted is not a child of this node."); }
    if matches!(t, 2 | 9) || (p == 9 && matches!(t, 3 | 4)) || (p != 9 && t == 10) || d.owner(n).is_some() { return dex(vm, "HierarchyRequestError", &format!("Nodes of type '{t}' may not be inserted inside nodes of type '{p}'.")); } if p != 9 { return Ok(()); }
    let ty = |c: Id| type_of(d, c); let other = |k: u8| d.kids(par).any(|c| ty(c) == k && !(swap && c == at)); let ahead = || { if at == NONE { return false; } let mut c = if swap { d.n[at].next } else { at }; while c != NONE { if ty(c) == 10 { return true; } c = d.n[c].next; } false };
    let wrong = match t {
        11 => { let k = d.kids(n).filter(|&c| ty(c) == 1).count(); k > 1 || d.kids(n).any(|c| is_text(d, c)) || (k == 1 && (other(1) || ahead())) } 1 => other(1) || ahead(),
        10 => other(10) || if at == NONE { other(1) } else { let mut c = d.n[at].prev; loop { if c == NONE { break false; } if ty(c) == 1 { break true; } c = d.n[c].prev; } }, _ => false };
    if wrong { return dex(vm, "HierarchyRequestError", "Only one element on document allowed."); } Ok(())
}
fn replace(vm: &mut Vm, par: Id, n: Id, old: Id) -> R<()> {
    fits(vm, par, n, old, true)?; let d = &dr!(vm); let (mut at, prev) = (d.n[old].next, d.n[old].prev); if at == n { at = d.n[n].next; } let mut own = take(vm, old, true); let (l, more) = place(vm, par, n, at, true)?; own.extend(more); record(vm, 0, par, &l, &[old], (prev, at), "", V::Undef); left(vm, own)?; entered(vm, par, &l)
}
/// Junta lo que da la web (nodos y textos) en un solo nodo.
fn gather(vm: &mut Vm, this: V, a: A) -> R<Id> {
    let doc = { let n = id(vm, this)?; dr!(vm).doc_of(n) }; let mut l = vec![]; for i in 0..a.n as usize { let v = vm.a(a, i); let n = match v { V::Obj(o) => if let Kind::Node(n) = *vm.h.k(o) { Some(n) } else { None }, _ => None }; l.push(match n { Some(n) => n, None => { let s = vm.text(v)?; let t = dm!(vm).create_text(s.as_bytes(), 0); dm!(vm).of_doc(t, doc); node(vm, t); t } }); }
    if let [n] = l[..] { return Ok(n); } let f = dm!(vm).create(a!("#document-fragment"), FRAG); dm!(vm).of_doc(f, doc); node(vm, f); for n in l { insert(vm, f, n, NONE)?; } Ok(f)
}
/// El primer hermano, hacia un lado, que no esté entre los argumentos.
fn beside(vm: &mut Vm, n: Id, a: A, back: bool) -> Id { let mut l = vec![]; for i in 0..a.n as usize { if let V::Obj(o) = vm.a(a, i) && let Kind::Node(n) = *vm.h.k(o) { l.push(n); } } let d = &dr!(vm); let step = |c: Id| if back { d.n[c].prev } else { d.n[c].next }; let mut c = step(n); while c != NONE && l.contains(&c) { c = step(c); } c }
fn clone(vm: &mut Vm, n: Id, deep: bool, doc: Id) -> R {
    vm.h.bytes += 200; let c = dm!(vm).clone(n, deep); if !is!(dr!(vm).n[c].tag, "#document") { dm!(vm).of_doc(c, doc); } if deep { let k = dr!(vm).every(c).count(); vm.h.bytes += k * 100; } let v = node(vm, c);
    if !vm.d.custom.is_empty() { let l: Vec<Id> = std::iter::once(c).chain(dr!(vm).every(c)).filter(|&x| vm.d.custom.contains_key(&dr!(vm).n[x].tag)).collect(); if !l.is_empty() { let l = nodes(vm, l); let h = vm.d.hooks; vm.method(h, "rise", &[l])?; } } Ok(v)
}
/// El espacio de nombres que corresponde a un prefijo desde un nodo.
fn find_ns(d: &Dom, n: Id, p: Option<&str>) -> Option<String> {
    let mut n = match type_of(d, n) { 1 => n, 2 => d.n[n].form, 9 => root_kid(d, n), 10 | 11 => NONE, _ => d.n[n].parent }; if n != NONE { match p { Some("xml") => return Some(XML_NS.into()), Some("xmlns") => return Some(XMLNS_NS.into()), _ => {} } }
    while n != NONE && d.n[n].tag != 0 && type_of(d, n) == 1 {
        let (ns, pre) = (d.ns_of(n), d.odd_of(n).and_then(|k| k.prefix.as_deref())); if ns.is_some() && pre == p { return ns.map(Into::into); }
        for (k, a) in d.attr_names(n) { if a.ns.as_deref() == Some(XMLNS_NS) && match p { Some(p) => a.prefix.as_deref() == Some("xmlns") && &*a.local == p, None => a.prefix.is_none() && &*a.local == "xmlns" } { let v = d.attr(n, k).text(); return (!v.is_empty()).then_some(v); } } n = d.n[n].parent;
    } None
}
fn find_prefix(d: &Dom, n: Id, ns: &str) -> Option<String> {
    let mut n = match type_of(d, n) { 1 => n, 2 => d.n[n].form, 9 => root_kid(d, n), 10 | 11 => NONE, _ => d.n[n].parent };
    while n != NONE && type_of(d, n) == 1 { if d.ns_of(n) == Some(ns) && let Some(p) = d.odd_of(n).and_then(|k| k.prefix.as_deref()) { return Some(p.into()); } for (k, a) in d.attr_names(n) { if a.ns.as_deref() == Some(XMLNS_NS) && a.prefix.as_deref() == Some("xmlns") && d.attr(n, k) == ns.as_bytes() { return Some(a.local.into()); } } n = d.n[n].parent; } None
}
fn link(vm: &mut Vm, this: V, f: impl Fn(&crate::html::Node) -> Id) -> R { let n = id(vm, this)?; let r = f(&dr!(vm).n[n]); Ok(node(vm, r)) }
pub const NODE: &Fns = &[
    ("get nodeType", 0, |vm, this, _| { let n = id(vm, this)?; Ok(V::Num(type_of(&dr!(vm), n) as f64)) }), ("get nodeName", 0, node_name), ("get nodeValue", 0, value), ("set nodeValue", 1, set_value),
    ("get parentNode", 0, |vm, this, _| link(vm, this, |x| x.parent)), ("get firstChild", 0, |vm, this, _| link(vm, this, |x| x.first)), ("get lastChild", 0, |vm, this, _| link(vm, this, |x| x.last)), ("get nextSibling", 0, |vm, this, _| link(vm, this, |x| x.next)), ("get previousSibling", 0, |vm, this, _| link(vm, this, |x| x.prev)),
    ("get parentElement", 0, |vm, this, _| { let n = id(vm, this)?; let d = &dr!(vm); let p = d.n[n].parent; let p = if p != NONE && type_of(d, p) != 1 { NONE } else { p }; Ok(node(vm, p)) }),
    ("get childNodes", 0, |vm, this, _| Ok(live_of(vm, this, Q::Nodes, vec![], None))), ("hasChildNodes", 0, |vm, this, _| { let n = id(vm, this)?; Ok(V::Bool(dr!(vm).n[n].first != NONE)) }),
    ("get ownerDocument", 0, |vm, this, _| { let n = id(vm, this)?; if is!(dr!(vm).n[n].tag, "#document") { return Ok(V::Null); } let t = dr!(vm).doc_of(n); Ok(node(vm, t)) }),
    ("get isConnected", 0, |vm, this, _| { let n = id(vm, this)?; let d = &dr!(vm); let mut t = d.tree(n); while let Some(h) = d.owner(t) { t = d.tree(h); } Ok(V::Bool(is!(d.n[t].tag, "#document"))) }), ("get baseURI", 0, |vm, this, _| { let d = match id(vm, this) { Ok(n) => dr!(vm).doc_of(n), Err(_) => vm.d.doc }; let s = pg!(vm).base_of(d).to_string(); Ok(vm.new_str(&s)) }),
    ("getRootNode", 0, |vm, this, a| { let n = id(vm, this)?; let o = vm.a(a, 0); let k = vm.h.atom("composed"); let far = !o.nullish() && { let v = vm.get(o, k)?; vm.truthy(v) }; let d = &dr!(vm); let mut r = d.tree(n); while let Some(h) = d.owner(r).filter(|_| far) { r = d.tree(h); } Ok(node(vm, r)) }),
    ("get textContent", 0, |vm, this, a| { let n = id(vm, this)?; let d = &dr!(vm); if !matches!(type_of(d, n), 1 | 11) { return value(vm, this, a); } let s = d.text_of(n); Ok(bytes(vm, &s)) }),
    ("set textContent", 1, |vm, this, a| { let n = id(vm, this)?; if !matches!(type_of(&dr!(vm), n), 1 | 11) { return set_value(vm, this, a); } let v = vm.a(a, 0); let s = if v.nullish() { String::new() } else { vm.text(v)? }; set_text(vm, n, &s)?; Ok(V::Undef) }),
    ("appendChild", 1, |vm, this, a| { let (p, n) = (id(vm, this)?, arg(vm, a, 0)?); insert(vm, p, n, NONE)?; Ok(vm.a(a, 0)) }), ("insertBefore", 2, |vm, this, a| { need(vm, a, 2)?; let (p, n, at) = (id(vm, this)?, arg(vm, a, 0)?, arg_opt(vm, a, 1)?); insert(vm, p, n, at)?; Ok(vm.a(a, 0)) }),
    ("removeChild", 1, |vm, this, a| { let (p, n) = (id(vm, this)?, arg(vm, a, 0)?); if dr!(vm).n[n].parent != p { return dex(vm, "NotFoundError", "The node to be removed is not a child of this node."); } remove(vm, n)?; Ok(vm.a(a, 0)) }), ("replaceChild", 2, |vm, this, a| { let (p, n, old) = (id(vm, this)?, arg(vm, a, 0)?, arg(vm, a, 1)?); replace(vm, p, n, old)?; Ok(vm.a(a, 1)) }),
    ("cloneNode", 0, |vm, this, a| { let n = id(vm, this)?; if dr!(vm).owner(n).is_some() { return dex(vm, "NotSupportedError", "ShadowRoot nodes are not clonable."); } let deep = vm.truthy(vm.a(a, 0)); let doc = dr!(vm).doc_of(n); clone(vm, n, deep, doc) }),
    ("contains", 1, |vm, this, a| { need(vm, a, 1)?; let n = id(vm, this)?; let o = arg_opt(vm, a, 0)?; Ok(V::Bool(o != NONE && dr!(vm).contains(n, o))) }), ("isSameNode", 1, |vm, this, a| { need(vm, a, 1)?; Ok(V::Bool(this == vm.a(a, 0))) }), ("isEqualNode", 1, |vm, this, a| { need(vm, a, 1)?; let n = id(vm, this)?; let o = arg_opt(vm, a, 0)?; Ok(V::Bool(o != NONE && dr!(vm).same(n, o))) }),
    ("compareDocumentPosition", 1, |vm, this, a| {
        let (n, o) = (id(vm, this)?, arg(vm, a, 0)?); let d = &dr!(vm); if n == o { return Ok(V::Num(0.)); } let el = |n: Id| if type_of(d, n) == 2 { (d.n[n].form, n) } else { (n, NONE) }; let ((x, ax), (y, ay)) = (el(n), el(o));
        if ax != NONE && ay != NONE && x == y && x != NONE { let l = d.attr_names(x); let at = |n: Id| l.iter().position(|e| e.0 == d.n[n].id); return Ok(V::Num(if at(ay) < at(ax) { 34. } else { 36. })); }
        if x == NONE || y == NONE || d.tree(x) != d.tree(y) { return Ok(V::Num(if o < n { 35. } else { 37. })); } if (d.contains(y, x) && ay == NONE && x != y) || (x == y && ax != NONE) { return Ok(V::Num(10.)); } if (d.contains(x, y) && ax == NONE && x != y) || (x == y && ay != NONE) { return Ok(V::Num(20.)); }
        Ok(V::Num(if d.order((y, 0), (x, 0)).unwrap_or(1) < 0 { 2. } else { 4. })) }),
    ("normalize", 0, |vm, this, _| {
        let n = id(vm, this)?; let l: Vec<Id> = dr!(vm).every(n).collect(); for c in l {
            let d = &dr!(vm); if type_of(d, c) != 3 || d.n[c].parent == NONE { continue; } if d.data(c).is_empty() { remove(vm, c)?; continue; } let (mut s, mut len) = (d.data(c).to_vec(), d.len(c)); let (at, mut more) = (len, vec![]); let mut k = d.n[c].next; while k != NONE && type_of(d, k) == 3 { s.extend_from_slice(d.data(k)); more.push(k); k = d.n[k].next; } if more.is_empty() { continue; } let s = s.text(); super::dom::edit(vm, c, at, 0, units(s.as_bytes()) as u32 - at, &s);
            for k in more { let d = &mut dm!(vm); let (par, i, n) = (d.n[k].parent, d.index(k), d.len(k)); d.slide(|(x, j)| if x == k { (c, j + len) } else if x == par && j == i { (c, len) } else { (x, j) }); len += n; remove(vm, k)?; }
        } Ok(V::Undef) }),
    ("lookupNamespaceURI", 1, |vm, this, a| { need(vm, a, 1)?; let n = id(vm, this)?; let p = space(vm, a, 0)?; let r = find_ns(&dr!(vm), n, p.as_deref()); Ok(opt(vm, r.as_deref())) }), ("lookupPrefix", 1, |vm, this, a| { need(vm, a, 1)?; let n = id(vm, this)?; let Some(s) = space(vm, a, 0)? else { return Ok(V::Null) }; let r = find_prefix(&dr!(vm), n, &s); Ok(opt(vm, r.as_deref())) }),
    ("isDefaultNamespace", 1, |vm, this, a| { need(vm, a, 1)?; let n = id(vm, this)?; let s = space(vm, a, 0)?; Ok(V::Bool(find_ns(&dr!(vm), n, None) == s)) }),
];

// ---------- listas y consultas ----------
/// Si un elemento es de los que busca una lista viva de etiquetas. `html`: el documento es de HTML, y en sus elementos no cuentan las mayúsculas.
pub fn hits(l: &Live, d: &Dom, c: Id, html: bool) -> bool {
    let (ns, q) = l.by.as_ref().unwrap(); match ns {
        None => q == "*" || match d.odd_of(c) { None => d.n[c].tag == l.key[0] && ((html && !d.foreign(c)) || d.local_of(c) == q), Some(k) => if html && k.ns.as_deref() == Some(HTML_NS) { k.full() == q.to_ascii_lowercase() } else { k.full() == *q } },
        Some(ns) => (q == "*" || d.local_of(c) == q) && (ns.as_deref() == Some("*") || d.ns_of(c) == ns.as_deref()),
    }
}
fn add(vm: &mut Vm, this: V, a: A, end: bool) -> R { let p = id(vm, this)?; let n = gather(vm, this, a)?; let at = if end { NONE } else { dr!(vm).n[p].first }; insert(vm, p, n, at)?; Ok(V::Undef) }
pub const PARENT: &Fns = &[
    ("querySelector", 1, |vm, this, a| { need(vm, a, 1)?; let l = find(vm, this, a, false)?; Ok(node(vm, l.first().copied().unwrap_or(NONE))) }), ("querySelectorAll", 1, |vm, this, a| { need(vm, a, 1)?; let l = find(vm, this, a, true)?; Ok(node_list(vm, l)) }), ("get children", 0, |vm, this, _| Ok(live_of(vm, this, Q::Kids, vec![], None))), ("get childElementCount", 0, |vm, this, _| { let n = id(vm, this)?; Ok(V::Num(dr!(vm).n[n].nelem as f64)) }),
    ("get firstElementChild", 0, |vm, this, _| { let n = id(vm, this)?; let c = root_kid(&dr!(vm), n); Ok(node(vm, c)) }), ("get lastElementChild", 0, |vm, this, _| { let n = id(vm, this)?; let d = &dr!(vm); let mut c = d.n[n].last; while c != NONE && d.n[c].tag == 0 { c = d.n[c].prev; } Ok(node(vm, c)) }),
    ("append", 0, |vm, this, a| add(vm, this, a, true)), ("prepend", 0, |vm, this, a| add(vm, this, a, false)), ("replaceChildren", 0, |vm, this, a| { let p = id(vm, this)?; let n = if a.n == 0 { NONE } else { gather(vm, this, a)? }; if n != NONE { fits(vm, p, n, NONE, false)?; } replace_all(vm, p, n)?; Ok(V::Undef) }),
    ("moveBefore", 2, |vm, this, a| {
        need(vm, a, 2)?; let (p, n, mut at) = (id(vm, this)?, arg(vm, a, 0)?, arg_opt(vm, a, 1)?); let d = &dr!(vm); let far = |n: Id| { let mut t = d.tree(n); while let Some(h) = d.owner(t) { t = d.tree(h); } t }; let t = type_of(d, n); if far(p) != far(n) || d.within(n, p) { return dex(vm, "HierarchyRequestError", "State-preserving atomic move cannot be performed on nodes participating in an invalid hierarchy."); }
        if at != NONE && d.n[at].parent != p { return dex(vm, "NotFoundError", "The node before which the new node is to be inserted is not a child of this node."); } if !(t == 1 || chars(d, n)) || (is_text(d, n) && type_of(d, p) == 9) || (type_of(d, p) == 9 && t == 1 && { let r = root_kid(d, p); (r != NONE && r != n) || d.kids(p).skip_while(|&c| c != at).any(|c| type_of(d, c) == 10) && at != NONE }) || d.n[n].parent == NONE { return dex(vm, "HierarchyRequestError", "State-preserving atomic move cannot be performed on nodes participating in an invalid hierarchy."); }
        if at == n { at = d.n[n].next; } let (old, was) = (d.n[n].parent, (d.n[n].prev, d.n[n].next)); let d = &mut dm!(vm); d.remove(n); let prev = if at == NONE { d.n[p].last } else { d.n[at].prev }; d.insert(p, n, at); let pg = pg!(vm); if pg.dom.attached(p) { pg.moved(old, &[n], was.0, was.1, true); pg.moved(p, &[n], prev, at, false); } record(vm, 0, old, &[], &[n], was, "", V::Undef); record(vm, 0, p, &[n], &[], (prev, at), "", V::Undef); Ok(V::Undef) }),
    ("getElementsByClassName", 1, |vm, this, a| { need(vm, a, 1)?; let s = text(vm, a, 0)?; Ok(live_of(vm, this, Q::Class, s.split_ascii_whitespace().map(|w| exact(w.as_bytes())).collect(), None)) }),
    ("getElementsByTagName", 1, |vm, this, a| { need(vm, a, 1)?; let s = text(vm, a, 0)?; let k = atom(s.as_bytes()); Ok(live_of(vm, this, Q::Tag, vec![k], Some((None, s)))) }), ("getElementsByTagNameNS", 2, |vm, this, a| { need(vm, a, 2)?; let (ns, s) = (space(vm, a, 0)?, text(vm, a, 1)?); let k = atom(s.as_bytes()); Ok(live_of(vm, this, Q::Tag, vec![k], Some((Some(ns), s)))) }),
];
pub const CHILD: &Fns = &[
    ("remove", 0, detach), ("before", 0, |vm, this, a| { let n = id(vm, this)?; let p = dr!(vm).n[n].parent; if p == NONE { return Ok(V::Undef); } let prev = beside(vm, n, a, true); let x = gather(vm, this, a)?; let at = if prev == NONE { dr!(vm).n[p].first } else { dr!(vm).n[prev].next }; insert(vm, p, x, at)?; Ok(V::Undef) }), ("after", 0, |vm, this, a| { let n = id(vm, this)?; let p = dr!(vm).n[n].parent; if p == NONE { return Ok(V::Undef); } let at = beside(vm, n, a, false); let x = gather(vm, this, a)?; insert(vm, p, x, at)?; Ok(V::Undef) }),
    ("replaceWith", 0, |vm, this, a| { let n = id(vm, this)?; let p = dr!(vm).n[n].parent; if p == NONE { return Ok(V::Undef); } let at = beside(vm, n, a, false); let x = gather(vm, this, a)?; if dr!(vm).n[n].parent == p { replace(vm, p, x, n)?; } else { insert(vm, p, x, at)?; } Ok(V::Undef) }),
];
pub const SIDES: &Fns = &[("get nextElementSibling", 0, sibling), ("get previousElementSibling", 0, sibling)];

// ---------- texto ----------
/// Lo mismo que `slice` de JavaScript sobre un texto guardado en UTF-8.
fn part(s: &[u8], a: u32, b: u32) -> Vec<u16> { s.text().encode_utf16().skip(a as usize).take(b.saturating_sub(a) as usize).collect() }
fn put_data(vm: &mut Vm, n: Id, at: u32, many: u32, s: &str) -> R<()> {
    let d = &dr!(vm); let old = d.data(n); let len = d.len(n); if at > len { return dex(vm, "IndexSizeError", &format!("The offset {at} is greater than the node's length ({len}).")); } let many = many.min(len - at);
    let new = if old.is_ascii() { let (i, j) = (at as usize, (at + many) as usize); [&old[..i], s.as_bytes(), &old[j..]].concat().text() } else { let mut u = part(old, 0, at); u.extend(s.encode_utf16()); u.extend(part(old, at + many, len)); String::from_utf16_lossy(&u) }; super::dom::edit(vm, n, at, many, units(s.as_bytes()) as u32, &new); Ok(())
}
fn split(vm: &mut Vm, n: Id, at: u32) -> R<Id> {
    let d = &dr!(vm); let len = d.len(n); if at > len { return dex(vm, "IndexSizeError", &format!("The offset {at} is larger than the Text node's length.")); } let s = String::from_utf16_lossy(&part(d.data(n), at, len)); let (p, next, doc) = (d.n[n].parent, d.n[n].next, d.doc_of(n)); let t = dm!(vm).create_text(s.as_bytes(), 0); dm!(vm).of_doc(t, doc); node(vm, t);
    if p != NONE { insert(vm, p, t, next)?; let d = &mut dm!(vm); let i = d.index(n); d.slide(|(c, k)| if c == n && k > at { (t, k - at) } else if c == p && k == i + 1 { (c, k + 1) } else { (c, k) }); } put_data(vm, n, at, len - at, "")?; Ok(t)
}
pub const CHARS: &Fns = &[
    ("get data", 0, value), ("set data", 1, set_value), ("get length", 0, |vm, this, _| { let n = id(vm, this)?; Ok(V::Num(dr!(vm).len(n) as f64)) }),
    ("substringData", 2, |vm, this, a| { need(vm, a, 2)?; let (n, i, k) = (id(vm, this)?, u32_of(vm, a, 0)?, u32_of(vm, a, 1)?); let d = &dr!(vm); let len = d.len(n); if i > len { return dex(vm, "IndexSizeError", &format!("The offset {i} is greater than the node's length ({len}).")); } let u = part(d.data(n), i, i.saturating_add(k)); Ok(V::Str(vm.h.units(&u))) }),
    ("appendData", 1, |vm, this, a| { need(vm, a, 1)?; let (n, s) = (id(vm, this)?, text(vm, a, 0)?); let k = dr!(vm).len(n); put_data(vm, n, k, 0, &s)?; Ok(V::Undef) }), ("insertData", 2, |vm, this, a| { need(vm, a, 2)?; let (n, i, s) = (id(vm, this)?, u32_of(vm, a, 0)?, text(vm, a, 1)?); put_data(vm, n, i, 0, &s)?; Ok(V::Undef) }),
    ("deleteData", 2, |vm, this, a| { need(vm, a, 2)?; let (n, i, k) = (id(vm, this)?, u32_of(vm, a, 0)?, u32_of(vm, a, 1)?); put_data(vm, n, i, k, "")?; Ok(V::Undef) }), ("replaceData", 3, |vm, this, a| { need(vm, a, 3)?; let (n, i, k, s) = (id(vm, this)?, u32_of(vm, a, 0)?, u32_of(vm, a, 1)?, text(vm, a, 2)?); put_data(vm, n, i, k, &s)?; Ok(V::Undef) }),
];
pub const TEXT: &Fns = &[
    ("splitText", 1, |vm, this, a| { need(vm, a, 1)?; let (n, i) = (id(vm, this)?, u32_of(vm, a, 0)?); let t = split(vm, n, i)?; Ok(node(vm, t)) }), ("get assignedSlot", 0, super::dom::slot_of),
    ("get wholeText", 0, |vm, this, _| { let n = id(vm, this)?; let d = &dr!(vm); let mut c = n; while d.n[c].prev != NONE && is_text(d, d.n[c].prev) { c = d.n[c].prev; } let mut s = vec![]; while c != NONE && is_text(d, c) { s.extend_from_slice(d.data(c)); c = d.n[c].next; } Ok(bytes(vm, &s)) }),
];
pub const DOCTYPES: &Fns = &[("get name", 0, node_name), ("get publicId", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).odd_of(n).and_then(|k| k.prefix.as_deref()).unwrap_or("").to_string(); Ok(vm.new_str(&s)) }), ("get systemId", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).odd_of(n).and_then(|k| k.ns.as_deref()).unwrap_or("").to_string(); Ok(vm.new_str(&s)) })];

// ---------- atributos ----------
/// Con qué se guarda el atributo que se llama así, si lo tiene.
pub fn named(d: &Dom, n: Id, q: &str) -> Option<Atom> { if loose(d, n) && q.bytes().any(|c| c.is_ascii_uppercase()) { d.by_full(n, &q.to_ascii_lowercase()) } else { d.by_full(n, q) } }
/// `setAttribute`.
pub fn put(vm: &mut Vm, n: Id, q: &str, v: &str) -> R<()> {
    if !attr_ok(q) { return bad(vm, q); } let d = &mut dm!(vm); let low; let q = if loose(d, n) && q.bytes().any(|c| c.is_ascii_uppercase()) { low = q.to_ascii_lowercase(); &low } else { q }; let (k, odd) = match d.by_full(n, q) { Some(k) => (k, 0), None => d.attr_key(n, &Name::new(None, None, q)) }; put_odd(vm, n, k, odd, Some(v))
}
fn put_ns(vm: &mut Vm, n: Id, name: &Name, v: &str) -> R<()> { let d = &mut dm!(vm); let (k, odd) = match d.by_ns(n, name.ns.as_deref(), &name.local) { Some(k) => (k, 0), None => d.attr_key(n, name) }; put_odd(vm, n, k, odd, Some(v)) }
fn told(vm: &mut Vm, n: Id, k: Option<Atom>) -> V { match k { Some(k) => { let s = dr!(vm).attr(n, k).to_vec(); bytes(vm, &s) } None => V::Null } }
fn tag_node(vm: &mut Vm, n: Id, k: Option<Atom>) -> V { let Some(k) = k else { return V::Null }; let a = dm!(vm).attr_node(n, k); node(vm, a) }
/// `setAttributeNode`: da el que había con ese nombre.
fn wear(vm: &mut Vm, this: V, a: A) -> R {
    let (n, t) = (id(vm, this)?, arg(vm, a, 0)?); let d = &dr!(vm); if type_of(d, t) != 2 { return vm.te("parameter 1 is not of type 'Attr'."); } let e = d.n[t].form; if e != NONE && e != n { return dex(vm, "InUseAttributeError", "The node provided is an attribute node that is already an attribute of another Element; attribute nodes must be explicitly cloned."); } if e == n { return Ok(vm.a(a, 0)); }
    let name = d.odd_of(t).cloned().unwrap_or_default(); let v = d.value(t).text(); let old = d.by_ns(n, name.ns.as_deref(), &name.local); let was = tag_node(vm, n, old); let d = &mut dm!(vm); let (k, odd) = d.attr_key(n, &name); if let Some(o) = old { d.drop_tag(n, o); d.recall(n, o, k, odd); } put_odd(vm, n, k, odd, Some(&v))?; dm!(vm).tie_attr(n, k, t); Ok(was)
}
pub const NAMES: &Fns = &[
    ("get tagName", 0, node_name), ("get localName", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).local_of(n).to_string(); Ok(vm.new_str(&s)) }), ("get prefix", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).odd_of(n).and_then(|k| k.prefix.as_deref()).map(String::from); Ok(opt(vm, s.as_deref())) }), ("get namespaceURI", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).ns_of(n).map(String::from); Ok(opt(vm, s.as_deref())) }),
    ("getAttribute", 1, |vm, this, a| { need(vm, a, 1)?; let s = text(vm, a, 0)?; get_attr(vm, this, &s) }), ("getAttributeNS", 2, |vm, this, a| { need(vm, a, 2)?; let (n, ns, s) = (id(vm, this)?, space(vm, a, 0)?, text(vm, a, 1)?); let k = dr!(vm).by_ns(n, ns.as_deref(), &s); Ok(told(vm, n, k)) }),
    ("setAttribute", 2, |vm, this, a| { need(vm, a, 2)?; let (n, q, v) = (id(vm, this)?, text(vm, a, 0)?, text(vm, a, 1)?); put(vm, n, &q, &v)?; Ok(V::Undef) }), ("setAttributeNS", 3, |vm, this, a| { need(vm, a, 3)?; let (n, ns, q, v) = (id(vm, this)?, space(vm, a, 0)?, text(vm, a, 1)?, text(vm, a, 2)?); let k = split_name(vm, ns.as_deref(), &q, true)?; put_ns(vm, n, &k, &v)?; Ok(V::Undef) }),
    ("removeAttribute", 1, |vm, this, a| { need(vm, a, 1)?; let (n, s) = (id(vm, this)?, text(vm, a, 0)?); if let Some(k) = named(&dr!(vm), n, &s) { put_odd(vm, n, k, 0, None)?; } Ok(V::Undef) }), ("removeAttributeNS", 2, |vm, this, a| { need(vm, a, 2)?; let (n, ns, s) = (id(vm, this)?, space(vm, a, 0)?, text(vm, a, 1)?); if let Some(k) = dr!(vm).by_ns(n, ns.as_deref(), &s) { put_odd(vm, n, k, 0, None)?; } Ok(V::Undef) }),
    ("hasAttribute", 1, |vm, this, a| { need(vm, a, 1)?; let (n, s) = (id(vm, this)?, text(vm, a, 0)?); Ok(V::Bool(named(&dr!(vm), n, &s).is_some())) }), ("hasAttributeNS", 2, |vm, this, a| { need(vm, a, 2)?; let (n, ns, s) = (id(vm, this)?, space(vm, a, 0)?, text(vm, a, 1)?); Ok(V::Bool(dr!(vm).by_ns(n, ns.as_deref(), &s).is_some())) }),
    ("toggleAttribute", 1, |vm, this, a| { need(vm, a, 1)?; let (n, q) = (id(vm, this)?, text(vm, a, 0)?); if !attr_ok(&q) { return bad(vm, &q); } let k = named(&dr!(vm), n, &q); let f = vm.a(a, 1); let want = if f == V::Undef { k.is_none() } else { vm.truthy(f) }; match k { None if want => put(vm, n, &q, "")?, Some(k) if !want => put_odd(vm, n, k, 0, None)?, _ => {} } Ok(V::Bool(want)) }),
    ("hasAttributes", 0, |vm, this, _| { let n = id(vm, this)?; Ok(V::Bool(!dr!(vm).no_attrs(n))) }), ("getAttributeNames", 0, |vm, this, _| { let n = id(vm, this)?; let l = dr!(vm).attr_names(n); let l: Vec<V> = l.iter().map(|k| vm.new_str(&k.1.full())).collect(); Ok(vm.array(l)) }),
    ("getAttributeNode", 1, |vm, this, a| { need(vm, a, 1)?; let (n, s) = (id(vm, this)?, text(vm, a, 0)?); let k = named(&dr!(vm), n, &s); Ok(tag_node(vm, n, k)) }), ("getAttributeNodeNS", 2, |vm, this, a| { need(vm, a, 2)?; let (n, ns, s) = (id(vm, this)?, space(vm, a, 0)?, text(vm, a, 1)?); let k = dr!(vm).by_ns(n, ns.as_deref(), &s); Ok(tag_node(vm, n, k)) }), ("setAttributeNode", 1, wear), ("setAttributeNodeNS", 1, wear),
    ("removeAttributeNode", 1, |vm, this, a| { let (n, t) = (id(vm, this)?, arg(vm, a, 0)?); let x = &dr!(vm).n[t]; if x.tag != 0 || x.kind != ATTR { return vm.te("parameter 1 is not of type 'Attr'."); } if x.form != n { return dex(vm, "NotFoundError", "The node provided is owned by another element."); } let k = x.id; put_odd(vm, n, k, 0, None)?; Ok(vm.a(a, 0)) }),
];
pub const ATTRS: &Fns = &[
    ("get name", 0, node_name), ("get localName", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).local_of(n).to_string(); Ok(vm.new_str(&s)) }), ("get prefix", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).odd_of(n).and_then(|k| k.prefix.as_deref()).map(String::from); Ok(opt(vm, s.as_deref())) }), ("get namespaceURI", 0, |vm, this, _| { let n = id(vm, this)?; let s = dr!(vm).odd_of(n).and_then(|k| k.ns.as_deref()).map(String::from); Ok(opt(vm, s.as_deref())) }),
    ("get value", 0, value), ("set value", 1, |vm, this, a| { let (n, s) = (id(vm, this)?, text(vm, a, 0)?); put_value(vm, n, &s)?; Ok(V::Undef) }), ("get ownerElement", 0, |vm, this, _| link(vm, this, |x| x.form)), ("get specified", 0, |_, _, _| Ok(V::Bool(true))),
];
/// Lo que usa `NamedNodeMap`: cuántos tiene, cuál va en un sitio, y los nombres que se ven como propiedades.
pub fn nth_attr(vm: &mut Vm, _: V, a: A) -> R { let n = id(vm, vm.a(a, 0))?; let l = dr!(vm).attr_names(n); let v = vm.a(a, 1); if v == V::Undef { return Ok(V::from(l.len())); } let i = vm.to_i32(v)? as u32; let k = l.get(i as usize).map(|k| k.0); Ok(tag_node(vm, n, k)) }
pub fn seen_attrs(vm: &mut Vm, _: V, a: A) -> R { let n = id(vm, vm.a(a, 0))?; let d = &dr!(vm); let low = loose(d, n); let mut l: Vec<String> = vec![]; for k in d.attr_names(n) { let s = k.1.full(); if !l.contains(&s) && !(low && s.bytes().any(|c| c.is_ascii_uppercase())) { l.push(s); } } let l: Vec<V> = l.iter().map(|s| vm.new_str(s)).collect(); Ok(vm.array(l)) }

// ---------- documentos ----------
/// Un elemento de un documento con ese nombre.
pub fn make(vm: &mut Vm, doc: Id, k: Name) -> R {
    let d = &mut dm!(vm); let low = !k.local.bytes().any(|c| c.is_ascii_uppercase()); let mut t = d.name(k.local.as_bytes()); let (fl, kind, plain) = match k.ns.as_deref() { Some(HTML_NS) => (0, 0, low), Some(SVG_NS) => (SVG, 0, d.spell(t) == &*k.local), Some(MATH_NS) => (0, MATH, low), _ => (0, OTHER, false) }; if !plain { t = exact(k.local.as_bytes()) ^ ODD; d.spell_as(t, &k.local); }
    let fl = if vm.d.world { fl | MINE } else { fl }; let d = &mut dm!(vm); let n = d.create(t, fl); d.n[n].kind = kind; d.of_doc(n, doc); if !plain || k.prefix.is_some() { d.call(n, k); } vm.h.bytes += 100; if is!(t, "template") && kind == 0 && fl & SVG == 0 { let f = dm!(vm).content(n); node(vm, f); } let v = node(vm, n); if vm.d.custom.contains_key(&t) && kind == 0 { let l = vm.array(vec![v]); let h = vm.d.hooks; vm.method(h, "rise", &[l])?; } Ok(v)
}
fn fresh(vm: &mut Vm, this: V, n: Id) -> R { let doc = id(vm, this)?; vm.h.bytes += 64; dm!(vm).of_doc(n, doc); Ok(node(vm, n)) }
/// Un documento de XML vacío.
pub fn xml_doc(vm: &mut Vm, mime: &str, more: u8) -> Id { vm.h.bytes += 200; let d = &mut dm!(vm); d.strict = true; let n = d.create(a!("#document"), 0); d.n[n].kind = XML | more; d.mime.insert(n, mime.into()); n }
fn mime(d: &Dom, n: Id) -> String { d.mime.get(&n).map_or("text/html".into(), |s| s.to_string()) }
pub const DOCUMENT: &Fns = &[
    ("createElement", 1, |vm, this, a| { need(vm, a, 1)?; let (doc, mut s) = (id(vm, this)?, text(vm, a, 0)?); if !tag_ok(&s) { return bad(vm, &s); } let d = &dr!(vm); let html = d.n[doc].kind & XML == 0; if html { s.make_ascii_lowercase(); } let ns = (html || mime(d, doc) == "application/xhtml+xml").then_some(HTML_NS); make(vm, doc, Name::new(ns, None, &s)) }),
    ("createElementNS", 2, |vm, this, a| { need(vm, a, 2)?; let (doc, ns, q) = (id(vm, this)?, space(vm, a, 0)?, text(vm, a, 1)?); let k = split_name(vm, ns.as_deref(), &q, false)?; make(vm, doc, k) }),
    ("createTextNode", 1, |vm, this, a| { need(vm, a, 1)?; let s = text(vm, a, 0)?; vm.h.bytes += s.len(); let n = dm!(vm).create_text(s.as_bytes(), 0); fresh(vm, this, n) }), ("createComment", 1, |vm, this, a| { need(vm, a, 1)?; let s = text(vm, a, 0)?; vm.h.bytes += s.len(); let n = dm!(vm).create_text(s.as_bytes(), COMMENT); fresh(vm, this, n) }), ("createDocumentFragment", 0, |vm, this, _| { let n = dm!(vm).create(a!("#document-fragment"), FRAG); fresh(vm, this, n) }),
    ("createCDATASection", 1, |vm, this, a| { need(vm, a, 1)?; let (doc, s) = (id(vm, this)?, text(vm, a, 0)?); if dr!(vm).n[doc].kind & XML == 0 { return dex(vm, "NotSupportedError", "This operation is not supported for HTML documents."); } if s.contains("]]>") { return dex(vm, "InvalidCharacterError", "String cannot contain ']]>' since that is the end delimiter of a CData section."); } let n = dm!(vm).create_text(s.as_bytes(), 0); dm!(vm).n[n].kind = CDATA; fresh(vm, this, n) }),
    ("createProcessingInstruction", 2, |vm, this, a| { need(vm, a, 2)?; let (t, s) = (text(vm, a, 0)?, text(vm, a, 1)?); if !crate::xml::name(&t) || s.contains("?>") { return bad(vm, &t); } let n = dm!(vm).create_text(s.as_bytes(), COMMENT); dm!(vm).n[n].kind = PI; dm!(vm).call(n, Name::new(None, None, &t)); fresh(vm, this, n) }),
    ("createAttribute", 1, |vm, this, a| { need(vm, a, 1)?; let (doc, mut s) = (id(vm, this)?, text(vm, a, 0)?); if !attr_ok(&s) { return bad(vm, &s); } if dr!(vm).n[doc].kind & XML == 0 { s.make_ascii_lowercase(); } let n = dm!(vm).loose_attr(Name::new(None, None, &s)); fresh(vm, this, n) }), ("createAttributeNS", 2, |vm, this, a| { need(vm, a, 2)?; let (ns, q) = (space(vm, a, 0)?, text(vm, a, 1)?); let k = split_name(vm, ns.as_deref(), &q, true)?; let n = dm!(vm).loose_attr(k); fresh(vm, this, n) }),
    ("createRange", 0, |vm, this, _| { let n = id(vm, this)?; Ok(range(vm, (n, 0), (n, 0))) }), ("get doctype", 0, |vm, this, _| { let n = id(vm, this)?; let d = &dr!(vm); let r = d.kids(n).find(|&c| d.n[c].tag == 0 && d.n[c].kind == DOCTYPE).unwrap_or(NONE); Ok(node(vm, r)) }), ("get contentType", 0, |vm, this, _| { let n = id(vm, this)?; let s = mime(&dr!(vm), n); Ok(vm.new_str(&s)) }), ("get compatMode", 0, |vm, this, _| { let n = id(vm, this)?; let s = if dr!(vm).n[n].kind & QUIRKS != 0 { "BackCompat" } else { "CSS1Compat" }; Ok(vm.new_str(s)) }),
    ("importNode", 1, |vm, this, a| { let (doc, n) = (id(vm, this)?, arg(vm, a, 0)?); let d = &dr!(vm); if is!(d.n[n].tag, "#document") || d.owner(n).is_some() { return dex(vm, "NotSupportedError", "The node provided cannot be imported."); } let o = vm.a(a, 1); let deep = if let V::Obj(_) = o { let k = vm.h.atom("selfOnly"); let v = vm.get(o, k)?; !vm.truthy(v) } else { vm.truthy(o) }; clone(vm, n, deep, doc) }),
    ("adoptNode", 1, |vm, this, a| { let (doc, n) = (id(vm, this)?, arg(vm, a, 0)?); let d = &dr!(vm); if is!(d.n[n].tag, "#document") { return dex(vm, "NotSupportedError", "The node provided is a document, which may not be adopted."); } if d.owner(n).is_some() { return dex(vm, "HierarchyRequestError", "The node provided is a shadow root, which may not be adopted."); } if is_frag(d, n) && d.n[n].form != NONE { return Ok(vm.a(a, 0)); } remove(vm, n)?; dm!(vm).of_doc(n, doc); Ok(vm.a(a, 0)) }),
];
/// `new Document()`.
pub fn new_doc(vm: &mut Vm, _: V, _: A) -> R { if vm.nt == V::Undef { return vm.te("Constructor requires 'new'"); } let n = xml_doc(vm, "application/xml", PLAIN_DOC); Ok(node(vm, n)) }
/// Lo que hacen las funciones de `DOMImplementation`, con su documento delante.
pub fn new_kind(vm: &mut Vm, _: V, a: A) -> R { let (doc, name, p, s) = (id(vm, vm.a(a, 0))?, text(vm, a, 1)?, text(vm, a, 2)?, text(vm, a, 3)?); if !kind_ok(&name) { return bad(vm, &name); } let n = dm!(vm).doctype(&name, &p, &s); dm!(vm).of_doc(n, doc); Ok(node(vm, n)) }
pub fn new_xml(vm: &mut Vm, _: V, a: A) -> R {
    let ns = space(vm, a, 0)?; let q = vm.a(a, 1); let q = if q == V::Null { String::new() } else { vm.text(q)? }; let k = if q.is_empty() { None } else { Some(split_name(vm, ns.as_deref(), &q, false)?) }; let t = arg_opt(vm, a, 2)?; if t != NONE && type_of(&dr!(vm), t) != 10 { return vm.te("parameter 3 is not of type 'DocumentType'."); }
    let n = xml_doc(vm, match ns.as_deref() { Some(HTML_NS) => "application/xhtml+xml", Some(SVG_NS) => "image/svg+xml", _ => "application/xml" }, 0); let v = node(vm, n); if t != NONE { insert(vm, n, t, NONE)?; } if let Some(k) = k { let e = make(vm, n, k)?; let e = id(vm, e)?; insert(vm, n, e, NONE)?; } Ok(v)
}

// ---------- rangos ----------
fn ends(vm: &mut Vm, v: V) -> R<Arc<Ends>> { if let V::Obj(o) = v && let Kind::Host(h) = vm.h.k(o) && let Host::Range(e) = &**h { return Ok(e.clone()); } vm.te("Illegal invocation") }
fn wrap_range(vm: &mut Vm, e: Arc<Ends>, p: O) -> V { vm.h.bytes += 100; host(vm, Host::Range(e), p) }
pub fn range(vm: &mut Vm, a: Spot, b: Spot) -> V { let e = dm!(vm).range(a, b); let p = vm.d.protos[&a!("#range")]; wrap_range(vm, e, p) }
pub fn new_range(vm: &mut Vm, _: V, _: A) -> R { if vm.nt == V::Undef { return vm.te("Constructor requires 'new'"); } let p = vm.d.protos[&a!("#range")]; let p = vm.new_proto(p)?; let n = vm.d.doc; let e = dm!(vm).range((n, 0), (n, 0)); Ok(wrap_range(vm, e, p)) }
pub fn new_static(vm: &mut Vm, _: V, a: A) -> R {
    if vm.nt == V::Undef { return vm.te("Constructor requires 'new'"); } let o = vm.a(a, 0); if o.obj().is_none() { return vm.te("parameter 1 is not of type 'StaticRangeInit'."); } let mut l = [(NONE, 0); 2]; for (i, (n, k)) in [("startContainer", "startOffset"), ("endContainer", "endOffset")].into_iter().enumerate() { let (n, k) = (vm.h.atom(n), vm.h.atom(k)); let (n, k) = (vm.get(o, n)?, vm.get(o, k)?); let V::Obj(x) = n else { return vm.te("member startContainer is not of type 'Node'.") }; let Kind::Node(n) = *vm.h.k(x) else { return vm.te("member startContainer is not of type 'Node'.") }; l[i] = (n, vm.to_i32(k)? as u32); }
    let d = &dr!(vm); if l.iter().any(|e| matches!(type_of(d, e.0), 2 | 10)) { return dex(vm, "InvalidNodeTypeError", "The node provided is of an invalid type."); } let p = vm.d.protos[&a!("#static")]; let p = vm.new_proto(p)?; let e = dm!(vm).range(l[0], l[1]); e.fix(); Ok(wrap_range(vm, e, p))
}
fn spot(vm: &mut Vm, a: A) -> R<Spot> { need(vm, a, 2)?; let (n, i) = (arg(vm, a, 0)?, u32_of(vm, a, 1)?); check(vm, n, i)?; Ok((n, i)) }
fn check(vm: &mut Vm, n: Id, i: u32) -> R<()> { let d = &dr!(vm); if type_of(d, n) == 10 { return dex(vm, "InvalidNodeTypeError", "The node provided is of type 'DocumentType'."); } let len = d.len(n); if i > len { return dex(vm, "IndexSizeError", &format!("The offset {i} is larger than the node's length ({len}).")); } Ok(()) }
/// El sitio que hay delante de un nodo, o `by` más allá.
fn beyond(vm: &mut Vm, n: Id, by: u32) -> R<Spot> { let d = &dr!(vm); let p = d.n[n].parent; if p == NONE { return dex(vm, "InvalidNodeTypeError", "the given Node has no parent."); } Ok((p, d.index(n) + by)) }
fn set_ends(vm: &mut Vm, e: &Arc<Ends>, a: Spot, b: Spot) { let p = pg!(vm); if (e.get(0), e.get(1)) != (a, b) { e.set(0, a); e.set(1, b); if p.dom.is_pick(e) { p.dom.pick_ver += 1; p.stir += 1; } } }
fn set_side(vm: &mut Vm, this: V, s: Spot, end: bool) -> R { let e = ends(vm, this)?; let d = &dr!(vm); let (a, b) = (e.get(0), e.get(1)); let (a, b) = if end { if d.order(a, s).is_none_or(|o| o > 0) { (s, s) } else { (a, s) } } else if d.order(s, b).is_none_or(|o| o > 0) { (s, s) } else { (s, b) }; set_ends(vm, &e, a, b); Ok(V::Undef) }
/// El hijo de `top` que lleva dentro a `n`.
fn under(d: &Dom, top: Id, n: Id) -> Id { d.up(n).find(|&c| d.n[c].parent == top).unwrap_or(NONE) }
fn kid(d: &Dom, n: Id, i: u32) -> Id { d.kids(n).nth(i as usize).unwrap_or(NONE) }
fn common(d: &Dom, a: Id, b: Id) -> Id { d.up(a).find(|&c| d.contains(c, b)).unwrap_or(a) }
/// Los nodos que caen enteros entre dos sitios, sin los que van dentro de otro de ellos.
fn whole(d: &Dom, a: Spot, b: Spot) -> Vec<Id> {
    let top = common(d, a.0, b.0); let mut l = vec![]; let to = |l: &mut Vec<Id>, mut c: Id, end: Id| while c != NONE && c != end { l.push(c); c = d.n[c].next; };
    let from = if a.0 == top { if chars(d, a.0) { NONE } else { kid(d, a.0, a.1) } } else { if !chars(d, a.0) { to(&mut l, kid(d, a.0, a.1), NONE); } let mut c = a.0; while d.n[c].parent != top { to(&mut l, d.n[c].next, NONE); c = d.n[c].parent; } d.n[c].next };
    if b.0 == top { if !chars(d, b.0) { to(&mut l, from, kid(d, b.0, b.1)); } return l; } let way: Vec<Id> = d.up(b.0).take_while(|&c| c != top).collect(); to(&mut l, from, way[way.len() - 1]); for w in way.windows(2).rev() { to(&mut l, d.n[w[1]].first, w[0]); } if !chars(d, b.0) { to(&mut l, d.n[b.0].first, kid(d, b.0, b.1)); } l
}
/// Dónde se queda un rango cuando se vacía.
fn rest(d: &Dom, a: Spot, b: Spot) -> Spot { if d.contains(a.0, b.0) { return a; } let mut c = a.0; while d.n[c].parent != NONE && !d.contains(d.n[c].parent, b.0) { c = d.n[c].parent; } (d.n[c].parent, d.index(c) + 1) }
/// Copia un nodo de texto con solo un trozo.
fn piece(vm: &mut Vm, to: Id, n: Id, i: u32, j: u32) { let d = &mut dm!(vm); let s = String::from_utf16_lossy(&part(d.data(n), i, j)); let c = d.clone(n, false); d.set_text(c, s.as_bytes()); d.insert(to, c, NONE); }
/// Copia, o se lleva, lo que hay entre dos sitios a `to`.
fn pull(vm: &mut Vm, a: Spot, b: Spot, copy: bool, to: Id) -> R<()> {
    if a == b { return Ok(()); } let d = &dr!(vm); if a.0 == b.0 && chars(d, a.0) { piece(vm, to, a.0, a.1, b.1); if !copy { put_data(vm, a.0, a.1, b.1 - a.1, "")?; } return Ok(()); }
    let top = common(d, a.0, b.0); let (x, y) = (if a.0 == top { NONE } else { under(d, top, a.0) }, if b.0 == top { NONE } else { under(d, top, b.0) }); let mut c = if x == NONE { kid(d, top, a.1) } else { d.n[x].next }; let end = if y == NONE { kid(d, top, b.1) } else { y }; let mut l = vec![]; while c != NONE && c != end { l.push(c); c = d.n[c].next; }
    if l.iter().any(|&c| type_of(d, c) == 10) { return dex(vm, "HierarchyRequestError", "A doctype cannot be extracted."); }
    if x != NONE { let n = dr!(vm).len(a.0); if chars(&dr!(vm), x) { piece(vm, to, a.0, a.1, n); if !copy { put_data(vm, a.0, a.1, n - a.1, "")?; } } else { let d = &mut dm!(vm); let c = d.clone(x, false); d.insert(to, c, NONE); let n = d.len(x); pull(vm, a, (x, n), copy, c)?; } }
    for c in l { if copy { let d = &mut dm!(vm); let c = d.clone(c, true); d.insert(to, c, NONE); } else if dr!(vm).n[c].parent != NONE { remove(vm, c)?; dm!(vm).insert(to, c, NONE); } }
    if y != NONE { if chars(&dr!(vm), y) { piece(vm, to, b.0, 0, b.1); if !copy { put_data(vm, b.0, 0, b.1, "")?; } } else { let d = &mut dm!(vm); let c = d.clone(y, false); d.insert(to, c, NONE); pull(vm, (y, 0), b, copy, c)?; } } Ok(())
}
fn pulled(vm: &mut Vm, this: V, copy: bool) -> R<Id> {
    let e = ends(vm, this)?; let (a, b) = (e.get(0), e.get(1)); let d = &mut dm!(vm); let doc = d.doc_of(a.0); let f = d.create(a!("#document-fragment"), FRAG); d.of_doc(f, doc); node(vm, f); let d = &dr!(vm); let end = rest(d, a, b); pull(vm, a, b, copy, f)?; if !copy && a != b { set_ends(vm, &e, end, end); } Ok(f)
}
fn clear(vm: &mut Vm, e: &Arc<Ends>) -> R<()> {
    let (a, b) = (e.get(0), e.get(1)); if a == b { return Ok(()); } let d = &dr!(vm); if a.0 == b.0 && chars(d, a.0) { return put_data(vm, a.0, a.1, b.1 - a.1, ""); } let (l, end, n) = (whole(d, a, b), rest(d, a, b), d.len(a.0));
    if chars(d, a.0) { put_data(vm, a.0, a.1, n - a.1, "")?; } for c in l { remove(vm, c)?; } if chars(&dr!(vm), b.0) { put_data(vm, b.0, 0, b.1, "")?; } set_ends(vm, e, end, end); Ok(())
}
fn put_node(vm: &mut Vm, e: &Arc<Ends>, n: Id) -> R<()> {
    let (s, i) = e.get(0); let d = &dr!(vm); let t = type_of(d, s); if matches!(t, 7 | 8) || (matches!(t, 3 | 4) && d.n[s].parent == NONE) || s == n { return dex(vm, "HierarchyRequestError", "The node cannot be inserted here."); } let txt = matches!(t, 3 | 4); let mut at = if txt { s } else { kid(d, s, i) }; let p = if at == NONE { s } else { d.n[at].parent };
    fits(vm, p, n, at, false)?; let flat = e.get(0) == e.get(1); if txt { at = split(vm, s, i)?; } if at == n { at = dr!(vm).n[n].next; } if dr!(vm).n[n].parent != NONE { remove(vm, n)?; } let d = &dr!(vm); let k = if at == NONE { d.len(p) } else { d.index(at) } + if is_frag(d, n) { d.len(n) } else { 1 }; insert(vm, p, n, at)?; if flat { set_ends(vm, e, e.get(0), (p, k)); } Ok(())
}
fn same_tree(d: &Dom, a: Id, b: Id) -> bool { d.tree(a) == d.tree(b) }
pub const ENDS: &Fns = &[
    ("get startContainer", 0, |vm, this, _| { let n = ends(vm, this)?.get(0).0; Ok(node(vm, n)) }), ("get startOffset", 0, |vm, this, _| Ok(V::Num(ends(vm, this)?.get(0).1 as f64))), ("get endContainer", 0, |vm, this, _| { let n = ends(vm, this)?.get(1).0; Ok(node(vm, n)) }), ("get endOffset", 0, |vm, this, _| Ok(V::Num(ends(vm, this)?.get(1).1 as f64))), ("get collapsed", 0, |vm, this, _| { let e = ends(vm, this)?; Ok(V::Bool(e.get(0) == e.get(1))) }),
];
pub const RANGE: &Fns = &[
    ("get commonAncestorContainer", 0, |vm, this, _| { let e = ends(vm, this)?; let n = common(&dr!(vm), e.get(0).0, e.get(1).0); Ok(node(vm, n)) }), ("setStart", 2, |vm, this, a| { let s = spot(vm, a)?; set_side(vm, this, s, false) }), ("setEnd", 2, |vm, this, a| { let s = spot(vm, a)?; set_side(vm, this, s, true) }),
    ("setStartBefore", 1, |vm, this, a| { let n = arg(vm, a, 0)?; let s = beyond(vm, n, 0)?; set_side(vm, this, s, false) }), ("setStartAfter", 1, |vm, this, a| { let n = arg(vm, a, 0)?; let s = beyond(vm, n, 1)?; set_side(vm, this, s, false) }), ("setEndBefore", 1, |vm, this, a| { let n = arg(vm, a, 0)?; let s = beyond(vm, n, 0)?; set_side(vm, this, s, true) }), ("setEndAfter", 1, |vm, this, a| { let n = arg(vm, a, 0)?; let s = beyond(vm, n, 1)?; set_side(vm, this, s, true) }),
    ("collapse", 0, |vm, this, a| { let e = ends(vm, this)?; let s = e.get(!vm.truthy(vm.a(a, 0)) as usize); set_ends(vm, &e, s, s); Ok(V::Undef) }), ("selectNode", 1, |vm, this, a| { let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); let (p, i) = beyond(vm, n, 0)?; set_ends(vm, &e, (p, i), (p, i + 1)); Ok(V::Undef) }), ("selectNodeContents", 1, |vm, this, a| { let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); check(vm, n, 0)?; let k = dr!(vm).len(n); set_ends(vm, &e, (n, 0), (n, k)); Ok(V::Undef) }),
    ("compareBoundaryPoints", 2, |vm, this, a| { need(vm, a, 2)?; let (x, how) = (ends(vm, this)?, u32_of(vm, a, 0)? & 0xFFFF); let v = vm.a(a, 1); let Ok(y) = ends(vm, v) else { return vm.te("parameter 2 is not of type 'Range'.") }; let (i, j) = match how { 0 => (0, 0), 1 => (1, 0), 2 => (1, 1), 3 => (0, 1), _ => return dex(vm, "NotSupportedError", "The comparison method provided must be one of 'START_TO_START', 'START_TO_END', 'END_TO_END', or 'END_TO_START'.") }; match dr!(vm).order(x.get(i), y.get(j)) { Some(o) => Ok(V::Num(o as f64)), None => dex(vm, "WrongDocumentError", "The two Ranges are not in the same tree.") } }),
    ("comparePoint", 2, |vm, this, a| { need(vm, a, 2)?; let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); if !same_tree(&dr!(vm), n, e.get(0).0) { return dex(vm, "WrongDocumentError", "The node provided and the Range are not in the same tree."); } let s = spot(vm, a)?; let d = &dr!(vm); Ok(V::Num(if d.order(s, e.get(0)) == Some(-1) { -1. } else if d.order(s, e.get(1)) == Some(1) { 1. } else { 0. })) }),
    ("isPointInRange", 2, |vm, this, a| { need(vm, a, 2)?; let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); if !same_tree(&dr!(vm), n, e.get(0).0) { return Ok(V::Bool(false)); } let s = spot(vm, a)?; let d = &dr!(vm); Ok(V::Bool(d.order(s, e.get(0)) != Some(-1) && d.order(s, e.get(1)) != Some(1))) }),
    ("intersectsNode", 1, |vm, this, a| { let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); let d = &dr!(vm); if !same_tree(d, n, e.get(0).0) { return Ok(V::Bool(false)); } let p = d.n[n].parent; if p == NONE { return Ok(V::Bool(true)); } let i = d.index(n); Ok(V::Bool(d.order((p, i), e.get(1)) == Some(-1) && d.order((p, i + 1), e.get(0)) == Some(1))) }),
    ("deleteContents", 0, |vm, this, _| { let e = ends(vm, this)?; clear(vm, &e)?; Ok(V::Undef) }), ("extractContents", 0, |vm, this, _| { let f = pulled(vm, this, false)?; Ok(node(vm, f)) }), ("cloneContents", 0, |vm, this, _| { let f = pulled(vm, this, true)?; Ok(node(vm, f)) }), ("insertNode", 1, |vm, this, a| { let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); put_node(vm, &e, n)?; Ok(V::Undef) }),
    ("surroundContents", 1, |vm, this, a| {
        let (e, n) = (ends(vm, this)?, arg(vm, a, 0)?); let d = &dr!(vm); let (x, y) = (e.get(0).0, e.get(1).0); let top = common(d, x, y); if [x, y].iter().any(|&c| d.up(c).take_while(|&c| c != top).any(|c| !is_text(d, c))) { return dex(vm, "InvalidStateError", "The Range has partially selected a non-Text node."); } if matches!(type_of(d, n), 9..) { return dex(vm, "InvalidNodeTypeError", "The node provided is of an invalid type."); }
        let f = pulled(vm, this, false)?; if dr!(vm).n[n].first != NONE { replace_all(vm, n, NONE)?; } put_node(vm, &e, n)?; insert(vm, n, f, NONE)?; let (p, i) = beyond(vm, n, 0)?; set_ends(vm, &e, (p, i), (p, i + 1)); Ok(V::Undef) }),
    ("cloneRange", 0, |vm, this, _| { let e = ends(vm, this)?; Ok(range(vm, e.get(0), e.get(1))) }), ("detach", 0, |_, _, _| Ok(V::Undef)),
    ("toString", 0, |vm, this, _| { let e = ends(vm, this)?; let (a, b) = (e.get(0), e.get(1)); let d = &dr!(vm); if a.0 == b.0 && is_text(d, a.0) { let u = part(d.data(a.0), a.1, b.1); return Ok(V::Str(vm.h.units(&u))); } let mut u = vec![]; if is_text(d, a.0) { u = part(d.data(a.0), a.1, u32::MAX); } for n in whole(d, a, b) { if d.n[n].tag != 0 || is_text(d, n) { u.extend(d.text_of(n).text().encode_utf16()); } } if is_text(d, b.0) { u.extend(part(d.data(b.0), 0, b.1)); } Ok(V::Str(vm.h.units(&u))) }),
];

// ---------- lo seleccionado y los recorridos ----------
/// El rango de lo seleccionado en un documento (o en el último en el que se seleccionó): siempre el mismo objeto mientras no se cambie por otro.
fn of(vm: &mut Vm, a: A) -> R<Id> { let n = arg_opt(vm, a, 0)?; Ok(if n == NONE { dr!(vm).pick_doc } else { n }) }
pub fn pick(vm: &mut Vm, _: V, a: A) -> R { let doc = of(vm, a)?; let Some(e) = dr!(vm).pick_of(doc).map(|p| p.ends.clone()) else { return Ok(V::Null) }; if let Some(&v) = vm.d.picked.get(&doc) && ends(vm, v).is_ok_and(|x| Arc::ptr_eq(&x, &e)) { return Ok(v); } let p = vm.d.protos[&a!("#range")]; let v = wrap_range(vm, e, p); vm.d.picked.insert(doc, v); Ok(v) }
/// Si lo seleccionado va hacia atrás.
pub fn pick_back(vm: &mut Vm, _: V, a: A) -> R { let doc = of(vm, a)?; Ok(V::Bool(dr!(vm).pick_of(doc).is_some_and(|p| p.back))) }
pub fn put_pick(vm: &mut Vm, _: V, a: A) -> R { let mut doc = of(vm, a)?; let (v, back) = (vm.a(a, 1), vm.truthy(vm.a(a, 2))); if vm.a(a, 0).nullish() && !v.nullish() { let e = ends(vm, v)?; doc = dr!(vm).doc_of(e.get(0).0); } let e = if v.nullish() { vm.d.picked.remove(&doc); None } else { let e = ends(vm, v)?; vm.d.picked.insert(doc, v); Some((e, back)) }; let p = pg!(vm); if e.is_some() || p.dom.pick_of(doc).is_some() { p.stir += 1; } p.dom.pick(doc, e); Ok(V::Undef) }
pub fn trek(vm: &mut Vm, _: V, a: A) -> R { let n = arg(vm, a, 0)?; let t = dm!(vm).trek(n); let p = vm.p.object; Ok(host(vm, Host::Trek(t), p)) }
/// Por dónde va un recorrido, o moverlo.
pub fn trek_at(vm: &mut Vm, _: V, a: A) -> R {
    let t: Arc<Trek> = match vm.a(a, 0) { V::Obj(o) => match vm.h.k(o) { Kind::Host(h) => match &**h { Host::Trek(t) => t.clone(), _ => return Ok(V::Null) }, _ => return Ok(V::Null) }, _ => return Ok(V::Null) }; if a.n > 1 { let (n, k) = (arg(vm, a, 1)?, vm.truthy(vm.a(a, 2))); t.at.set(0, (n, k as u32)); return Ok(V::Undef); } let (n, k) = t.at.get(0); let l = vec![node(vm, n), V::Bool(k == 1)]; Ok(vm.array(l))
}
/// Pone las clases de los nodos que no son elementos, y las de los rangos.
pub fn init(vm: &mut Vm, np: O, cd: O, tx: O, el: O, dc: O) {
    vm.defs(cd, CHARS); vm.defs(cd, CHILD); vm.defs(cd, SIDES); vm.defs(tx, TEXT); vm.defs(el, NAMES); vm.defs(el, CHILD); vm.defs(el, SIDES); vm.defs(dc, DOCUMENT); let cs = vm.iface("CDATASection", Some(tx)); let pi = vm.iface("ProcessingInstruction", Some(cd)); vm.defs(pi, &[("get target", 0, node_name)]); let dt = vm.iface("DocumentType", Some(np)); vm.defs(dt, DOCTYPES); vm.defs(dt, CHILD); let at = vm.iface("Attr", Some(np)); vm.defs(at, ATTRS); let mm = vm.iface("MathMLElement", Some(el)); let xd = vm.iface("XMLDocument", Some(dc));
    let ab = vm.iface("AbstractRange", None); vm.defs(ab, ENDS); let class = |vm: &mut Vm, n: &str, f: Nf| { let (_, p) = vm.class(n, 0, f, Some(ab)); vm.tag(p, n); p }; let (rg, sr) = (class(vm, "Range", new_range), class(vm, "StaticRange", new_static)); vm.defs(rg, RANGE); for (k, p) in [(a!("#cdata"), cs), (a!("#pi"), pi), (a!("#doctype"), dt), (a!("#attr"), at), (a!("#math"), mm), (a!("#xml"), xd), (a!("#plain"), dc), (a!("#element"), el), (a!("#range"), rg), (a!("#static"), sr)] { vm.d.protos.insert(k, p); }
}
/// De qué clase es el objeto de un nodo que no es un elemento de HTML ni de los dibujos.
pub fn class_of(d: &Dom, n: Id) -> Option<Atom> { let x = &d.n[n]; Some(if x.tag == 0 { match x.kind { CDATA => a!("#cdata"), PI => a!("#pi"), DOCTYPE => a!("#doctype"), ATTR => a!("#attr"), _ => return None } } else if is!(x.tag, "#document") { if x.kind & PLAIN_DOC != 0 { a!("#plain") } else if x.kind & XML != 0 { a!("#xml") } else { return None } } else { match x.kind { MATH => a!("#math"), OTHER => a!("#element"), _ => return None } }) }
