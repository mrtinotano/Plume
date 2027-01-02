//! Las propiedades que reflejan un atributo: de qué clase es cada una, y cómo se lee y se escribe según HTML.
use super::dom::{dex, dm, dr, id, laid, pg, put_attr, rect, text};
use super::heap::*;
use super::{A, Vm};
use crate::html::{DOC, Dom};
use crate::util::*;
use crate::{a, is, net};
use std::collections::HashMap;
use std::sync::LazyLock;

/// `Clase tipo propiedad[:atributo][=de siempre[,tope de abajo,tope de arriba]][@palabras]`. Tipos: s texto, z texto en el que nada es vacío, o texto que puede no estar, u dirección, b sí o no, n entero, l entero que no baja de cero, p entero sin signo, q el mismo sin el cero, f el cero vale lo de siempre, c entre dos topes, d con decimales, k con decimales y mayor que cero, e una de varias palabras, x con reglas suyas.
const TABLE: &str = "Anchor s target download ping rel hreflang type coords charset name rev shape e referrerPolicy@ref u href|Area s alt coords shape target download ping rel hreflang type e referrerPolicy@ref u href b noHref|Base s target u href|Body z text link vLink aLink bgColor s background|BR s clear|Button e type@btype s name value formTarget b formNoValidate disabled u formAction e formEnctype@fenc formMethod@fmeth|Canvas p width=300 height=150|Data s value|Details b open s name|Dialog b open|Directory b compact|Div s align|DList b compact|Embed s type width height align name u src|FieldSet s name b disabled|Font z color s face size|Form s name target acceptCharset:accept-charset rel b noValidate u action e autocomplete@onoff enctype@enc encoding:enctype@enc method@meth|Frame s name scrolling frameBorder u src longDesc b noResize z marginHeight marginWidth|FrameSet s cols rows|Heading s align|HR s align color size width b noShade|Html s version|IFrame s name width height allow srcdoc sandbox align scrolling frameBorder e referrerPolicy@ref loading@lazy b allowFullscreen u src longDesc z marginHeight marginWidth|Image s alt srcset sizes useMap name align e crossOrigin@cors referrerPolicy@ref loading@lazy decoding@dec fetchPriority@fp u src lowsrc longDesc b isMap p hspace vspace x width height z border|Input e type@itype s name placeholder pattern min max step accept autocomplete alt dirName defaultValue:value formTarget align useMap b formNoValidate disabled readOnly required multiple switch defaultChecked:checked u src formAction e formEnctype@fenc formMethod@fmeth2 l maxLength minLength q size=20 x width height|Label s htmlFor:for|Legend s align|LI n value s type|Link s imageSrcset imageSizes rel rev type media integrity hreflang sizes nonce charset target e as@as crossOrigin@cors referrerPolicy@ref fetchPriority@fp b disabled u href|Map s name|Marquee e behavior@beh direction@way s bgColor height width p hspace scrollAmount=6 scrollDelay=85 vspace b trueSpeed|Menu b compact|Meta s name content httpEquiv:http-equiv charset media scheme|Meter x value min max low high optimum|Mod s dateTime u cite|Object s type name useMap width height align archive code standby codeType b declare p hspace vspace u data codeBase z border|OList n start=1 b reversed compact s type|OptGroup s label b disabled|Option b defaultSelected:selected disabled|Output s name|Paragraph s align|Param s name value type valueType|Pre n width|Progress k max=1 x value|Quote u cite|Script s type charset integrity nonce event htmlFor:for e crossOrigin@cors referrerPolicy@ref fetchPriority@fp b defer noModule u src|Select s name autocomplete b disabled multiple required p size|Slot s name|Source s type srcset sizes media u src p width height|Span|Style s type media nonce|Table s align border frame rules summary width z bgColor cellPadding cellSpacing|TableCaption s align|TableCol c span=1,1,1000 s align ch:char chOff:charoff vAlign width|TableCell c colSpan=1,1,1000 rowSpan=1,0,65534 s headers abbr align axis height width ch:char chOff:charoff vAlign e scope@scope b noWrap z bgColor|TableRow s align ch:char chOff:charoff vAlign z bgColor|TableSection s align ch:char chOff:charoff vAlign|Template e shadowRootMode@room b shadowRootDelegatesFocus shadowRootClonable shadowRootSerializable|TextArea s name placeholder autocomplete wrap dirName b disabled readOnly required f rows=2 cols=20 l maxLength minLength|Time s dateTime|Track e kind@kind s label srclang u src b default|UList b compact s type|Media e preload@pre crossOrigin@cors loading@lazy b autoplay loop controls defaultMuted:muted u src|Video p width height u poster b playsInline disablePictureInPicture|Element s id className:class slot o role ariaAtomic:aria-atomic ariaAutoComplete:aria-autocomplete ariaBrailleLabel:aria-braillelabel ariaBrailleRoleDescription:aria-brailleroledescription ariaBusy:aria-busy ariaChecked:aria-checked ariaColCount:aria-colcount ariaColIndex:aria-colindex ariaColIndexText:aria-colindextext ariaColSpan:aria-colspan ariaCurrent:aria-current ariaDescription:aria-description ariaDisabled:aria-disabled ariaExpanded:aria-expanded ariaHasPopup:aria-haspopup ariaHidden:aria-hidden ariaInvalid:aria-invalid ariaKeyShortcuts:aria-keyshortcuts ariaLabel:aria-label ariaLevel:aria-level ariaLive:aria-live ariaModal:aria-modal ariaMultiLine:aria-multiline ariaMultiSelectable:aria-multiselectable ariaOrientation:aria-orientation ariaPlaceholder:aria-placeholder ariaPosInSet:aria-posinset ariaPressed:aria-pressed ariaReadOnly:aria-readonly ariaRelevant:aria-relevant ariaRequired:aria-required ariaRoleDescription:aria-roledescription ariaRowCount:aria-rowcount ariaRowIndex:aria-rowindex ariaRowIndexText:aria-rowindextext ariaRowSpan:aria-rowspan ariaSelected:aria-selected ariaSetSize:aria-setsize ariaSort:aria-sort ariaValueMax:aria-valuemax ariaValueMin:aria-valuemin ariaValueNow:aria-valuenow ariaValueText:aria-valuetext|HTML s title lang accessKey nonce e dir@dir inputMode@mode enterKeyHint@hint autocapitalize@cap b inert autofocus x hidden draggable spellcheck translate autocorrect writingSuggestions tabIndex";
/// Las palabras de cada una, la que vale si no hay atributo (`-`: nada), la que vale si dice otra cosa, y las que se leen como otra.
const WORDS: &str = "ref;no-referrer no-referrer-when-downgrade same-origin origin strict-origin origin-when-cross-origin strict-origin-when-cross-origin unsafe-url;;;|cors;anonymous use-credentials;-;anonymous;|lazy;lazy eager;eager;eager;|dec;async sync auto;auto;auto;|fp;high low auto;auto;auto;|pre;none metadata auto;metadata;metadata;=auto|kind;subtitles captions descriptions chapters metadata;subtitles;metadata;|onoff;on off;on;on;|enc;application/x-www-form-urlencoded multipart/form-data text/plain;application/x-www-form-urlencoded;application/x-www-form-urlencoded;|fenc;application/x-www-form-urlencoded multipart/form-data text/plain;;application/x-www-form-urlencoded;|meth;get post dialog;get;get;|fmeth;get post dialog;;get;|fmeth2;get post;;get;|scope;row col rowgroup colgroup;;;|dir;ltr rtl auto;;;|as;fetch audio document embed font image manifest object report script sharedworker style track video worker xslt;;;|hint;enter done go next previous search send;;;|mode;none text tel url email numeric decimal search;;;|cap;none sentences words characters;;sentences;on=sentences off=none|beh;scroll slide alternate;scroll;scroll;|way;up right down left;left;left;|room;open closed;;;|itype;hidden text search tel url email password date month week time datetime-local number range color checkbox radio file submit image reset button;text;text;|btype;submit reset button;submit;submit;";
struct Words { l: Vec<&'static str>, none: Option<&'static str>, other: &'static str, same: Vec<(&'static str, &'static str)> }
pub(super) struct Rule { pub of: &'static str, pub name: &'static str, attr: String, k: Atom, ty: u8, def: f64, lo: f64, hi: f64, words: usize }
static WORD: LazyLock<Vec<(&str, Words)>> = LazyLock::new(|| WORDS.split('|').map(|e| { let p: Vec<&str> = e.split(';').collect(); (p[0], Words { l: p[1].split(' ').collect(), none: (p[2] != "-").then_some(p[2]), other: p[3], same: p.get(4).unwrap_or(&"").split(' ').filter_map(|w| w.split_once('=')).collect() }) }).collect());
pub(super) static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let mut out = vec![]; for l in TABLE.split('|') { let mut it = l.split(' '); let of = it.next().unwrap_or(""); let mut ty = b's'; for w in it {
        if w.len() == 1 { ty = w.as_bytes()[0]; continue; } let (w, e) = w.split_once('@').unwrap_or((w, "")); let (w, def) = w.split_once('=').unwrap_or((w, "")); let (name, attr) = w.split_once(':').map_or_else(|| (w, w.to_ascii_lowercase()), |(n, a)| (n, a.to_string())); let mut n = def.split(',').map(|v| v.parse().unwrap_or(if ty == b'l' { -1. } else { 0. }));
        out.push(Rule { of, name, k: atom(attr.as_bytes()), attr, ty, def: n.next().unwrap_or(0.), lo: n.next().unwrap_or(0.), hi: n.next().unwrap_or(0.), words: WORD.iter().position(|x| x.0 == e).unwrap_or(0) });
    } } out
});
const TOP: f64 = i32::MAX as f64;

/// Un entero como lo lee HTML: blancos, un signo y cifras; lo que venga después da igual.
fn int(s: &[u8]) -> Option<f64> { let s = s.trim_ascii_start(); let (neg, s) = match s.first()? { b'-' => (true, &s[1..]), b'+' => (false, &s[1..]), _ => (false, s) }; let e = s.iter().position(|c| !c.is_ascii_digit()).unwrap_or(s.len()); let v: f64 = std::str::from_utf8(&s[..e]).ok()?.parse().ok()?; Some(if neg && v != 0. { -v } else { v }) }
/// Un número con decimales, igual; si no cabe, no vale.
pub fn real(s: &[u8]) -> Option<f64> {
    let s = s.trim_ascii_start(); let digits = |mut i: usize| { while s.at(i).is_ascii_digit() { i += 1; } i }; let sign = matches!(s.first()?, b'-' | b'+') as usize; let a = digits(sign); let mut e = a; if s.at(a) == b'.' { let b = digits(a + 1); if b > a + 1 || a > sign { e = b; } } if e == sign || (e == sign + 1 && a == sign) { return None; }
    if s.at(e) | 32 == b'e' { let k = e + 1 + matches!(s.at(e + 1), b'-' | b'+') as usize; let b = digits(k); if b > k { e = b; } } let t = std::str::from_utf8(&s[sign..e]).ok()?; let v: f64 = t.parse().ok()?; let v = if s[0] == b'-' { -v } else { v }; v.is_finite().then_some(if v == 0. { 0. } else { v })
}
/// Lo que marca un `<meter>`: mínimo, máximo, valor, bajo, alto y óptimo, ya en su sitio.
pub fn gauge(d: &Dom, n: Id) -> [f64; 6] {
    let g = |k: Atom| d.attr_opt(n, k).and_then(real); let lo = g(a!("min")).unwrap_or(0.); let hi = g(a!("max")).unwrap_or(1.).max(lo); let v = g(a!("value")).unwrap_or(0.).clamp(lo, hi); let low = g(a!("low")).unwrap_or(lo).clamp(lo, hi); let high = g(a!("high")).unwrap_or(hi).clamp(low, hi); [lo, hi, v, low, high, g(a!("optimum")).unwrap_or((lo + hi) / 2.).clamp(lo, hi)]
}
/// Lo que dice un atributo que hereda quien no lo tiene.
fn handed(d: &Dom, n: Id, k: Atom, f: impl Fn(&[u8]) -> Option<bool>) -> Option<bool> { d.up(n).filter_map(|c| d.attr_opt(c, k)).find_map(f) }

fn rule(vm: &Vm) -> &'static Rule { &RULES[vm.magic.idx().unwrap_or(0) as usize] }
fn get(vm: &mut Vm, this: V, _: A) -> R {
    let r = rule(vm); let n = id(vm, this)?; let p = pg!(vm); let v = p.dom.attr_opt(n, r.k); let num = |f: fn(f64) -> bool| V::Num(v.and_then(int).filter(|&v| f(v)).unwrap_or(r.def));
    Ok(match r.ty {
        b's' | b'z' => V::Str(vm.h.bstr(v.unwrap_or(b""))), b'o' => match v { Some(v) => V::Str(vm.h.bstr(v)), None => V::Null }, b'b' => V::Bool(v.is_some()),
        b'n' => num(|v| v.abs() <= TOP || v == -TOP - 1.), b'l' | b'p' => num(|v| (0. ..=TOP).contains(&v)), b'q' | b'f' => num(|v| (1. ..=TOP).contains(&v)), b'c' => V::Num(v.and_then(int).filter(|&v| v >= 0.).map_or(r.def, |v| v.clamp(r.lo, r.hi))),
        b'd' => V::Num(v.and_then(real).unwrap_or(r.def)), b'k' => V::Num(v.and_then(real).filter(|&v| v > 0.).unwrap_or(r.def)),
        b'u' => { let d = p.dom.doc_of(n); let page = || p.url_of(d).to_string(); let own = matches!(r.name, "action" | "formAction"); let s = match v { None | Some(b"") if own => page(), None => String::new(), Some(v) => { let u = net::link(p.base_of(d), v, p.cs_of(d), true); if !u.is_empty() { u } else if v.trim_ascii().is_empty() { p.base_of(d).split('#').next().unwrap_or("").into() } else { v.text() } } }; vm.new_str(&s) }
        b'e' => { let w = &WORD[r.words].1; match v { None => match w.none { Some(s) => vm.new_str(s), None => V::Null }, Some(v) => { let s = w.l.iter().find(|x| x.as_bytes().eq_ignore_ascii_case(v)).copied().or_else(|| w.same.iter().find(|x| x.0.as_bytes().eq_ignore_ascii_case(v)).map(|x| x.1)).unwrap_or(w.other); vm.new_str(s) } } }
        _ => return odd(vm, r, n)
    })
}
/// Las que tienen reglas suyas.
fn odd(vm: &mut Vm, r: &Rule, n: Id) -> R {
    let d = &dr!(vm); let v = d.attr_opt(n, r.k); let t = d.n[n].tag;
    Ok(match (r.of, r.name) {
        ("Meter", k) => { let i = ["min", "max", "value", "low", "high", "optimum"].iter().position(|x| *x == k).unwrap_or(0); V::Num(gauge(d, n)[i]) }
        ("Progress", _) => { let top = d.attr_opt(n, a!("max")).and_then(real).filter(|&v| v > 0.).unwrap_or(1.); V::Num(v.and_then(real).unwrap_or(0.).clamp(0., top)) }
        (_, "width" | "height") => { let w = r.name == "width"; if laid(vm).lay.box_of(n).is_some() { let b = rect(vm, n); return Ok(V::Num(b[if w { 2 } else { 3 }].round())); } let p = pg!(vm); if is!(t, "input") { return Ok(V::Num(0.)); } V::Num(p.dom.attr_opt(n, r.k).and_then(int).filter(|v| (0. ..=TOP).contains(v)).unwrap_or_else(|| p.im.get_of(&p.dom, n).map_or(0., |i| if w { i.w } else { i.h } as f64))) }
        (_, "hidden") => match v { Some(v) if ieq(v, b"until-found") => vm.new_str("until-found"), v => V::Bool(v.is_some()) },
        (_, "draggable") => V::Bool(match v { Some(v) if ieq(v, b"true") => true, Some(v) if ieq(v, b"false") => false, _ => is!(t, "img") || (is!(t, "a") && d.has(n, a!("href"))) }),
        (_, "spellcheck") => V::Bool(handed(d, n, r.k, |v| if v.is_empty() || ieq(v, b"true") { Some(true) } else if ieq(v, b"false") { Some(false) } else { None }).unwrap_or(true)),
        (_, "translate") => V::Bool(handed(d, n, r.k, |v| if v.is_empty() || ieq(v, b"yes") { Some(true) } else if ieq(v, b"no") { Some(false) } else { None }).unwrap_or(true)),
        (_, "autocorrect") => V::Bool(!(is!(t, "input") && d.attr_opt(n, a!("type")).is_some_and(|t| [&b"url"[..], b"email", b"password"].iter().any(|x| ieq(t, x)))) && !v.is_some_and(|v| ieq(v, b"off"))),
        (_, "writingSuggestions") => { let on = handed(d, n, r.k, |v| Some(!ieq(v, b"false"))).unwrap_or(true); vm.new_str(if on { "true" } else { "false" }) }
        _ => V::Num(v.and_then(int).filter(|v| v.abs() <= TOP || *v == -TOP - 1.).unwrap_or(if is!(t, "input" | "button" | "select" | "textarea" | "iframe" | "summary") || (is!(t, "a" | "area" | "link") && d.has(n, a!("href"))) { 0. } else { -1. }))
    })
}
fn set(vm: &mut Vm, this: V, a: A) -> R {
    let r = rule(vm); let n = id(vm, this)?; let v = vm.a(a, 0); let mut num = |vm: &mut Vm, s: f64| vm.text(V::Num(s)).map(Some);
    let s = match r.ty {
        b'z' if v == V::Null => Some(String::new()), b'o' if v.nullish() => None, b'e' if WORD[r.words].1.none.is_none() && v.nullish() => None, b'b' => vm.truthy(v).then(String::new), b'n' => { let v = vm.to_i32(v)?; num(vm, v as f64)? }
        b'l' => { let v = vm.to_i32(v)?; if v < 0 { return dex(vm, "IndexSizeError", &format!("Failed to set the '{}' property: The value provided ({v}) is negative.", r.name)); } num(vm, v as f64)? }
        b'p' | b'q' | b'f' | b'c' => { let v = vm.to_i32(v)?; if v == 0 && r.ty == b'q' { return dex(vm, "IndexSizeError", &format!("Failed to set the '{}' property: The value provided is 0, which is an invalid size.", r.name)); } num(vm, if v < 0 || (v == 0 && r.ty == b'f') { r.def } else { v as f64 })? }
        b'd' | b'k' => real_set(vm, r, v)?, b'x' => match (r.of, r.name) {
            ("Meter" | "Progress", _) => real_set(vm, r, v)?, (_, "width" | "height") => { let v = vm.to_i32(v)?; num(vm, v.max(0) as f64)? }
            (_, "hidden") => if matches!(v, V::Str(_)) && { let s = vm.text(v)?; s.eq_ignore_ascii_case("until-found") } { Some("until-found".into()) } else { (vm.truthy(v) && !matches!(v, V::Num(x) if x.is_nan())).then(String::new) }, (_, "draggable" | "spellcheck") => Some(vm.truthy(v).to_string()), (_, "translate") => Some(if vm.truthy(v) { "yes" } else { "no" }.into()), (_, "autocorrect") => Some(if vm.truthy(v) { "on" } else { "off" }.into()), (_, "tabIndex") => { let v = vm.to_i32(v)?; num(vm, v as f64)? } _ => Some(text(vm, a, 0)?) },
        _ => Some(text(vm, a, 0)?)
    };
    if (r.ty == b'k' || r.ty == b'd') && s.is_none() { return Ok(V::Undef); } let k = dm!(vm).name(r.attr.as_bytes()); put_attr(vm, n, k, s.as_deref())?; Ok(V::Undef)
}
fn real_set(vm: &mut Vm, r: &Rule, v: V) -> R<Option<String>> { let v = vm.to_num(v)?; if !v.is_finite() { return vm.te(&format!("Failed to set the '{}' property: The provided double value is non-finite.", r.name)); } if r.ty == b'k' && v <= 0. { return Ok(None); } vm.text(V::Num(v)).map(Some) }

impl Vm {
    /// Pone las de cada clase en su prototipo.
    pub(super) fn mirrors(&mut self, by: &HashMap<&str, O>) { for (i, r) in RULES.iter().enumerate() { if let Some(&p) = by.get(r.of) { let m = K::of(i); let (g, s) = (self.func(&format!("get {}", r.name), 0, get, false, m), self.func(&format!("set {}", r.name), 1, set, false, m)); let (k, acc) = (self.h.atom(r.name), self.h.alloc(accessor(V::Obj(g), V::Obj(s)), None)); self.h.put(p, k, V::Obj(acc), ACC | CF | E); } } }
}
#[cfg(test)] #[test] fn numeros_de_atributos() {
    for (s, v) in [("7", Some(7.)), (" \n+12px", Some(12.)), ("-0", Some(0.)), ("\u{b}7", None), ("", None), ("-", None), ("1.5", Some(1.)), ("4294967296", Some(4294967296.))] { assert_eq!(int(s.as_bytes()), v, "{s:?}"); }
    for (s, v) in [("1.", Some(1.)), (".5", Some(0.5)), (".", None), ("-.5e1", Some(-5.)), ("1e", Some(1.)), ("1.e2", Some(100.)), ("1.8e308", None), ("+", None), ("1 e2", Some(1.)), ("1E-2", Some(0.01)), ("x", None)] { assert_eq!(real(s.as_bytes()), v, "{s:?}"); } assert!(RULES.len() > 300); let _ = DOC;
}
