//! Pruebas de la página vista desde JavaScript, sin ventana ni red: las respuestas salen de una lista.
use super::Vm;
use super::tests::ev;
use super::web::{self, Req};
use crate::css::Env;
use crate::net::{Request, Response};
use crate::html::DOC;
use crate::page::Page;
use crate::util::{Id, NONE};
use std::time::{Duration, Instant};

pub type Slot = Option<Box<Page>>;
pub fn load(html: &str) -> Slot { load_at("https://prueba.test/dir/pag.html?a=1#x", html) }
pub fn load_at(url: &str, html: &str) -> Slot { let mime = if !html.starts_with("<?xml") { "text/html" } else if html.contains("<svg") && !html.contains("<html") { "image/svg+xml" } else { "application/xhtml+xml" }; let mut p = Some(Box::new(Page::of(crate::html::parse_as(html.as_bytes().to_vec(), url, mime), url, Env { s: 1., vw: 800., vh: 600., rem: 0., paper: false, cq: [0.; 2] }))); Page::boot(&mut p, vec![]); Page::js(&mut p, |v| v.d.live = true); p }
/// Hace andar la página hasta que no le quede nada que hacer (o pase el tiempo). Devuelve lo que ha pedido, resumido.
fn drive(p: &mut Slot, net: &[(&str, &str)], ms: u64) -> String {
    let (t0, mut asked) = (Instant::now(), vec![]);
    while t0.elapsed() < Duration::from_millis(ms) {
        let Some(l) = Page::js(p, |v| { v.pump(Duration::from_millis(20)); std::mem::take(&mut v.d.req) }) else { break }; let mut reqs: Vec<(u32, Req)> = l.into_iter().map(|r| (0, r)).collect(); super::crew::turn(p, 8, &mut reqs, &mut vec![]); let wake = p.iter().flat_map(|p| p.all()).filter_map(|(_, v)| web::wake(v)).min(); let idle = reqs.is_empty();
        for (who, r) in reqs { match r { Req::Save(..) | Req::See | Req::Mark(..) | Req::Copy(_) | Req::Nag(_) | Req::Full(_) | Req::Tie(_) | Req::Note(_) | Req::Print(_) => {} Req::Say(n, op, b) => asked.push(format!("dice {n} {op} {}", b.escape_ascii())),
            Req::Get(g) => { let hit = net.iter().find(|n| g.url.ends_with(n.0)); let r = Response { url: g.url.clone(), body: hit.map_or(vec![], |h| h.1.as_bytes().to_vec()), status: if hit.is_some() { 200 } else { 404 }, ctype: "text/plain".into(), heads: vec![("x-prueba".into(), format!("{} {}", g.method, String::from_utf8_lossy(&g.body)))], req: Request { url: g.url.clone(), ..Default::default() }, ..Default::default() }; Page::vm(p, who, |v| v.native_top(|v| web::arrived(v, g.id, r))); }
            Req::Go(u, k) => asked.push(format!("ir {k} {u}")), Req::Grip(n) => asked.push(format!("coger {n}")), Req::Finger(how, d, _) => asked.push(format!("dedo {how} {d}")), Req::Move(n) => asked.push(format!("mover {n}")), Req::Roll(n) => { Page::js(p, |v| { let e = super::dom::node(v, n); v.hook("scroll", vec![e]); }); } Req::Push(u, ..) => asked.push(format!("push {u}")), Req::Send(f, b) => { let l = p.as_mut().unwrap().form_data(f, b); let l: Vec<_> = l.into_iter().map(|x| (x.0, x.1)).collect(); asked.push(format!("enviar {l:?}")); } Req::Act(..) => asked.push("actuar".into()), Req::Scroll => asked.push("scroll".into()), Req::Focus(_) => asked.push("foco".into()), Req::Pass(n) => asked.push(format!("tecla {n}")), Req::Mail(to, _, want, s) => asked.push(format!("carta {to} {want} {s}")), Req::Steer(to, _, u) => asked.push(format!("llevar {to} {u}")), Req::Wheel(d, m) => asked.push(format!("rueda {d} {m}")), Req::Ext(..) | Req::Done(..) | Req::Menu(_) => {}
        } }
        if idle { match wake { None => break, Some(d) => std::thread::sleep(d.min(Duration::from_millis(20))) } }
    }
    asked.join(", ")
}
/// Varios `import()` a la vez que comparten módulos: ninguno se ejecuta antes que lo que necesita. Y lo que se crea con `new Function` o `eval` importa desde donde está quien lo crea.
#[test]
fn modulos_a_la_vez() {
    let mut p = load("<script>window.O = [];</script><script type=module src=/m/uno.js></script>"); let l = [("/m/uno.js", "import './base.js'; Promise.all(['a', 'b', 'c'].map(k => import(`./${k}.js`))).then(l => O.push(l.map(m => m.v).join())); new Function('return import(\"./d.js\")')().then(m => O.push(m.v)); (0, eval)('import(\"./e.js\")').then(m => O.push(m.v))"), ("/m/base.js", "import { f } from './hondo.js'; f()"), ("/m/hondo.js", "import * as r from './fondo.js'; export const f = () => r.g()"), ("/m/fondo.js", "O.push('fondo'); export const g = () => 1"),
        ("/m/a.js", "import * as r from './hondo.js'; import { w } from './otro.js'; export const v = 'a' + r.f() + w"), ("/m/b.js", "import { w } from './otro.js'; export const v = 'b' + w"), ("/m/c.js", "import { v as x } from './b.js'; import { f } from './hondo.js'; export const v = 'c' + x + f()"), ("/m/otro.js", "import * as r from './hondo.js'; export const w = 'o' + r.f()"), ("/m/d.js", "export const v = 'd'"), ("/m/e.js", "export const v = 'e'")];
    drive(&mut p, &l, 1500); assert_eq!((pev(&mut p, "O.sort().join('|')").as_str(), log(&mut p).as_str()), ("a1o1,bo1,cbo11|d|e|fondo", ""));
}
/// Escribir en la propia página (`contenteditable`): letras, párrafos, cursor, borrar, aspecto, listas, pegar y deshacer.
#[test]
fn escribir_en_la_pagina() {
    // Lo que hace la persona: letras sueltas, teclas entre «» (con C- y S- delante) y lo que pega, entre «=» y «».
    fn hands(p: &mut Slot, s: &str) {
        let mut it = s.chars().peekable(); let mut tell = |hook: &str, strs: &[&str], nums: &[f64]| { Page::js(p, |v| v.native_top(|v| web::tell(v, hook, None, strs, nums))); drive(p, &[], 200); };
        while let Some(c) = it.next() {
            if c != '«' { let s = c.to_string(); tell("key", &[&s, "K"], &[c as u32 as f64, 0., 99., 0.]); tell("typed", &[&s], &[]); continue; } let mut k = String::new(); for c in it.by_ref() { if c == '»' { break; } k.push(c); } if let Some(s) = k.strip_prefix('=') { tell("paste", &[s], &[]); continue; }
            let mut m = 0; let mut n = &k[..]; while let Some((a, b)) = n.split_once('-') { m |= if a == "C" { 1 } else { 2 }; n = b; } tell("key", &[n, n], &[13., m as f64, 99., 0.]);
        }
    }
    let run = |html: &str, at: &str, s: &str| { let mut p = load(&format!("<style>p, div, li, h1 {{ margin: 0; font: 16px/20px Arial }}</style><div id=e contenteditable style='width:300px'>{html}</div>")); pev(&mut p, &format!("e.focus(); {at}; 0")); hands(&mut p, s); (pev(&mut p, "e.innerHTML"), pev(&mut p, "(s => s.rangeCount ? [s.anchorNode.data ?? s.anchorNode.localName, s.anchorOffset, s.focusOffset].join() : '')(getSelection())"), log(&mut p)) };
    let set = |q: &str, i: u32| format!("getSelection().collapse(document.querySelector('{q}').firstChild, {i})"); let mut bad = vec![];
    for (html, at, s, w, c) in [
        ("", String::new(), "hola", "hola", "hola,4,4"), ("", String::new(), "a b ", "a b&nbsp;", "a b\u{a0},4,4"), ("", String::new(), "a b c", "a b c", "a b c,5,5"),
        ("<p>abcdef</p>", set("p", 3), "«Enter»", "<p>abc</p><p>def</p>", "def,0,0"), ("<p>abc</p>", set("p", 3), "«Enter»x", "<p>abc</p><p>x</p>", "x,1,1"), ("<p>a<b>bcd</b>e</p>", "getSelection().collapse(document.querySelector('b').firstChild, 1)".into(), "«Enter»", "<p>a<b>b</b></p><p><b>cd</b>e</p>", "cd,0,0"),
        ("<p>abc</p><p>def</p>", set("p+p", 0), "«Backspace»", "<p>abcdef</p>", "abc,3,3"), ("<p>abc</p><p>def</p>", set("p", 3), "«Delete»", "<p>abcdef</p>", "abc,3,3"), ("<p>abc</p><p>def</p>", set("p", 1), "«S-ArrowDown»«Backspace»", "<p>aef</p>", "a,1,1"),
        ("<p>a</p>", set("p", 1), "«Backspace»", "<p><br></p>", "p,0,0"), ("<p>uno dos tres</p>", set("p", 12), "«C-Backspace»", "<p>uno dos&nbsp;</p>", "uno dos\u{a0},8,8"), ("<p>a👍🏽b</p>", set("p", 5), "«Backspace»", "<p>ab</p>", "ab,1,1"),
        ("<p>abc</p>", set("p", 1), "«S-Enter»", "<p>a<br>bc</p>", "bc,0,0"), ("<p>abc</p>", set("p", 3), "«S-Enter»x", "<p>abc<br>x</p>", "x,1,1"), ("<ul><li>uno</li></ul>", set("li", 3), "«Enter»dos«Enter»«Enter»x", "<ul><li>uno</li><li>dos</li></ul><div>x</div>", "x,1,1"),
        ("<p>abcd</p>", set("p", 1), "«S-ArrowRight»«S-ArrowRight»«C-b»", "<p>a<b>bc</b>d</p>", "bc,0,2"), ("<p>a<b>bc</b>d</p>", "getSelection().setBaseAndExtent(document.querySelector('b').firstChild, 0, document.querySelector('b').firstChild, 1)".into(), "«C-b»", "<p>ab<b>c</b>d</p>", "b,0,1"), ("<p>a</p>", set("p", 1), "«C-i»b«C-i»c", "<p>a<i>b</i>c</p>", "c,1,1"),
        ("<p>ab</p>", set("p", 1), "«=x y\nz»", "<p>ax y</p><p>zb</p>", "zb,1,1"), ("<p>ab</p>", set("p", 2), "cd«C-z»", "<p>ab</p>", "ab,2,2"), ("<p>ab</p>", set("p", 2), "cd«C-z»«C-y»", "<p>abcd</p>", "abcd,4,4"),
        ("<p>ab</p><p>cd</p>", set("p", 0), "«ArrowDown»«End»x«Home»y«ArrowUp»«C-Home»z", "<p>zab</p><p>ycdx</p>", "zab,1,1"), ("<p>ab</p>", set("p", 0), "«C-a»x", "<p>x</p>", "x,1,1"), ("ab", "getSelection().collapse(e.firstChild, 1)".into(), "«Enter»", "a<div>b</div>", "b,0,0"), ("", String::new(), "«Enter»x", "<div><br></div><div>x</div>", "x,1,1"),
        ("<p>uno <span contenteditable=false>@ana</span> dos</p>", "getSelection().collapse(document.querySelector('span').nextSibling, 0)".into(), "«Backspace»", "<p>uno&nbsp; dos</p>", ""),
    ] { let r = run(html, &at, s); if r.0 != w || (!c.is_empty() && r.1 != c) || !r.2.is_empty() { bad.push(format!("{html} {s}\n     da {} [{}] {}\n quería {w} [{c}]", r.0, r.1, r.2)); } }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    // Lo que ve la página: el orden de los avisos, y que pueda decir que no.
    let mut p = load("<div id=e contenteditable>ab</div><p id=q>uno<b>dos</b>tres</p><script>window.O = []; for (const k of ['keydown', 'keypress', 'beforeinput', 'textInput', 'input', 'paste', 'copy', 'cut']) e.addEventListener(k, v => { O.push(k + (v.inputType ? ':' + v.inputType + ':' + v.data + ':' + v.getTargetRanges().map(r => [r.startOffset, r.endOffset]) : '')); if (window.no === k) v.preventDefault(); }); e.focus(); getSelection().collapse(e.firstChild, 2);</script>");
    drive(&mut p, &[], 300); hands(&mut p, "c«Backspace»"); assert_eq!(pev(&mut p, "O.splice(0).join(' ')"), "keydown keypress beforeinput:insertText:c:2,2 textInput input:insertText:c: keydown beforeinput:deleteContentBackward:null:2,3 input:deleteContentBackward:null:");
    pev(&mut p, "no = 'keydown'"); hands(&mut p, "x"); pev(&mut p, "no = 'beforeinput'"); hands(&mut p, "y"); pev(&mut p, "no = 'paste'"); hands(&mut p, "«=z»"); assert_eq!(pev(&mut p, "e.innerHTML + ' ' + O.splice(0).join(' ')"), "ab keydown keydown keypress beforeinput:insertText:y:2,2 paste");
    // Órdenes a la antigua, y trozos de documento.
    for (q, w) in [("(no = 0, document.execCommand('insertText', false, 'z'), document.execCommand('insertHTML', false, '<i>w</i>'), e.innerHTML)", "abz<i>w</i>"), ("(document.execCommand('selectAll'), document.execCommand('bold'), [e.innerHTML, document.queryCommandState('bold')].join())", "<b>abz</b><i><b>w</b></i>,true"), ("(document.execCommand('undo'), e.innerHTML)", "abz<i>w</i>"),
        ("(r => { r.setStart(q.firstChild, 1); r.setEnd(q.lastChild, 2); const s = [r.toString(), r.commonAncestorContainer.id, r.intersectsNode(q.children[0]), r.comparePoint(q, 0)], f = r.cloneContents(), d = document.createElement('p'); d.append(f); s.push(d.innerHTML); r.deleteContents(); s.push(q.innerHTML, r.collapsed, r.startOffset); return s.join('|'); })(document.createRange())", "nodostr|q|true|-1|no<b>dos</b>tr|ues|true|1"),
        ("(r => { q.innerHTML = 'abcd'; r.setStart(q.firstChild, 1); r.setEnd(q.firstChild, 3); r.surroundContents(document.createElement('u')); const b = r.getBoundingClientRect(); return [q.innerHTML, b.width > 5, b.height > 5, r.getClientRects().length].join('|'); })(document.createRange())", "a<u>bc</u>d|true|true|1"),
        ("(s => { s.selectAllChildren(q); s.collapseToStart(); s.modify('extend', 'forward', 'word'); return [s.toString(), s.type, s.direction, s.containsNode(q.firstChild), s.getRangeAt(0) === s.getRangeAt(0)].join(); })(getSelection())", "abcd,Range,forward,true,true"),
    ] { assert_eq!(pev(&mut p, q), w, "{q}"); } assert_eq!(log(&mut p), "");
}
/// Estilos calculados que antes salían vacíos, relojes de la carga y el sitio del texto bajo un punto.
#[test]
fn estilos_calculados() {
    let mut p = load("<style>#a{white-space:pre-wrap;flex:2 1 30px;align-items:center;border:2px dashed red;border-radius:4px;text-transform:uppercase;margin:1px auto 3px;width:100px;grid-area:x;container-type:inline-size;-webkit-line-clamp:3}</style><body style='margin:0'><div id=a>hola</div><p id=t style='margin:0;font:20px sans-serif'>uno dos</p>"); drive(&mut p, &[], 300);
    for (q, w) in [
        ("['whiteSpace','flex','alignItems','borderTopStyle','borderRadius','textTransform','gridArea','containerType','justifyContent','direction','textAlign','clipPath'].map(k => getComputedStyle(a)[k]).join('|')", "pre-wrap|2 1 30px|center|dashed|4px|uppercase|x|inline-size|normal|ltr|start|none"),
        ("getComputedStyle(a).borderWidth + ' ' + getComputedStyle(a).padding + ' ' + getComputedStyle(a).marginBottom + ' ' + (parseFloat(getComputedStyle(a).marginLeft) > 50)", "2px 0px 3px true"),
        ("(s => s.length > 150 && [...s].every(k => typeof k === 'string') && s.getPropertyValue(s[0]) !== '')(getComputedStyle(a))", "true"),
        ("(t => [Number.isInteger(t.navigationStart), t.domInteractive >= t.navigationStart, t.loadEventEnd >= t.domContentLoadedEventEnd, performance.getEntriesByType('navigation')[0].loadEventEnd > 0].join())(performance.timing)", "true,true,true,true"),
        ("(() => { const r = t.getBoundingClientRect(), c = document.caretRangeFromPoint(r.left + 1, r.top + 10), q = document.caretPositionFromPoint(r.left + 300, r.top + 10); return [c.startContainer === t.firstChild, c.startOffset, q.offset].join() })()", "true,0,7"),
        ("(() => { const e = document.createElement('i'); e.id = 'u'; e.title = 'd'; const l = e.attributes, r = [l === e.attributes, l.length, l[1].name, l.id.value, [...l].map(a => a.name) + '', Object.keys(l).length, '5' in l, Array.from(l).length]; while (l.length) e.removeAttributeNode(l[0]); return r.concat(l.length, e.outerHTML).join('|') })()", "true|2|title|u|id,title|2|false|2|0|<i></i>"),
        ("(() => { const s = document.createElement('style'); s.textContent = '@layer a, b; @layer a { .rv { display:flex; color:rgb(1,2,3) } } @layer b { .rv { display:none; color:red } .rx { display:revert-layer; color:rgb(9,9,9) } .ry { display:revert } }'; document.head.append(s); const e = document.createElement('div'); document.body.append(e); const l = ['rv', 'rv rx', 'rv ry'].map(c => { e.className = c; return getComputedStyle(e).display + getComputedStyle(e).color; }); s.remove(); e.remove(); return l.join('|') })()", "nonergb(255, 0, 0)|flexrgb(9, 9, 9)|blockrgb(255, 0, 0)"),
        ("(() => { const e = document.createElement('div'); e.style.fontSize = '20px'; e.innerHTML = '<svg width=\"1em\" height=\"2em\" style=\"font-size:30px\" viewBox=\"0 0 1 1\"><linearGradient gradientUnits=\"x\"/></svg><svg width=\"1rem\" height=\"7\"></svg>'; document.body.append(e); const [a, b] = e.children, r = [a.getBoundingClientRect(), b.getBoundingClientRect()]; const o = [r[0].width, r[0].height, r[1].width, r[1].height, e.innerHTML.match(/viewBox|<linearGradient gradientUnits/g).join(), a.getAttribute('viewBox'), a.getAttributeNames().join(), a.firstChild.tagName].join('|'); e.remove(); return o })()", "30|60|16|7|viewBox,<linearGradient gradientUnits|0 0 1 1|width,height,style,viewBox|linearGradient"),
        ("(() => { const s = document.createElement('style'); s.textContent = '.rt, .rt * { all:unset; display:revert } .ru { margin:9px; all:revert }'; document.head.append(s); const e = document.createElement('div'); e.className = 'rt'; e.innerHTML = '<style></style><p class=ru><span></span></p><h1></h1>'; document.body.append(e); const f = q => { const c = getComputedStyle(e.querySelector(q)); return c.display + c.marginTop; }; const o = [f('style'), f('p'), f('span'), f('h1')].join('|'); s.remove(); e.remove(); return o })()", "none0px|block16px|inline0px|block0px"),
        ("(() => { const e = document.createElement('div'); e.innerHTML = '<style>.zz{display:grid!important}</style><details><summary>a</summary><ul class=zz><li>x</ul></details><div style=\"display:flex;flex-direction:column\"><p style=\"flex:1;overflow:auto;margin:0;line-height:18px\">a<br>b</p></div><svg width=20 height=10 viewBox=\"0 0 200 100\" style=\"width:auto;height:auto\"></svg><i style=\"clip-path:circle(9px);filter:blur(1px);mix-blend-mode:screen;clip:rect(0 0 0 0)\"></i>'; document.body.append(e); const [u, p, s, i] = e.querySelectorAll('ul,p,svg,i'), c = getComputedStyle(i), r = [getComputedStyle(u).display, p.offsetHeight, getComputedStyle(p).flex, s.getBoundingClientRect().width, c.clipPath, c.filter, c.mixBlendMode]; e.remove(); return r + ''; })()", "none,36,1 1 0%,20,circle(9px),blur(1px),screen"),
        ("(() => { const e = document.createElement('div'); document.body.append(e); const r = e.attachShadow({ mode: 'open' }), s = new CSSStyleSheet, t = new CSSStyleSheet; s.replaceSync('b{width:7px;display:block}'); r.innerHTML = '<b>x</b>'; r.adoptedStyleSheets = [t]; r.adoptedStyleSheets.unshift(s); const w = r.firstChild.offsetWidth; r.adoptedStyleSheets.splice(0, 1); const n = r.adoptedStyleSheets.length + getComputedStyle(r.firstChild).width; e.remove(); return w + ' ' + n; })()", "7 1auto"),
        ("(() => { const h = document.createElement('html'), b = document.createElement('body'), o = document.documentElement; b.innerHTML = '<p id=nuevo style=\"height:50px\">x'; h.append(document.createElement('head'), b); o.remove(); document.append(h); const r = [document.body === b, nuevo.getBoundingClientRect().height, document.documentElement.scrollHeight > 0]; h.remove(); document.append(o); return r.concat(document.body.contains(a)).join() })()", "true,50,true,true"),
        ("(f => [f(async function* () {}), f(function* () {})].join())(g => { const p = Object.getPrototypeOf(g).prototype; return p.constructor === Object.getPrototypeOf(g) && Object.getPrototypeOf(g.prototype) === p })", "true,true"),
    ] { assert_eq!(pev(&mut p, q), w, "{q}"); }
}
/// Un guion «async» del documento no se adelanta a los que van antes que él, aunque llegue primero.
#[test]
fn async_no_se_adelanta() {
    let mut p = load("<script>window.O = [];</script><script src=/lento.js></script><script async src=/a.js></script><script src=/otro.js></script>"); let l: Vec<Req> = Page::js(&mut p, |v| { v.pump(Duration::from_millis(30)); std::mem::take(&mut v.d.req) }).unwrap(); let id = |u: &str| l.iter().find_map(|r| if let Req::Get(g) = r { g.url.ends_with(u).then_some(g.id) } else { None }).unwrap();
    for (u, s) in [("/a.js", "O.push('a')"), ("/otro.js", "O.push('otro')"), ("/lento.js", "O.push('lento'); { const s = document.createElement('script'); s.textContent = 'O.push(1)'; document.head.append(s); }")] { let r = Response { status: 200, url: format!("https://prueba.test{u}"), body: s.into(), heads: vec![], ctype: "text/javascript".into(), ..Default::default() }; Page::js(&mut p, |v| { v.native_top(|v| web::arrived(v, id(u), r)); v.pump(Duration::from_millis(30)); }); }
    drive(&mut p, &[], 200); let o = pev(&mut p, "O.join()"); assert!(o.starts_with("lento,1") && o.len() == "lento,1,otro,a".len(), "{o}");
}
/// Lo que llega a trozos: `fetch`, `XMLHttpRequest`, `EventSource` y `WebSocket`, con la red en manos de la prueba.
#[test]
fn conexiones_abiertas() {
    let mut p = load("<script>window.O = []; const say = (...a) => O.push(a.join(' '));
        fetch('/f').then(async r => { say('cabeceras', r.status); const c = r.clone(), l = []; for await (const b of r.body) l.push(new TextDecoder().decode(b)); say('fetch', l.join('+')); say('copia', await c.text()); });
        const x = new XMLHttpRequest; x.open('GET', '/x'); x.onprogress = e => say('xhr', x.readyState, x.responseText, e.loaded, e.total); x.onload = () => say('xhr fin', x.responseText); x.send();
        const e = new EventSource('/e'); e.onopen = () => say('es abierto'); e.onmessage = m => say('es', JSON.stringify(m.data), m.lastEventId, m.origin); e.addEventListener('otro', m => { say('es otro', m.data); e.close(); });
        window.w = new WebSocket('/w', ['uno', 'dos']); w.binaryType = 'arraybuffer'; w.onopen = () => { say('ws', w.url, w.protocol, w.readyState); w.send('hola'); w.send(new Uint8Array([1, 2])); }; w.onmessage = m => { say('ws dice', typeof m.data === 'string' ? m.data : new Uint8Array(m.data).join()); if (m.data === 'fin') w.close(3001, 'ya'); }; w.onclose = c => say('ws cierra', c.code, c.reason, c.wasClean); w.onerror = () => say('ws falla');
        try { new WebSocket('ftp://a/'); } catch (e) { say(e.name); } try { w.send('pronto'); } catch (e) { say(e.name); }</script>");
    let mut ask = |p: &mut Slot| { let mut l = vec![]; for _ in 0..6 { l.extend(Page::js(p, |v| { v.pump(Duration::from_millis(30)); std::mem::take(&mut v.d.req) }).unwrap()); } l }; let l = ask(&mut p); let id = |u: &str| l.iter().find_map(|r| if let Req::Get(g) = r { g.url.ends_with(u).then_some(g.id) } else { None }).unwrap();
    let (f, x, e, w) = (id("/f"), id("/x"), id("/e"), id("/w")); assert!(l.iter().any(|r| matches!(r, Req::Get(g) if g.url == "wss://prueba.test/w" && g.heads == [("sec-websocket-protocol".to_string(), "uno, dos".to_string())])));
    let tell = |p: &mut Slot, id: u32, part: u8, status: u16, body: &str| { let head = |k: &str, v: &str| (k.to_string(), v.to_string()); let r = Response { part, status, url: "https://prueba.test/x".into(), body: body.into(), heads: vec![head("content-type", "text/event-stream"), head("content-length", "4"), head("sec-websocket-protocol", "dos")], ..Default::default() }; Page::js(p, |v| v.native_top(|v| web::arrived(v, id, r))); };
    tell(&mut p, f, 1, 200, ""); tell(&mut p, f, 2, 0, "uno"); tell(&mut p, f, 2, 0, "dos"); ask(&mut p); tell(&mut p, f, 3, 0, ""); tell(&mut p, x, 1, 200, "ab"); ask(&mut p); tell(&mut p, x, 2, 0, "cd"); tell(&mut p, x, 3, 0, "");
    tell(&mut p, e, 1, 200, ""); tell(&mut p, e, 2, 0, "id: 7\ndata: a\nda"); tell(&mut p, e, 2, 0, "ta:b\r"); tell(&mut p, e, 2, 0, "\n\r\nevent: otro\ndata: c\n\ndata: nunca\n\n");
    tell(&mut p, w, 1, 101, ""); tell(&mut p, w, 2, 1, "qué tal"); tell(&mut p, w, 2, 2, "AB"); tell(&mut p, w, 2, 1, "fin"); let l = ask(&mut p); let said: Vec<_> = l.iter().filter_map(|r| if let Req::Say(n, op, b) = r { Some((*n, *op, b.clone())) } else { None }).collect();
    for s in [(w, 5, b"hola".to_vec()), (w, 6, vec![1, 2]), (w, 7, [&3001u16.to_le_bytes()[..], b"ya"].concat()), (e, 0, vec![])] { assert!(said.contains(&s), "{s:?} en {said:?}"); } tell(&mut p, w, 3, 3001, "ya"); tell(&mut p, f, 2, 0, "tarde"); let l = ask(&mut p); assert!(l.iter().any(|r| matches!(r, Req::Say(n, 0, _) if *n == f)));
    let o = pev(&mut p, "O.join('|')"); for s in ["SyntaxError", "InvalidStateError", "cabeceras 200", "fetch uno+dos", "copia unodos", "xhr 3 ab 2 4", "xhr 3 abcd 4 4", "xhr fin abcd", "es abierto", "es \"a\\nb\" 7 https://prueba.test", "es otro c", "ws wss://prueba.test/w dos 1", "ws dice qué tal", "ws dice 65,66", "ws cierra 3001 ya true"] { assert!(o.split('|').any(|x| x == s), "falta «{s}» en {o}"); } assert!(!o.contains("nunca") && !o.contains("falla"), "{o}"); assert_eq!(log(&mut p), "");
}
/// Sombras: se pintan en lugar de los hijos, cada una con sus estilos, y desde fuera no se ve lo que hay dentro.
#[test]
fn sombras() {
    let mut p = load(r#"<style>p { color: rgb(1, 1, 1) } .fuera ::slotted(p) { color: red } x-caja { width: 300px } x-caja::part(tit) { color: rgb(7, 7, 7) } .y { color: rgb(9, 9, 9) }</style>
        <x-caja id=a class=fuera><p slot=uno id=u>uno</p><p id=v>dos</p>suelto<b slot=nada>nadie</b></x-caja>
        <div id=d><template shadowrootmode=open><style>:host { width: 70px; height: 9px } p { color: rgb(3, 3, 3) }</style><p>escrita</p><slot></slot></template><i>hijo</i></div>
        <script>window.O = []; const say = (...a) => O.push(a.join(' ')), $ = i => document.getElementById(i), css = (e, k) => getComputedStyle(e)[k], h = new CSSStyleSheet;
        h.replaceSync(':host { display: block; width: 100px; height: 40px; --t: 5px } :host(.fuera) { padding: 3px } :host(.otra) section { height: 0 } section { height: 20px; color: rgb(2, 2, 2) } ::slotted(p) { margin: 0 !important; font-size: 10px; color: rgb(5, 5, 5) } slot[name=uno]::slotted(*) { opacity: .5 } h2 { color: rgb(6, 6, 6); margin: var(--t) } :host-context(body) em { opacity: .25 } .y { color: rgb(4, 4, 4) }');
        customElements.define('x-caja', class extends HTMLElement { constructor() { super(); const s = this.attachShadow({ mode: 'open' }); s.innerHTML = '<section><h2 part="tit otro">T</h2><slot name=uno></slot><em class=y>e</em></section><slot><u>reserva</u></slot>'; s.adoptedStyleSheets = [h]; s.addEventListener('slotchange', e => say('slot', e.target.name || '-', e.target.assignedNodes().length)); } connectedCallback() { say('dentro', this.isConnected, this.shadowRoot.isConnected); } });
        const a = $('a'), s = a.shadowRoot, sec = s.querySelector('section'), [uno, resto] = s.querySelectorAll('slot');
        say(css(a, 'width'), css(a, 'paddingTop'), css(sec, 'color'), css($('u'), 'color'), css($('u'), 'marginTop'), css($('u'), 'fontSize'), css($('u'), 'opacity'), css($('v'), 'opacity'));
        say(css(s.querySelector('h2'), 'color'), css(s.querySelector('h2'), 'marginLeft'), css(s.querySelector('em'), 'opacity'), css(s.querySelector('em'), 'color'), css(uno, 'display'));
        say(sec.getBoundingClientRect().height, a.querySelector('b').getBoundingClientRect().height, $('u').getBoundingClientRect().top > sec.getBoundingClientRect().top);
        say($('d').shadowRoot.mode, $('d').offsetWidth, css($('d').shadowRoot.querySelector('p'), 'color'), $('d').querySelector('template'), $('d').innerHTML);
        say(uno.assignedNodes().length, resto.assignedNodes().length, $('u').assignedSlot === uno, $('u').assignedElements, sec.assignedSlot, document.querySelectorAll('section').length, sec.getRootNode() === s, sec.getRootNode({ composed: true }) === document, s.host === a, s instanceof ShadowRoot, sec.closest('x-caja'), document.contains(sec), sec.isConnected, s.parentNode);
        const see = (n, w) => n.addEventListener('ping', e => say(w, e.target === sec ? 'sec' : e.target === a ? 'a' : e.target === $('u') ? 'u' : '?', e.eventPhase, e.composedPath().length)); see(sec, 'sec'); see(s, 'raiz'); see(uno, 'hueco'); see(a, 'a'); see(document, 'doc'); see(window, 'w');
        sec.dispatchEvent(new Event('ping', { bubbles: true })); sec.dispatchEvent(new Event('ping', { bubbles: true, composed: true })); sec.dispatchEvent(new Event('ping', { composed: true })); $('u').dispatchEvent(new Event('ping', { bubbles: true }));
        const other = document.createElement('x-caja'); for (const f of [() => sec.appendChild(a), () => a.attachShadow({ mode: 'open' }), () => $('u').cloneNode().appendChild(s), () => document.createElement('input').attachShadow({ mode: 'open' })]) try { f(); say('mal'); } catch (e) { say(e.name); }
        document.body.append(other); say(css(other.shadowRoot.querySelector('section'), 'color'), other.shadowRoot.querySelector('u').getBoundingClientRect().height > 0, s.querySelector('u').getBoundingClientRect().height);
        setTimeout(() => { O.push('despues'); $('v').slot = 'uno'; a.classList.add('otra'); say(uno.assignedNodes().length, css(sec, 'height'), css($('v'), 'opacity')); h.insertRule('section { color: rgb(8, 8, 8) }', h.cssRules.length); say(css(sec, 'color'), css(other.shadowRoot.querySelector('section'), 'color')); a.remove(); say(s.isConnected); document.body.prepend(a); say(css(sec, 'color'), css($('v'), 'opacity')); }, 0);
        const c = document.createElement('p'); c.id = 'cerrada'; const q = c.attachShadow({ mode: 'closed' }); q.innerHTML = '<a>x</a>'; say(c.shadowRoot, q.mode); try { document.createElement('p').attachShadow({}); } catch (e) { say(e.name); }</script>"#);
    drive(&mut p, &[], 200); let o = pev(&mut p, "O.join('|')"); let w = ["dentro true true", "300px 3px rgb(2, 2, 2) rgb(1, 1, 1) 0px 10px 0.5 1", "rgb(7, 7, 7) 5px 0.25 rgb(4, 4, 4) contents", "20 0 true", "open 70 rgb(3, 3, 3)  <i>hijo</i>", "1 2 true   0 true true true true  false true ",
        "sec sec 2 2|raiz sec 3 2|sec sec 2 7|raiz sec 3 7|a a 2 7|doc a 3 7|w a 3 7|sec sec 2 7|a a 2 7|hueco u 3 9|sec u 3 9|raiz u 3 9|a u 3 9|doc u 3 9|w u 3 9", "HierarchyRequestError|NotSupportedError|HierarchyRequestError|NotSupportedError", "dentro true true|rgb(2, 2, 2) true 0", " closed|TypeError", "slot uno 1|slot - 2", "despues|2 0px 0.5|rgb(8, 8, 8) rgb(8, 8, 8)|false|dentro true true|rgb(8, 8, 8) 0.5"];
    for s in w { assert!(o.contains(s), "falta «{s}» en {}", o.replace('|', "\n")); } assert_eq!(log(&mut p), "");
}
/// Piezas sueltas que las webs dan por hechas: figuras de SVG y su largo, tablas, listas, `RegExp.$1`, Intl y lo más nuevo del lenguaje.
#[test]
fn piezas_sueltas() {
    let mut p = load(r#"<svg id=s viewBox="0 0 10 20"><path id=p d="M0 0h30v40"/><circle id=c r=10 /><g id=g></g><a id=sa></a><title id=st>t</title></svg><table id=t><tr><td>1<th>2<tbody><tr><td>3<tfoot><tr><td>4</table><select id=q multiple><option selected value=a>a<option selected value=b>b<option value=c>c</select>"#);
    for (q, w) in [
        (r#"[p.getTotalLength(), JSON.stringify([p.getPointAtLength(50).x, p.getPointAtLength(50).y]), Math.round(c.getTotalLength()), p instanceof SVGPathElement, p instanceof SVGGeometryElement, c instanceof SVGCircleElement, g instanceof SVGPathElement, sa instanceof SVGAElement, sa instanceof HTMLAnchorElement, st instanceof SVGTitleElement, s.viewBox.baseVal.height].join()"#, r#"70,[30,20],63,true,true,true,false,true,false,true,20"#),
        (r#"[t.rows.length, t.tBodies.length, t.tFoot.rows.length, t.rows[1].cells[0].cellIndex, t.rows[0].cells.length, t.createCaption().localName, t.firstChild.localName, t.createTHead().localName, t.tHead.insertRow().rowIndex, t.rows[2].sectionRowIndex, (t.deleteRow(-1), t.rows.length), (() => { try { t.insertRow(9) } catch (e) { return e.name } })()].join()"#, r#"3,2,1,0,2,caption,caption,thead,0,0,3,IndexSizeError"#),
        (r#"[[...q.selectedOptions].map(o => o.value), q.namedItem('x'), (q.remove(0), q.length), [...q].length].join()"#, r#"a,b,,2,2"#),
        (r#"[(() => { const u = new URL('https://a.b/'); u.username = 'x'; return u.href })(), new ToggleEvent('t', { newState: 'open' }).newState, CSSAnimation.prototype instanceof Animation, document.timeline instanceof AnimationTimeline, typeof DOMStringList].join()"#, r#"https://x@a.b/,open,true,true,function"#),
        (r#"(/(\d+)-(\w)/.test('ab 12-x!'), [RegExp.$1, RegExp.$2, RegExp.$3, RegExp.lastMatch, RegExp.leftContext, RegExp.rightContext].join('|'))"#, r#"12|x||12-x|ab |!"#),
        (r#"[new Intl.PluralRules('en', { minimumFractionDigits: 2 }).select(1), new Intl.NumberFormat('en', { style: 'unit', unit: 'bit', unitDisplay: 'long', notation: 'scientific' }).format(10000), Intl.getCanonicalLocales('und-x-private'), (() => { try { new Intl.DateTimeFormat('en', { dateStyle: 'short', hour: '2-digit' }) } catch (e) { return e.name } })(), (() => { try { new Intl.DateTimeFormat('en', { timeZone: 'nada' }) } catch (e) { return e.name } })(), new Intl.NumberFormat('es', { style: 'unit', unit: 'kilometer', unitDisplay: 'long' }).format(3), new Intl.NumberFormat('es', { style: 'unit', unit: 'kilometer-per-hour' }).format(3)].join('; ')"#, r#"other; 1E4 bits; und-x-private; TypeError; RangeError; 3 kilómetros; 3 km/h"#),
        (r#"[new Uint8Array([1, 2, 255]).toBase64(), Uint8Array.fromBase64('AQL_', { alphabet: 'base64url' }), Uint8Array.fromHex('0aff'), new Uint8Array([1, 2]).toHex(), Math.sumPrecise([1e20, 0.1, -1e20]), 'a\uD800b'.toWellFormed().charCodeAt(1), 'x'.link('"'), new Map([[1, 2]]).getOrInsert(1, 3), Error.isError(new TypeError), Iterator.from([1, 2]).map(x => x * 2).toArray(), [...Iterator.concat([1], [2])], Atomics.add(new Int32Array(1), 0, 3), Object.keys([].concat(1)).length].join()"#, r#"AQL/,1,2,255,10,255,0102,0.1,65533,<a href="&quot;">x</a>,2,true,2,4,1,2,0,1"#),
        (r#"(() => { let k = 0; for (const i in [1]) k++; for (const i in 'a') k++; return k })()"#, r#"2"#),
    ] { assert_eq!(pev(&mut p, q), w, "{q}"); }
}
/// Mil cambios al azar en un documento con reglas de todas las clases: calcular solo lo afectado tiene que dar lo mismo que calcularlo todo.
#[test]
fn estilos_por_partes() {
    let css = ".a{width:1px}.b .c{width:2px}.a>.b{height:3px}.a+.b{z-index:4;position:relative}.c~.d{margin-top:5px}b:first-child{height:6px}i:last-child{margin-left:7px}:only-child{margin-top:8px}b:nth-child(2n+1){width:9px}i:nth-last-child(2){height:10px}b:first-of-type{margin-left:11px}i:last-of-type{z-index:12}u:empty{width:13px}u:empty+*{height:14px}
        .a:has(.d){margin-top:15px}.b:has(+.c){width:16px}.b:has(~.c .d) i{height:17px}div:has(>i:last-child){z-index:18}.x:has(u:empty)+b .a{width:19px}.d:not(:has(.a)){margin-left:20px}#k .a{height:21px}#k~*{z-index:22}[data-q]{width:23px}[data-q='2'] .b{margin-top:24px}[class*='a b']{height:25px}.c:has([data-q]) b{z-index:26}:is(.a,.x):not(.b) i{margin-left:27px}.b:has(:nth-child(3)){height:28px}.nueva .a{width:29px}b.nueva{height:30px}.d:has(+:not(.c)){width:31px}i:nth-last-of-type(2){margin-top:32px}[title]{display:none}";
    let mut parts = 0; for seed in 1..=40u32 {
        let mut p = load(&format!("<style>{}</style><body><div id=r class=x></div>", css.split_inclusive('}').enumerate().filter(|&(i, _)| (seed.wrapping_mul(0x9E37_79B9) ^ (i as u32 + 1).wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35) >> 29 < 2).map(|r| r.1).collect::<String>())); drive(&mut p, &[], 300);
        pev(&mut p, &format!("var s={seed},R=n=>(s=(s*1103515245+12345)&0x7fffffff,(s>>8)%n),E=()=>{{const l=[...r.querySelectorAll('*')];return R(4)&&l.length?l[R(l.length)]:r}},C=()=>['a','b','c','d','x','a b','b c','nueva',''][R(9)],
            N=()=>{{if(!R(5))return document.createTextNode('t');const e=document.createElement(['b','i','u','div'][R(4)]);if(R(3))e.className=C();if(!R(6))e.append(N());if(!R(9))e.append(N(),N());return e}},
            paso=()=>{{const e=E();switch(R(12)){{case 0:case 1:case 2:e.append(N());break;case 3:e.prepend(N());break;case 4:e.insertBefore(N(),e.childNodes[R(e.childNodes.length+1)]||null);break;case 5:if(e!==r)e.remove();break;case 6:e.className=C();break;case 7:e.classList.toggle('abcdx'[R(5)]);break;
            case 8:R(2)?e.setAttribute('data-q',R(3)):e.removeAttribute('data-q');break;case 9:{{const o=E();if(!o.contains(e)&&!e.contains(o))o.append(e);break}}case 10:if(!R(4))e.innerHTML='<b class=a>x</b><i class=\"b nueva\"></i>';else if(R(2))e.id=R(3)?'':'k';break;case 11:R(3)?e.style.color=['red','blue'][R(2)]:e.title?e.removeAttribute('title'):!R(3)&&e!==r&&(e.title='t')}}}}"));
        for step in 0..90 {
            pev(&mut p, "for(let i=R(3);i>=0;i--)paso()"); let g = p.as_mut().unwrap(); parts += !g.style_dirty as u32; g.update();
            let see = |g: &Page| -> Vec<(Id, Vec<String>)> { g.dom.all(DOC).map(|n| (n, g.sty.of[n as usize].iter().map(|&i| if i == NONE { String::new() } else { let s = &g.sty.v[i as usize]; format!("{:?}", (s.w.px, s.h.px, s.m[0].px, s.m[3].px, s.z, s.display as u32, s.i.color)) }).collect())).collect() };
            let fast = see(g); g.style_dirty = true; g.update(); let full = see(g); for (a, b) in fast.iter().zip(&full) { assert_eq!(a, b, "semilla {seed}, paso {step}: {}", String::from_utf8_lossy(&g.dom.html_of(a.0, true))); }
        }
    }
    assert!(parts > 3000, "solo {parts} por partes");
}
pub fn pev(p: &mut Slot, s: &str) -> String { Page::js(p, |v: &mut Vm| ev(v, s)).unwrap_or_else(|| "sin motor".into()) }
fn log(p: &mut Slot) -> String { if let Some(l) = Page::js(p, |v| std::mem::take(&mut v.log)) { return l.join("|"); } p.as_mut().map_or(String::new(), |p| std::mem::take(&mut p.log).join("|")) }
/// Página ya cargada y una lista de `expresión ==> resultado`; `espera`: deja acabar lo que esté a medias.
/// Lo que dice una página al preguntarle varias cosas, y lo que haya dejado en la consola.
#[test] #[ignore] fn pagina_suelta() { let s = std::fs::read_to_string(std::env::var("PAG").expect("falta el archivo en PAG")).unwrap(); for s in s.split("\n###\n") { let (html, l) = s.split_once("\n===\n").unwrap_or((s, "")); let l: Vec<String> = l.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect(); let mut p = load(html); drive(&mut p, &[], 1500); for q in l { let r = pev(&mut p, &q); drive(&mut p, &[], 60); println!("{q}\n   ==> {r}   {}", log(&mut p)); } } }
/// Un guion que llega por la entrada, hecho andar hasta que no le quede nada; al final, lo que diga `fin()`.
#[test] #[ignore] fn guion_suelto() { let mut s = String::new(); std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).unwrap(); let t = Instant::now(); let mut p = load("<body><script></script>"); for s in s.split("\n//===\n") { let r = pev(&mut p, s); if r.starts_with('!') { println!("{r}"); } drive(&mut p, &[], 100_000); } println!("{} {:?} {}", pev(&mut p, "fin()"), t.elapsed(), log(&mut p).chars().take(600).collect::<String>()); }
pub fn asks(html: &str, l: &[String]) -> Vec<String> { let mut p = load(html); drive(&mut p, &[], 1500); l.iter().map(|q| { let r = pev(&mut p, q); let c = log(&mut p); if c.is_empty() { r } else { format!("!{c}") } }).collect() }
fn all(html: &str, cases: &str) { all_with(html, cases, 0); all_with(html, cases, 60); }
fn all_with(html: &str, cases: &str, stress: u32) {
    let mut p = load(html); drive(&mut p, &[("/tr-a.js", "var A = 'a'"), ("/tr-b.js", "var B = 'b'")], 1500); let l = log(&mut p); let mut bad = if l.is_empty() { vec![] } else { vec![format!("consola: {l}")] };
    for l in cases.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")) { if l == "espera" { drive(&mut p, &[], 1000); continue; } let (src, want) = l.rsplit_once(" ==> ").unwrap_or_else(|| panic!("falta ==> en {l}")); Page::js(&mut p, |v| { v.h.stress = stress; if stress > 0 { v.h.gc_at = 0; } }); let got = pev(&mut p, src); drive(&mut p, &[], 30); if got != want { bad.push(format!("{}{src}", if stress > 0 { "RECOGIENDO SIN PARAR " } else { "" }) + &format!("\n     sale: {got}\n    debía: {want}")); } let l = log(&mut p); if !l.is_empty() { bad.push(format!("{src}\n  consola: {l}")); } }
    assert!(bad.is_empty(), "{} mal\n{}", bad.len(), bad.join("\n"));
}

/// `element.animate()` y los avisos de transiciones y animaciones.
#[test] fn pagina_anima() {
    let run = |p: &mut Slot, ms: f64| { let q = p.as_mut().unwrap(); q.clock = Some(ms); q.animate(); let l = std::mem::take(&mut q.moves.news); Page::js(p, |v| web::moved(v, l)); drive(p, &[], 60); }; let start = |h: &str| { let mut p = load(h); p.as_mut().unwrap().clock = Some(0.); drive(&mut p, &[], 1500); p.as_mut().unwrap().update(); assert_eq!(log(&mut p), ""); p };
    let mut p = start("<style>#t{transition:opacity 1s linear}</style><div id=a>x</div><div id=t>y</div>"); let ok = |p: &mut Slot, s: &str, want: &str| assert_eq!(pev(p, s), want, "{s}\n{}", log(p));
    ok(&mut p, "var l = [], a = document.getElementById('a'), t = document.getElementById('t'), m = a.animate([{ opacity: 0 }, { opacity: 1, transform: 'translateX(100px)' }], { duration: 1000, id: 'ida' }); m.onfinish = e => l.push('fin ' + e.currentTime); m.finished.then(x => l.push(x === m)); [m.playState, m.currentTime, m.id, m instanceof Animation, a.getAnimations()[0] === m, document.getAnimations().length, t.getAnimations().length].join()", "running,0,ida,true,true,1,0");
    run(&mut p, 500.); ok(&mut p, "[getComputedStyle(a).opacity, m.currentTime, getComputedStyle(a).transform, a.getBoundingClientRect().x - a.offsetLeft, l.length].join('|')", "0.5|500|matrix(1, 0, 0, 1, 50, 0)|50|0");
    run(&mut p, 1500.); ok(&mut p, "[l.join(), m.playState, getComputedStyle(a).opacity, getComputedStyle(a).transform, a.getAnimations().length].join('|')", "fin 1000,true|finished|1|none|0");
    ok(&mut p, "l = []; m = a.animate({ opacity: [0, 1] }, { duration: 100, fill: 'forwards', easing: 'ease-in' }); m.pause(); m.currentTime = 50; m.oncancel = () => l.push('no'); m.finished.catch(e => l.push(e.name)); m.playState + m.currentTime + (getComputedStyle(a).opacity < .5)", "paused50true"); run(&mut p, 3000.); ok(&mut p, "m.currentTime + ''; m.cancel(); m.playState + getComputedStyle(a).opacity", "idle1"); drive(&mut p, &[], 60); ok(&mut p, "l.join()", "no,AbortError");
    ok(&mut p, "l = []; m = a.animate({ width: ['10px', '20px'] }, { duration: 100, fill: 'both' }); m.finish(); m.playState + a.offsetWidth", "finished20"); run(&mut p, 3100.); run(&mut p, 3200.); ok(&mut p, "a.offsetWidth + ''; m.reverse(); m.playState", "running"); run(&mut p, 3250.); ok(&mut p, "a.offsetWidth + m.playState", "15running"); run(&mut p, 4000.); ok(&mut p, "m.cancel(); a.offsetWidth > 500", "true");
    ok(&mut p, "l = []; for (const k of ['transitionrun', 'transitionstart', 'transitionend']) t.addEventListener(k, e => l.push(e.type + ':' + e.propertyName + ':' + e.elapsedTime + (e instanceof TransitionEvent) + e.isTrusted)); t.ontransitionend = e => l.push('on'); getComputedStyle(t).opacity; t.style.opacity = '0'; getComputedStyle(t).opacity", "1"); run(&mut p, 4500.); ok(&mut p, "getComputedStyle(t).opacity", "0.5"); run(&mut p, 5100.); ok(&mut p, "l.join() + getComputedStyle(t).opacity", "transitionrun:opacity:0truetrue,transitionstart:opacity:0truetrue,on,transitionend:opacity:1truetrue0");
    ok(&mut p, "l = []; a.animate(null, 10).onfinish = () => l.push(1); new Animation(new KeyframeEffect(null, [], 5)).play(); a.animate([{ color: 'red;}body{display:none' }], 1e3); try { a.animate([{ left: 'x' }, {}, { left: '3px', offset: .5 }], { duration: 10, iterations: Infinity }).cancel() } catch (e) { l.push(e + '') } getComputedStyle(document.body).display", "block"); run(&mut p, 5300.); ok(&mut p, "l.join()", "1"); ok(&mut p, "a.remove(); document.getAnimations().length", "0"); run(&mut p, 5400.); assert_eq!(log(&mut p), "");
    let mut p = start("<style>@keyframes z{to{left:9px}}#a{animation:z 1s 2}</style><div id=a></div><script>var l = []; document.addEventListener('animationend', e => l.push(e.animationName + e.elapsedTime + e.target.id)); document.addEventListener('animationiteration', e => l.push('i' + e.elapsedTime))</script>"); run(&mut p, 1100.); run(&mut p, 2500.); ok(&mut p, "l.join() + getComputedStyle(a).animationName + getComputedStyle(a).animationDuration", "i1,z2az1s");
}
#[test] fn pagina_campos_y_avisos() { all(r#"<!doctype html><style>*{margin:0}#i{height:20px;display:block;padding:0;border:0}#i:not(:placeholder-shown){height:50px}</style><input id=i placeholder=hola><button id=b popovertarget=p>x</button><div popover id=p style='width:9px;height:9px;padding:0;border:0'></div><script>var h = e => e.getBoundingClientRect().height</script>"#, r#"
    [h(i), i.matches(':placeholder-shown'), h(p), p.popover, b.popover].join() ==> 20,true,0,auto,
    i.value = 'a'; h(i) ==> 50
    i.value = ''; h(i) ==> 20
    b.click(); [h(p), p.matches(':popover-open')].join() ==> 9,true
    p.click(); h(p) ==> 9
    i.click(); h(p) ==> 0
    p.showPopover(); p.togglePopover() + ',' + h(p) ==> false,0
    typeof document.all + (undefined === document.all) + !!document.all ==> numberfalsefalse
    document.createElement('video').videoWidth ==> 0"#) }
#[test] fn pagina_rueda() { all(r#"<!doctype html><style>*{margin:0}p{height:20px}#a{height:100px;width:200px;overflow:hidden auto}</style><div id=a></div><div id=b style='width:50px;overflow:hidden;white-space:nowrap'>muchas palabras que no caben</div><script>a.innerHTML = '<p>x</p>'.repeat(50); var l = []; a.addEventListener('scroll', e => l.push(e.target.id + a.scrollTop))</script>"#, r#"
    [a.scrollHeight, a.clientHeight, a.scrollTop, a.scrollWidth, b.scrollWidth > b.clientWidth, b.scrollHeight === b.clientHeight].join() ==> 1000,100,0,200,true,true
    a.scrollTop = 250; [a.scrollTop, a.children[12].getBoundingClientRect().top, a.children[12].offsetTop, scrollY].join() ==> 250,-10,240,0
    l.join() ==> a250
    a.scrollTo({ top: 1e6, behavior: 'smooth' }); a.scrollBy(0, -100); a.scrollTop ==> 800
    a.children[2].scrollIntoView(); a.scrollTop ==> 40
    a.children[3].scrollIntoView({ block: 'nearest' }); a.scrollTop ==> 40
    a.children[9].scrollIntoView({ block: 'nearest' }); a.scrollTop ==> 100
    document.elementFromPoint(5, 5) === a.children[5] ==> true
    [getComputedStyle(a).overflowY, getComputedStyle(a).overflow, getComputedStyle(b).overflowX, getComputedStyle(document.body).overflow].join('|') ==> auto|hidden auto|hidden|visible
    a.scrollTop = 0; a.scrollTop + a.scrollLeft ==> 0"#) }
#[test] fn pagina_basica() { all(r#"<!doctype html><title>Hola  mundo</title><script>var primera = 1</script><body><div id=a class="x y" data-un-dato=7>uno<b>dos</b><!--c--></div><p>tres</p>"#, r#"
    (() => { const l = []; for (const k in document.body) l.push(k); let n = 0; for (const k in [1]) n++; for (const k in {}) n++; return [...['getAttribute', 'appendChild', 'click', 'ELEMENT_NODE', 'constructor'].map(k => l.includes(k)), Object.keys(document.body).length, Object.keys(Event.prototype).includes('preventDefault'), Object.keys(NodeList.prototype).includes('forEach'), n].join(); })() ==> true,true,true,true,false,0,true,true,1
    primera ==> 1
    document.title ==> Hola mundo
    document.readyState ==> complete
    location.href + '|' + location.pathname + '|' + location.search + '|' + location.hash + '|' + location.origin ==> https://prueba.test/dir/pag.html?a=1#x|/dir/pag.html|?a=1|#x|https://prueba.test
    var a = document.getElementById('a'); a.textContent + a.innerHTML ==> unodosuno<b>dos</b><!--c-->
    a === document.querySelector('div.x') && a === document.body.firstChild ==> true
    [a.tagName, a.localName, a.nodeName, a.nodeType, a.className, a.id].join() ==> DIV,div,DIV,1,x y,a
    a.constructor.name + (a instanceof HTMLDivElement) + (a instanceof HTMLElement) + (a instanceof Node) + (a instanceof EventTarget) ==> HTMLDivElementtruetruetruetrue
    Object.prototype.toString.call(a) + Object.prototype.toString.call(document) ==> [object HTMLDivElement][object HTMLDocument]
    a.dataset.unDato + Object.keys(a.dataset) ==> 7unDato
    a.dataset.otroMas = 3; a.getAttribute('data-otro-mas') ==> 3
    delete a.dataset.otroMas; a.hasAttribute('data-otro-mas') ==> false
    a.classList.add('z', 'x'); a.classList.remove('y'); a.classList.toggle('w'); a.className ==> x z w
    [...a.classList].join('.') + a.classList.length + a.classList.contains('z') + a.classList[1] ==> x.z.w3truez
    a.childNodes.length + ',' + a.children.length + ',' + a.firstElementChild.tagName ==> 3,1,B
    [...a.childNodes].map(n => n.nodeType).join() ==> 3,1,8
    Array.isArray(document.querySelectorAll('p')) + ',' + document.querySelectorAll('p').length + document.querySelectorAll('p') ==> false,1[object NodeList]
    typeof document.body.children.item + document.body.children.a.id ==> functiona
    a.nextSibling.previousElementSibling === a && a.parentNode === document.body && document.body.parentElement === document.documentElement ==> true
    document.documentElement.parentElement + '' + document.documentElement.parentNode ==> null[object HTMLDocument]
    document.querySelector('nada') ==> null
    try { document.querySelector('a[') } catch (e) { e.name + (e instanceof DOMException) + (e instanceof Error) } ==> SyntaxErrortruetrue
    a.nada = 5; document.getElementById('a').nada ==> 5
    getComputedStyle(a).display + getComputedStyle(document.head).display ==> blocknone
    a.offsetWidth > 100 && a.getBoundingClientRect().width === a.offsetWidth && innerWidth === 800 ==> true
    window === self && window === globalThis && window.window === top && document.defaultView === window ==> true
"#); }
#[test] fn arbol() { all(r#"<body><ul id=u><li>1<li>2<li>3</ul><div id=d></div><template id=t><i>dentro</i></template>"#, r#"
    var u = document.getElementById('u'), d = document.getElementById('d'), vivos = document.getElementsByTagName('li'); vivos.length ==> 3
    var li = document.createElement('li'); li.textContent = 'cuatro'; u.appendChild(li) === li && vivos.length ==> 4
    u.insertBefore(li, u.firstChild); u.textContent ==> cuatro123
    u.removeChild(li); [vivos.length, li.parentNode, li.isConnected].join() ==> 3,,false
    u.append('x', li); u.prepend(document.createElement('hr')); u.innerHTML ==> <hr><li>1</li><li>2</li><li>3</li>x<li>cuatro</li>
    u.firstChild.remove(); u.children[1].replaceWith('dos'); u.innerHTML ==> <li>1</li>dos<li>3</li>x<li>cuatro</li>
    li.before('A'); li.after('B', 'C'); u.textContent ==> 1dos3xAcuatroBC
    try { li.appendChild(u) } catch (e) { e.name } ==> HierarchyRequestError
    try { d.removeChild(u) } catch (e) { e.name } ==> NotFoundError
    try { d.appendChild(null) } catch (e) { e.name } ==> TypeError
    d.innerHTML = '<p class=c>a &amp; b<p>c'; d.innerHTML ==> <p class="c">a &amp; b</p><p>c</p>
    d.firstChild.textContent = '<b>'; d.innerHTML ==> <p class="c">&lt;b&gt;</p><p>c</p>
    d.insertAdjacentHTML('afterbegin', '<i>1</i>'); d.insertAdjacentHTML('beforeend', '<i>2</i>'); d.children.length + d.lastChild.textContent ==> 42
    var c = d.cloneNode(true); c.id = 'otro'; [c.children.length, c.isEqualNode(d), d.id, document.getElementById('otro')].join() ==> 4,false,d,
    var f = document.createDocumentFragment(); f.append(document.createElement('s'), document.createElement('u')); d.replaceChildren(f); d.innerHTML + f.childNodes.length ==> <s></s><u></u>0
    d.outerHTML = '<nav id=n>hola</nav>'; document.getElementById('d') + document.getElementById('n').textContent ==> nullhola
    var t = document.getElementById('t'); t.innerHTML + t.childNodes.length + t.content.childNodes.length ==> <i>dentro</i>01
    document.importNode(t.content, true).firstChild.textContent ==> dentro
    u.contains(li) + ',' + li.contains(u) + ',' + (u.compareDocumentPosition(li) & 16) + ',' + (li.compareDocumentPosition(u) & 2) ==> true,false,16,2
    var w = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT), n, s = ''; while (n = w.nextNode()) s += '.' + n.tagName; s ==> .UL.LI.LI.LI.NAV.TEMPLATE
    new DOMParser().parseFromString('<title>T</title><p>x', 'text/html').body.innerHTML ==> <p>x</p>
    new DOMParser().parseFromString('<title>T</title><p>x', 'text/html').title ==> T
    li.closest('ul') === u && li.matches('li:last-of-type') ==> true
    u.querySelectorAll(':scope > li').length ==> 3
    li.setAttribute('Data-X', 1); li.getAttributeNames().join() + li.attributes[0].name + li.getAttribute('DATA-x') ==> data-xdata-x1
    li.toggleAttribute('hidden') + '' + li.hidden + li.toggleAttribute('hidden') + li.hidden ==> truetruefalsefalse
    li.style.backgroundColor = 'red'; li.style.setProperty('--v', '3px'); li.getAttribute('style') ==> background-color: red; --v: 3px;
    getComputedStyle(li).backgroundColor + getComputedStyle(li).getPropertyValue('--v') + li.style.length ==> rgb(255, 0, 0)3px2
    li.style.cssText = 'color:blue;width:10px'; li.style.color = ''; li.outerHTML ==> <li data-x="1" style="width: 10px;">cuatro</li>
    li.style.width = 20; li.style.width = '30px'; li.style.width + ('color' in li.style) + typeof li.style.nada ==> 30pxtrueundefined
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); svg.tagName + svg.namespaceURI + (svg instanceof SVGElement) ==> svghttp://www.w3.org/2000/svgtrue
    document.body.innerText = 'a\nb'; document.body.innerHTML ==> a<br>b
    var r = document.createElement('div'); r.append('a', 'b', '', 'c'); r.normalize(); r.childNodes.length + r.textContent ==> 1abc
"#); }
#[test] fn eventos() { all(r#"<body onclick="window.cu = (window.cu || 0) + 1"><div id=a><button id=b onclick="this.hecho = event.type; return false">x</button></div><script>var L = []; document.addEventListener('DOMContentLoaded', () => L.push('dcl ' + document.readyState)); window.addEventListener('load', () => L.push('load ' + document.readyState)); onload = () => L.push('onload'); L.push(document.readyState)</script>"#, r#"
    L.join() ==> loading,dcl interactive,onload,load complete
    var a = document.getElementById('a'), b = document.getElementById('b'), O = []; const no = e => O.push(e.eventPhase + e.currentTarget.tagName); a.addEventListener('click', no); a.addEventListener('click', no, true); b.addEventListener('click', no); b.click(); O.join() ==> 1DIV,2BUTTON,3DIV
    b.hecho + cu ==> click1
    a.removeEventListener('click', no); a.removeEventListener('click', no, true); O = []; b.click(); O.join() ==> 2BUTTON
    b.addEventListener('x', e => { e.preventDefault(); e.stopPropagation(); O.push(e.detail) }, { once: true }); b.dispatchEvent(new CustomEvent('x', { detail: 9, bubbles: true, cancelable: true })) + O.join() ==> false2BUTTON,9
    b.dispatchEvent(new CustomEvent('x', { cancelable: true })) ==> true
    var et = new EventTarget, z = 0; et.addEventListener('q', { handleEvent(e) { z += this.k }, k: 4 }); et.dispatchEvent(new Event('q')); z ==> 4
    var ac = new AbortController, q = 0; a.addEventListener('w', () => q++, { signal: ac.signal }); a.dispatchEvent(new Event('w')); ac.abort(); a.dispatchEvent(new Event('w')); q ==> 1
    b.onclick = null; b.hecho = 0; b.click(); b.hecho ==> 0
    b.setAttribute('onclick', 'this.hecho = 2'); b.click(); b.hecho ==> 2
    var ev = new KeyboardEvent('keydown', { key: 'a', ctrlKey: true }); ev.key + ev.ctrlKey + (ev instanceof UIEvent) + ev.isTrusted ==> atruetruefalse
    var mo = 0, o = new MutationObserver(l => { mo += l.length; O = l.map(m => m.type + (m.attributeName || '') + m.oldValue) }); o.observe(a, { childList: true, subtree: true, attributes: true, attributeOldValue: true }); a.title = 'k'; a.append('z'); mo ==> 0
    mo + O.join() ==> 2attributestitlenull,childListnull
    o.disconnect(); a.title = 'p'; o.takeRecords().length ==> 0
    var K = [], mk = (n, op, t) => { const q = new MutationObserver(l => K.push(t + l.length + l.map(m => m.type[0] + (m.attributeName || '')).join('+'))); q.observe(n, op); return q; }, mz = document.createElement('div'), my = document.createElement('p'); mz.append(my); var q1 = mk(mz, { attributeFilter: ['title', 'lang'], subtree: true }, 'A'), q2 = mk(mz, { childList: true }, 'B'), q3 = mk(my, { childList: true, characterData: true, subtree: true }, 'C'); my.id = 'x'; my.title = 'x'; mz.lang = 'es'; my.append('h'); my.firstChild.data = 'j'; mz.append('k'); K.length ==> 0
    K.join() ==> A2atitle+alang,B1c,C2c+c
    K = []; q1.observe(mz, { attributes: true }); q3.disconnect(); my.title = 'z'; mz.id = 'z'; my.append('n'); mz.append('ñ'); q2.disconnect(); q2.observe(my, { childList: true, subtree: true }); my.append('o'); q2.takeRecords().length ==> 1
    K.join() ==> A1aid
    q1.disconnect(); q2.disconnect(); K = []; mz.id = 'y'; my.append('p'); K.length ==> 0
    var T = []; setTimeout(() => T.push('t'), 0); Promise.resolve().then(() => T.push('p')); queueMicrotask(() => T.push('m')); requestAnimationFrame(t => T.push(typeof t)); T.push('s'); T.length ==> 1
    T.sort().join() ==> m,number,p,s,t
    var n = 0, i = setInterval(k => { n += k; if (n >= 6) clearInterval(i) }, 1, 2); 0 ==> 0
    0 ==> 0
    n ==> 6
"#); }
#[test] fn formularios() {
    let html = r#"<form id=f action=/ir><input name=t value=uno><input type=checkbox name=c checked><input type=radio name=r value=1><input type=radio name=r value=2 checked><select name=s><option>x<option value=z selected>y</select><textarea name=a>q</textarea><input type=hidden name=h value=9><input name=no disabled value=1><button name=b value=8>ir</button></form><label id=l for=k>e</label><input id=k type=checkbox>"#;
    all(html, r#"
    var f = document.forms[0], e = f.elements; e.length + e.t.value + e.c.checked + e.s.value + e.s.selectedIndex + e.a.value + e.t.type ==> 9unotruez1qtext
    [...new FormData(f)].map(x => x.join('=')).join('&') ==> t=uno&c=on&r=2&s=z&a=q&h=9
    e.t.value = 'dos'; e.t.getAttribute('value') + e.t.value + e.t.defaultValue ==> unodosuno
    e.r[0].checked = true; e.r[1].checked ==> false
    document.querySelectorAll(':checked').length ==> 3
    e.s.value = 'x'; [e.s.selectedIndex, e.s.options[0].selected, e.s.options.length].join() ==> 0,true,2
    e.s.add(new Option('nuevo', 'n')); e.s.value = 'n'; e.s.selectedOptions[0].text ==> nuevo
    var k = document.getElementById('k'), O = []; k.addEventListener('click', e => O.push(k.checked)); k.addEventListener('change', e => O.push('ch')); k.click(); document.getElementById('l').click(); O.join() ==> true,ch,false,ch
    k.addEventListener('click', e => e.preventDefault()); k.click(); k.checked ==> false
    f.reset(); e.t.value + e.s.value + e.r[1].checked ==> unoztrue
    e.b.form === f && k.form === null && e.b.type ==> submit
    f.checkValidity() ==> true
"#);
    let mut p = load(html); drive(&mut p, &[], 300); pev(&mut p, "var n = 0; f.addEventListener('submit', e => { if (n++ == 0) e.preventDefault() }); f.elements.b.click()"); assert_eq!(drive(&mut p, &[], 100), ""); pev(&mut p, "f.elements.b.click()"); assert_eq!(drive(&mut p, &[], 100), r#"enviar [("t", "uno"), ("c", "on"), ("r", "2"), ("s", "z"), ("a", "q"), ("h", "9"), ("b", "8")]"#); assert_eq!(pev(&mut p, "n"), "2");
}
#[test] fn avisos_sin_fin() {
    let mut p = load("<script>var O = [], c = new MessageChannel; c.port1.onmessage = () => { if (O.length < 5) c.port2.postMessage(0) }; c.port2.postMessage(0); setTimeout(() => O.push('reloj')); requestAnimationFrame(() => O.push('cuadro')); onload = () => O.push('fin')</script><script async src=a.js></script><script defer src=d.js></script>");
    drive(&mut p, &[("a.js", "O.push('a')"), ("d.js", "O.push('d')")], 3000); assert_eq!(pev(&mut p, "O.sort().join()"), "a,cuadro,d,fin,reloj");
}
#[test] fn scripts_y_red() {
    let mut p = load(r#"<head><script>var O = ['1']; document.write('<b id=w>w</b><script>O.push("dw" + (document.currentScript != null))<\/script>')</script><script src=b.js></script><script defer src=d.js></script><script async src=a.js></script><script src=falta.js onerror="O.push('falla')"></script><script>O.push(document.currentScript.tagName + typeof B)</script>
        <script type=module>import def, { x, sube, y as z } from './m.js'; import * as todo from './m.js'; O.push('mod' + def + x + z + Object.keys(todo)); sube(); O.push(x + import.meta.url); const d = await import('./din.js'); O.push(d.default)</script><script nomodule>O.push('mal')</script><script type=text/plantilla>O.push('mal')</script><script>O.push('ult</body>"#);
    let net = [("/dir/b.js", "var B = 2; O.push('b')"), ("d.js", "O.push('d' + document.readyState)"), ("/a.js", "O.push('a')"), ("/m.js", "import { w } from './n.js'; export default 7; export let x = w; export function sube() { x++ } export { y } from './n.js'"), ("/n.js", "export const w = 1, y = 5; O.push('n')"), ("/din.js", "export default 'din'"), ("/datos.json", r#"{"a":[1,2]}"#), ("/eco", "hola")];
    drive(&mut p, &net, 2000); let r = pev(&mut p, "O.sort().join('|')"); let l = log(&mut p); assert_eq!(r, "1|2https://prueba.test/dir/pag.html?a=1#x|SCRIPTnumber|a|b|din|dinteractive|dwtrue|falla|mod715default,sube,x,y|n"); assert!(l.contains("SyntaxError") && l.contains("falta.js"), "{l}");
    assert_eq!(pev(&mut p, "document.getElementById('w').textContent"), "w");
    let mut q = load(r#"<script>var O = []; addEventListener('DOMContentLoaded', () => O.push('leida'))</script><script src=esc.js></script><script>O.push('luego' + typeof B)</script>"#); drive(&mut q, &[("esc.js", "document.write('<script src=b.js><\\/script><script>O.push(\"tras\" + B)<\\/script>'); O.push('esc')"), ("b.js", "var B = 2; O.push('b')")], 1000); assert_eq!(pev(&mut q, "O.join()"), "esc,b,tras2,luegonumber,leida");
    pev(&mut p, "O = []; fetch('/datos.json').then(r => (O.push(r.ok, r.status, r.url, r.type), r.json())).then(j => O.push(j.a[1])); fetch('no').then(r => O.push(r.status)); fetch('/eco', { method: 'post', body: new URLSearchParams({ a: 'b c' }) }).then(r => O.push(r.headers.get('X-Prueba'))); var x = new XMLHttpRequest; x.open('GET', '/eco'); x.onload = () => O.push(x.status + x.responseText + x.readyState); x.send(); 0");
    drive(&mut p, &net, 1000); assert_eq!(pev(&mut p, "O.map(String).sort().join('|')"), "2|200|200hola4|404|POST a=b+c|basic|https://prueba.test/datos.json|true"); assert_eq!(log(&mut p), "");
    pev(&mut p, "O = []; var s = document.createElement('script'); s.src = 'b.js'; s.onload = () => O.push('ok' + B); B = 0; document.head.append(s); var t = document.createElement('script'); t.textContent = 'O.push(\"ya\")'; document.body.append(t); O.push('fin'); var u = document.createElement('div'); u.innerHTML = '<script>O.push(\"mal\")<\\/script>'; document.body.append(u); 0"); drive(&mut p, &net, 1000); assert_eq!(pev(&mut p, "O.join()"), "ya,fin,b,ok2");
}
/// Direcciones, lo que preguntan, y textos en codificaciones de antes.
#[test] fn direcciones_y_letras() { all(r#"<body><a id=a href="http://x:y@h.com:81/p?q#r">e</a><a id=b href="http://[">m</a><a id=c>n</a>"#, r#"
    var f = (g, ...a) => { try { return String(g(...a)) } catch (e) { return e.name } }, u = new URL('http://a.com/p?a=1&b=2'), q = u.searchParams; q.set('a', 'ñ'); q.delete('b'); u.search = '?c=3&c=4'; [u.href, q === u.searchParams, q.getAll('c'), q.size, u.search].join('|') ==> http://a.com/p?c=3&c=4|true|3,4|2|?c=3&c=4
    u.host = 'b.org:90'; u.username = 'yo'; u.password = 'a:b'; u.hash = 'x y'; u.protocol = 'https'; u.pathname = 'z/../w?'; u.port = '443'; u.href ==> https://yo:a%3Ab@b.org/w%3F?c=3&c=4#x%20y
    [f(() => new URL('x')), f(() => new URL('x', '')), f(() => new URL('//h/x', 'https://a')), f(() => new URL()), URL.canParse('a:b'), URL.parse('x'), f(() => { u.href = 'nada' })].join('|') ==> TypeError|TypeError|https://h/x|TypeError|true||TypeError
    [new URLSearchParams({ b: 1, a: 'x y' }), new URLSearchParams([['a', 'b'], new Set(['c', 'd'])]), new URLSearchParams('?a=%f0%9f%92%a9&b=%zz+&&=c'), f(() => new URLSearchParams([['a']])), new URLSearchParams(new URLSearchParams('m=n')), new URLSearchParams('a~b=*(').toString()].join('|') ==> b=1&a=x+y|a=b&c=d|a=%F0%9F%92%A9&b=%25zz+&=c|TypeError|m=n|a%7Eb=*%28
    var p = new URLSearchParams('z=1&a=2&z=3&b=4'), l = []; for (const [k, v] of p) { l.push(k + v); if (k === 'a') p.delete('b'); } p.sort(); p.append('a', '\ud800'); [l, p, p.has('a', '2'), p.has('a', '9'), p.get('no')].join('|') ==> z1,a2,z3|a=2&z=1&z=3&a=%EF%BF%BD|true|false|
    var a = document.getElementById('a'), b = document.getElementById('b'), c = document.getElementById('c'); [a.username, a.password, a.host, a.search, a.origin, b.href, b.protocol, b.host, c.protocol, c.href].join('|') ==> x|y|h.com:81|?q|http://h.com:81|http://[|:||:|
    a.host = 'k.com'; a.pathname = 'ñ'; a.search = ''; a.getAttribute('href') ==> http://x:y@k.com:81/%C3%B1#r
    var t = (l, ...b) => { try { return new TextDecoder(l).decode(new Uint8Array(b)) } catch (e) { return e.name } }; [t('shift_jis', 0x93, 0xFA, 0x96, 0x7B), t('euc-kr', 0xC7, 0xD1), t('big5', 0xA4, 0xA4), t('windows-1251', 0xCF), t('gb18030', 0x94, 0x39, 0xDA, 0x33), t('iso-8859-8-i', 0xE0), t('replacement', 1), t('iso-2022-kr', 1), new TextDecoder('csisolatin5').encoding, new TextDecoder('\n SJIS ').encoding].join() ==> 日本,한,中,П,💩,א,RangeError,RangeError,windows-1254,shift_jis
    var d = new TextDecoder('iso-2022-jp'), o = ''; for (const c of [0x1B, 0x24, 0x42, 0x46, 0x7C, 0x4B, 0x5C, 0x1B, 0x28, 0x42, 0x21]) o += d.decode(new Uint8Array([c]), { stream: true }); o + d.decode() + d.decode(new Uint8Array([0x24])) ==> 日本!$
    var d = new TextDecoder('utf-8', { fatal: true }); [f(() => d.decode(new Uint8Array([0xC3]), { stream: true })), f(() => d.decode(new Uint8Array([0xB1]), { stream: true })), f(() => d.decode(new Uint8Array([0xC3]))), f(() => d.decode(new Uint8Array([65])))].join() ==> ,ñ,TypeError,A
    [document.characterSet, document.charset, document.inputEncoding].join() ==> UTF-8,UTF-8,UTF-8
    ['\u1E9B\u0323'.normalize('NFKD').length, '한글'.normalize('NFD').length, '\u1112\u1161\u11AB'.normalize(), 'ｶﾞ'.normalize('NFKC'), '\uD800a\u0301'.normalize() === '\uD800á', f(() => 'a'.normalize('x'))].join() ==> 3,6,한,ガ,true,RangeError
"#); }
#[test] fn ventana() { all(r#"<body><a id=a href="../x?q=1#z">e</a><img id=i src=f.png><style id=s>p { color: red }</style><p id=p>t</p>"#, r#"
    var u = new URL('../c/d?x=1&y=a%20b#h', 'https://u:p@ej.com:8080/a/b/'); [u.href, u.host, u.searchParams.get('y'), u.origin].join('|') ==> https://u:p@ej.com:8080/a/c/d?x=1&y=a%20b#h|ej.com:8080|a b|https://ej.com:8080
    u.searchParams.append('z', 'ñ&'); u.search ==> ?x=1&y=a+b&z=%C3%B1%26
    document.getElementById('a').href + document.getElementById('a').hash + document.getElementById('a').getAttribute('href') ==> https://prueba.test/x?q=1#z#z../x?q=1#z
    localStorage.setItem('k', 1); localStorage.otro = 'b'; localStorage.getItem('k') + localStorage.length + localStorage.k + Object.keys(localStorage) + localStorage.getItem('nada') ==> 121k,otronull
    delete localStorage.otro; localStorage.removeItem('k'); localStorage.length + sessionStorage.length ==> 0
    document.cookie = 'a=1; path=/'; document.cookie = 'b=2'; document.cookie = 'a=; max-age=0; path=/'; document.cookie ==> b=2
    history.pushState({ n: 1 }, '', '/otra?z'); location.pathname + history.state.n + history.length ==> /otra12
    try { history.pushState(null, '', 'https://otro.com/') } catch (e) { e.name } ==> SecurityError
    atob(btoa('hola')) + btoa('ab') ==> holaYWI=
    new TextDecoder().decode(new TextEncoder().encode('ñ€')) ==> ñ€
    var u = s => new Uint8Array(Uint16Array.from({ length: s.length }, (_, i) => s.charCodeAt(i)).buffer), d = new TextDecoder('UTF-16LE'), b = u('<añ😀\ud800'); [d.encoding, d.decode(b) === '<añ😀\ufffd', d.decode(b.subarray(0, 7), { stream: true }).length, d.decode(b.subarray(7, 9), { stream: true }).length, d.decode(b.subarray(9, 10)), new TextDecoder('utf-16be').decode(new Uint8Array([0, 65, 0x20, 0xAC]))].join() ==> utf-16le,true,3,0,😀,A€
    var t = (l, o, ...b) => { try { return new TextDecoder(l, o).decode(new Uint8Array(b)) } catch (e) { return e.name } }; [t('latin1', {}, 0xE1, 0x80), t('utf-8', { fatal: true }, 0xC3), t('utf-8', {}, 0xC3, 65), t('nada', {}), t(undefined, {}, 0xEF, 0xBB, 0xBF, 66), t('utf8', { ignoreBOM: true }, 0xEF, 0xBB, 0xBF, 66).length, t(' UTF8 ', { fatal: true }, 0xC3, 0xB1), t('utf-16', { fatal: true }, 0, 0xD8)].join() ==> á€,TypeError,�A,RangeError,B,2,ñ,TypeError
    matchMedia('(min-width: 500px)').matches + '' + matchMedia('(max-width: 500px)').matches ==> truefalse
    CSS.supports('display', 'grid') + '' + CSS.supports('(backdrop-filter: blur(1px))') + CSS.supports('writing-mode', 'vertical-rl') ==> truetruefalse
    getComputedStyle(p).color ==> rgb(255, 0, 0)
    s.textContent = 'p { color: lime }'; getComputedStyle(p).color ==> rgb(0, 255, 0)
    s.sheet.insertRule('p { margin-left: 7px }', 0); getComputedStyle(p).marginLeft + getComputedStyle(p).color ==> 7pxrgb(0, 255, 0)
    s.remove(); getComputedStyle(p).color ==> rgb(0, 0, 0)
    class Mi extends HTMLElement { static observedAttributes = ['v']; constructor() { super(); this.c = 1 } connectedCallback() { this.innerHTML = '<i>' + this.c + '</i>' } attributeChangedCallback(n, a, b) { this.c = n + a + b } } customElements.define('mi-eti', Mi); p.innerHTML = '<mi-eti v=3></mi-eti>'; p.innerHTML ==> <mi-eti v="3"><i>vnull3</i></mi-eti>
    var m = document.createElement('mi-eti'); (m instanceof Mi) + m.outerHTML + (new Mi).tagName ==> true<mi-eti></mi-eti>MI-ETI
    typeof crypto.randomUUID() + crypto.getRandomValues(new Uint8Array(4)).length ==> string4
    navigator.language + navigator.onLine + typeof performance.now() ==> es-EStruenumber
    structuredClone(new Map([[1, { a: new Date(0) }]])).get(1).a.getTime() ==> 0
    a.toString() ==> https://prueba.test/x?q=1#z
    fetch.toString().includes('[native code]') + '' + document.createElement.toString().includes('[native code]') ==> truetrue
"#); }
#[test] fn hojas() { all(r#"<head><style id=s>/* c */ @import url("x.css") screen; :root{--a: 1px;--b:{x:1}} a,  b{color:red;color:-webkit-nada;background:#FFF url(a.png) center/cover no-repeat} @media screen and (min-width: 1px), print{p{color:lime;border:1px solid blue}} @supports (display:grid){i{top:0}} @layer x{u{top:0}} @layer y; @font-face{font-family:F} @keyframes k{from{top:0}to{top:1px}} .n{top:1px;&:hover{left:2px} right:3px}</style><style id=v></style></head><body><p id=p>t</p>"#, r#"
    var R = s.sheet.cssRules; R.length + ' ' + [...R].map(r => r.constructor.name).join() ==> 10 CSSImportRule,CSSStyleRule,CSSStyleRule,CSSMediaRule,CSSSupportsRule,CSSLayerBlockRule,CSSLayerStatementRule,CSSFontFaceRule,CSSKeyframesRule,CSSStyleRule
    R[0].href + R[0].media.mediaText + R[1].selectorText + R[1].style.length + R[1].style[0] + R[1].style.getPropertyValue('--b') ==> x.cssscreen:root2--a{x:1}
    R[2].selectorText + '|' + R[2].style.color + '|' + R[2].style.backgroundColor + '|' + R[2].style.backgroundImage + '|' + R[2].style.backgroundSize + '|' + R[2].style.backgroundPosition + '|' + R[2].style.backgroundRepeat ==> a, b|red|#FFF|url(a.png)|cover|center|no-repeat
    R[2].cssText ==> a, b { color: red; background: #FFF url(a.png) center/cover no-repeat; }
    [...R[3].media].join('+') + R[3].conditionText + R[3].cssRules.length + R[3].cssRules[0].style.borderTopColor + R[3].cssRules[0].style.borderColor + (R[3].cssRules[0].parentRule === R[3]) + (R[3].cssRules[0].style.parentRule === R[3].cssRules[0]) ==> screen and (min-width: 1px)+printscreen and (min-width: 1px), print1bluebluetruetrue
    R[8].cssRules[1].keyText + R[8].name + R[9].style.cssText + R[9].cssRules[0].cssText ==> toktop: 1px; right: 3px;&:hover { left: 2px; }
    (R === s.sheet.cssRules) + '' + (s.sheet === s.sheet) + (R[2] instanceof CSSStyleRule) + (R[4] instanceof CSSSupportsRule) + (R[4] instanceof CSSConditionRule) + CSSRule.MEDIA_RULE ==> truetruetruetruetrue4
    getComputedStyle(p).color ==> rgb(0, 255, 0)
    R[3].cssRules[0].style.color = 'red'; getComputedStyle(p).color + s.textContent.includes('lime') + s.sheet.cssRules[3].cssText.replace(/\s+/g, ' ') ==> rgb(255, 0, 0)true@media screen and (min-width: 1px), print { p { color: red; border: 1px solid blue; } }
    R[3].insertRule('p { color: blue }', 1); getComputedStyle(p).color + R[3].cssRules.length ==> rgb(0, 0, 255)2
    s.sheet.deleteRule(3); getComputedStyle(p).color + s.sheet.cssRules.length ==> rgb(0, 0, 0)9
    v.sheet.insertRule('p { top: 1px }', v.sheet.cssRules.length); v.sheet.insertRule('p { color: red }', v.sheet.cssRules.length); v.sheet.insertRule('p { color: lime }'); v.sheet.cssRules.length + getComputedStyle(p).color + v.textContent ==> 3rgb(255, 0, 0)
    v.sheet.cssRules[2].selectorText = 'q'; getComputedStyle(p).color + v.sheet.cssRules[2].cssText ==> rgb(0, 255, 0)q { color: red; }
    v.append('p { color: blue }'); getComputedStyle(p).color + v.sheet.cssRules.length ==> rgb(0, 0, 255)1
    try { v.sheet.insertRule('nada') } catch (e) { e.name } ==> SyntaxError
    try { v.sheet.insertRule('p { }', 7) } catch (e) { e.name } ==> IndexSizeError
    try { new CSSRule } catch (e) { e.name } ==> TypeError
    var h = document.head, w = h.parentNode, V = v; V.remove(); (V.sheet === null) + getComputedStyle(p).color ==> truergb(0, 0, 0)
    var c = new CSSStyleSheet; c.replaceSync('p { color: red }'); c.insertRule('p { color: blue }', 1); getComputedStyle(p).color + c.cssRules.length + c.ownerNode ==> rgb(0, 0, 0)2null
    document.adoptedStyleSheets = [c]; getComputedStyle(p).color + document.querySelectorAll('style').length + document.styleSheets.length ==> rgb(0, 0, 255)11
    c.deleteRule(1); getComputedStyle(p).color ==> rgb(255, 0, 0)
    c.cssRules[0].style.setProperty('color', 'lime', 'important'); getComputedStyle(p).color + c.cssRules[0].cssText ==> rgb(0, 255, 0)p { color: lime !important; }
    var e = new CSSStyleSheet; e.replaceSync('p { color: blue !important }'); document.adoptedStyleSheets.push(e); getComputedStyle(p).color + document.adoptedStyleSheets.length ==> rgb(0, 0, 255)2
    document.adoptedStyleSheets = []; getComputedStyle(p).color ==> rgb(0, 0, 0)
    try { document.adoptedStyleSheets = [s.sheet] } catch (e) { e.name } ==> NotAllowedError
    var t = p.style; p.setAttribute('style', 'background: red; margin: 1px 2px'); t.backgroundColor + t.marginLeft + t.margin + t.length + t[7] ==> red2px1px 2px12background-color
    t.backgroundColor = 'blue'; getComputedStyle(p).backgroundColor + t.cssText ==> rgb(0, 0, 255)background: red; margin: 1px 2px; background-color: blue;
    t.background = 'lime'; t.backgroundColor + '|' + t.cssText ==> lime|margin: 1px 2px; background: lime;
    t.marginTop = ''; t.marginTop + '|' + t.marginRight + '|' + t.margin ==> |2px|
    t.cssText = 'border: 0; color: var(--x); background: var(--y); color: '; t.borderTop + t.borderTopWidth + '|' + t.backgroundColor + '|' + t.background + '|' + t.color ==> 0px0px||var(--y)|var(--x)
    t.setProperty('top', '1px', 'important'); t.getPropertyPriority('top') + t.getPropertyPriority('color') + t.getPropertyValue('top') ==> important1px
"#); }
#[test] fn flujos_y_consola() {
    let mut p = load("<body><div id=a></div>"); drive(&mut p, &[], 100); pev(&mut p, r#"var O = []; (async () => {
        const r = new ReadableStream({ start(c) { c.enqueue('uno'); c.enqueue('dos'); c.close() } }); for await (const x of r) O.push(x);
        const t = new TransformStream({ transform(x, c) { c.enqueue(x.toUpperCase()) } }); const w = t.writable.getWriter(); w.write('abc'); w.close(); O.push((await t.readable.getReader().read()).value);
        const b = new Response('ñandú').body.getReader(); let n = 0; for (;;) { const { done, value } = await b.read(); if (done) break; n += value.length } O.push(n);
        const [x, y] = new Response('tee').body.tee(); O.push(await new Response(x).text(), await new Response(y).text()); O.push('fin') })().catch(e => O.push(String(e))); 0"#);
    drive(&mut p, &[], 500); assert_eq!(pev(&mut p, "O.join()"), "uno,dos,ABC,7,tee,tee,fin");
    pev(&mut p, "console.log('%cHola %s, %d%% y %o', 'color: red', 'tú', 42.7, [1], 'más'); console.log('100%', 'x'); console.log('%s')"); assert_eq!(log(&mut p), "Hola tú, 42% y [1] más|100% x|%s");
    assert_eq!(pev(&mut p, "var s = a.attachShadow({ mode: 'open' }); s.innerHTML = '<i>x</i>'; [a.shadowRoot === s, a.innerHTML, s.firstChild.tagName, s.host === a].join()"), "true,,I,true");
}
#[test] fn paginas_xml() {
    all(r#"<?xml version="1.0" encoding="utf-8"?><!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "x"><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Uno &amp; dos</title><style>p { width: 50px } <![CDATA[ b { color: red } ]]></style><script><![CDATA[ var a = 1 < 2 && 3, X = s => new DOMParser().parseFromString(s, 'text/xml'), Z = n => new XMLSerializer().serializeToString(n) ]]></script></head><body><p id="p">hola&nbsp;<b>x</b></p></body></html>"#, r#"
    [a, document.title, document.contentType, document.compatMode, document.doctype.publicId, p.tagName, p.offsetWidth, getComputedStyle(p.lastChild).color, p.textContent.charCodeAt(4)].join('|') ==> 3|Uno & dos|application/xhtml+xml|CSS1Compat|-//W3C//DTD XHTML 1.0 Strict//EN|p|50|rgb(255, 0, 0)|160
    p.innerHTML = '<i>1</i><svg xmlns="http://www.w3.org/2000/svg"><path/></svg>'; p.outerHTML ==> <p xmlns="http://www.w3.org/1999/xhtml" id="p"><i>1</i><svg xmlns="http://www.w3.org/2000/svg"><path/></svg></p>
    try { p.innerHTML = '<b>' } catch (e) { e.name + p.children.length } ==> SyntaxError2
    Z(X('<?xml version="1.0"?><!DOCTYPE a PUBLIC "p" "s"><!--c--><a b="1&amp;2" c="x&#9;y">t&lt;<![CDATA[<z>]]><?pi da ta?></a>')) ==> <!DOCTYPE a PUBLIC "p" "s"><!--c--><a b="1&amp;2" c="x&#9;y">t&lt;<![CDATA[<z>]]><?pi da ta?></a>
    ['<a><b></a>', '<a>&nada;</a>', '', '<a/><b/>', '<a b="1" b="2"/>', '<p:a/>', '<a b=1/>', '<a>]]></a>', '<a><!--b--c--></a>', '<a b="<"/>', 'x<a/>', '<a></a>'].every(s => X(s).documentElement.localName === 'parsererror') ==> true
    Z(X('<!DOCTYPE a [<!ENTITY uno "1<i/>&dos;"><!ENTITY dos "2">]><a x="&dos;">&uno;</a>')) ==> <!DOCTYPE a><a x="2">1<i/>2</a>
    var l = 'abcdef', e = [...l].map((c, i) => `<!ENTITY ${c} "${i ? `&${l[i - 1]};`.repeat(10) : 'x'.repeat(10)}">`).join(''); X(`<!DOCTYPE a [${e}]><a>&f;</a>`).documentElement.localName + X('<!DOCTYPE a [<!ENTITY a "&b;"><!ENTITY b "&a;">]><a>&a;</a>').documentElement.localName ==> parsererrorparsererror
    Z(X('<r xmlns:q="u:q"><q:a q:b="1" xmlns="u:d"><c/></q:a></r>')) ==> <r xmlns:q="u:q"><q:a q:b="1" xmlns="u:d"><c/></q:a></r>
    e = document.createElementNS('u:z', 'p:x'); e.setAttributeNS('u:w', 'w:y', '1'); e.setAttributeNS('u:v', 'v', '2'); Z(e) ==> <p:x xmlns:p="u:z" xmlns:w="u:w" w:y="1" xmlns:ns1="u:v" ns1:v="2"/>
    Z(document.createElementNS('http://www.w3.org/1999/xhtml', 'br')) ==> <br xmlns="http://www.w3.org/1999/xhtml" />
    "#);
    all(r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><title>Dib</title><rect id="r" width="10" height="10" fill="lime"/><script>var k = document.documentElement.tagName</script></svg>"#, r#"[k, document.title, document.contentType, document.body, document.head, getComputedStyle(r).fill].join('|') ==> svg|Dib|image/svg+xml|||rgb(0, 255, 0)"#);
    all(r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><body><p>uno<script>var q = 1</script></body></html>"#, r#"q + document.body.firstChild.localName + document.querySelector('p').firstChild.data ==> 1parsererroruno"#);
}
#[test] fn paginas_hostiles() {
    // Se corta lo que no acaba, sin perder la página ni bloquear el resto.
    let mut p = load("<body><p id=p>hola</p><script>var n = 0; setInterval(() => n++, 5); function f() { f() } try { f() } catch (e) { var m = e.name }</script>"); drive(&mut p, &[], 100); assert_eq!(pev(&mut p, "m + (n > 3)"), "RangeErrortrue");
    // Un bucle sin fin no retiene a quien llama más de lo acordado.
    let mut p = load("<body><script>for (;;) {}</script><p>x"); for _ in 0..5 { let t = Instant::now(); let more = Page::js(&mut p, |v| v.pump(Duration::from_millis(8))); assert_eq!(more, Some(true)); assert!(t.elapsed() < Duration::from_millis(60), "{:?}", t.elapsed()); }
    // Un árbol de 20.000 niveles, medido y copiado.
    let mut p = load("<body><div id=a></div>"); drive(&mut p, &[], 100); assert_eq!(pev(&mut p, "var x = a; for (var i = 0; i < 20000; i++) { var y = document.createElement('div'); x.appendChild(y); x = y } x.textContent = 'fin'; a.offsetHeight >= 0 && a.textContent + a.cloneNode(true).innerHTML.length"), "fin220003"); assert!(p.as_mut().unwrap().update() || true);
    assert_eq!(pev(&mut p, "function g(k) { try { return g(k + 1) } catch (e) { return a.offsetHeight >= 0 } } g(0)"), "true");
    // Un número enorme no se come el tiempo ni la memoria.
    let t = Instant::now(); let r = pev(&mut p, "try { var b = 3n; for (;;) b = b * b } catch (e) { e.name }"); assert_eq!(r, "RangeError"); assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    // Memoria: se apaga el JavaScript y la página sigue ahí.
    let mut p = load("<body><p id=q>sigo</p><script>var l = []; for (;;) l.push(new Array(1e5).fill(1.5))</script>"); drive(&mut p, &[], 9000); let l = log(&mut p); assert!(l.contains("memoria"), "{l}"); let p = p.unwrap(); assert!(p.js.is_none() && p.dom.text_of(0).windows(4).any(|w| w == b"sigo"));
}
#[test] fn memoria_de_nodos() {
    let mut p = load("<body><div id=a></div>"); drive(&mut p, &[], 100);
    assert_eq!(pev(&mut p, "a.dato = { x: 1 }; a.addEventListener('z', () => window.z = 1); var suelto = document.createElement('p'); suelto.innerHTML = '<b>k</b>'; suelto.firstChild.dato = 5; for (var i = 0; i < 60000; i++) { var e = document.createElement('div'); e.innerHTML = '<i>uno</i><i>dos</i>'; e.firstChild.k = 1; } 1"), "1");
    Page::js(&mut p, |v| v.gc()); let n = p.as_ref().unwrap().dom.n.0.len(); assert!(n < 180_000, "{n} nodos"); assert_eq!(pev(&mut p, "a.dispatchEvent(new Event('z')); a.dato.x + suelto.firstChild.dato + z"), "7"); let n = p.as_ref().unwrap().dom.n.0.iter().filter(|x| x.fl & crate::html::FREE == 0).count(); assert!(n < 30, "{n} nodos vivos");
}
/// Cuánto cuesta tener JavaScript en una página: `cargo test coste -- --ignored --nocapture`.
#[test] #[ignore] fn coste() {
    for _ in 0..3 { let t = Instant::now(); let mut p = load("<body><script>var a = 1</script>"); let boot = t.elapsed(); let (b, g) = Page::js(&mut p, |v| (v.h.bytes, v.h.objs.len())).unwrap(); let t = Instant::now(); drive(&mut p, &[], 200); println!("montar {boot:?}, {} KB, {g} objetos; ejecutar {:?}", b / 1024, t.elapsed()); }
    let mut p = load("<body><div id=a></div>"); drive(&mut p, &[], 100); for (n, s) in [("crear 1e5 nodos", "for (var i = 0; i < 1e5; i++) { var e = document.createElement('div'); e.className = 'c'; a.appendChild(e) } 0"), ("recorrer hijos", "var n = 0; for (var e = a.firstChild; e; e = e.nextSibling) n++; n"), ("buscar 1e4 veces", "for (var i = 0; i < 1e4; i++) document.getElementById('a'); 0"), ("innerHTML 1000", "for (var i = 0; i < 1000; i++) a.innerHTML = '<ul><li>a<li>b</ul>'.repeat(10); 0"), ("eventos 1e5", "a.addEventListener('k', () => n++); for (var i = 0; i < 1e5; i++) a.dispatchEvent(new Event('k')); 0")] { let t = Instant::now(); let r = pev(&mut p, s); println!("{n}: {:?} {r}", t.elapsed()); }
}
/// Trabajadores: lo que ven, los mensajes con memorias, puertos, `importScripts`, errores y despidos.
#[test] fn pagina_trabajadores() { all(r#"<!doctype html><script>
    var hecho = s => URL.createObjectURL(new Blob([s])), r = {}, w = new Worker(hecho(`onmessage = e => { const d = e.data; if (d === 'fin') return close(); if (e.ports[0]) { e.ports[0].onmessage = m => e.ports[0].postMessage(m.data * 2); return; } if (d.a) { d.v[0] = 9; postMessage({ suma: d.v.reduce((a, b) => a + b), mismo: d.v.buffer === d.a, v: d.v.subarray(1), m: new Map([[1, d.f]]) }, [d.a]); return; } postMessage([typeof window, typeof document, typeof HTMLElement, typeof localStorage, typeof fetch, self instanceof WorkerGlobalScope, String(self), location.protocol, name, self === globalThis, typeof OffscreenCanvas, typeof WebGL2RenderingContext, d].join()); }`), { name: 'yo' });
    w.onmessage = e => { r.ultimo = e.data; r.n = (r.n || 0) + 1 }; w.postMessage('hola');
    var orden = [], w2 = new Worker(hecho(`let n = 0; importScripts('https://prueba.test/tr-a.js', 'https://prueba.test/tr-b.js'); postMessage(A + B); onmessage = e => { n++; postMessage(n + ':' + e.data) }`)); w2.onmessage = e => orden.push(e.data); for (let i = 0; i < 5; i++) w2.postMessage(i);
    var lento = new Worker(hecho(`for (let i = 0; ; i++) if (i % 1e6 === 0) postMessage(i)`)), pasos = 0; lento.onmessage = () => pasos++; var nieto = new Worker(hecho(`const w = new Worker(URL.createObjectURL(new Blob(['onmessage = e => postMessage(e.data + 1)']))); w.onmessage = e => postMessage(e.data + 1); w.postMessage(1)`)); nieto.onmessage = e => r.nieto = e.data;
    var pinta = new Worker(hecho(`const c = new OffscreenCanvas(4, 4), g = c.getContext('2d'); g.fillStyle = 'red'; g.fillRect(0, 0, 4, 4); const x = new OffscreenCanvas(4, 4).getContext('webgl'); x.clearColor(0, 1, 0, 1); x.clear(16384); const p = new Uint8Array(4); x.readPixels(0, 0, 1, 1, 6408, 5121, p); postMessage([g.getImageData(0, 0, 1, 1).data.join(), p.join()])`)); pinta.onmessage = e => r.pinta = e.data; r.fotos = []; for (const f of ['iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC', 'iVBORw0KGgoAAAANSUhEUgAAAAUAAAADCAIAAADUVFKvAAAAEUlEQVR4nGP4z8CAjFA4WPgAdcgO8sXpS+wAAAAASUVORK5CYII=']) { const w = new Worker(hecho(`onmessage = async e => { const b = await createImageBitmap(new Blob([Uint8Array.from(atob(e.data), c => c.charCodeAt(0))])); postMessage(b, [b]) }`)); w.onmessage = e => r.fotos.push(e.data.width + 'x' + e.data.height); w.postMessage(f); } var saca = new Worker(hecho(`const c = new OffscreenCanvas(3, 2), g = c.getContext('2d'); g.fillStyle = 'blue'; g.fillRect(0, 0, 3, 2); const b = c.transferToImageBitmap(); postMessage([b, new ImageData(new Uint8ClampedArray([1, 2, 3, 255]), 1, 1), b], [b])`)); saca.onmessage = e => { const [b, d, b2] = e.data, g = new OffscreenCanvas(3, 2).getContext('2d'); g.drawImage(b, 0, 0); r.saca = [b instanceof ImageBitmap, b === b2, b.width, b.height, g.getImageData(2, 1, 1, 1).data.join('.'), d instanceof ImageData, d.data.join('.')].join(); }; var f = s => { try { return s() } catch (e) { return e.name } }, f32 = new Float32Array([1, 2, 3, 4])</script>"#, r##"
    r.ultimo ==> undefined,undefined,undefined,undefined,function,true,[object DedicatedWorkerGlobalScope],blob:,yo,true,function,function,hola
    orden.join() ==> ab,1:0,2:1,3:2,4:3,5:4
    r.nieto + r.pinta.join('|') ==> 3255,0,0,255|0,255,0,255
    [new URL('blob:https://a.b:8/x').origin, new URL('blob:https://a.b/x').protocol].join() ==> https://a.b:8,blob:
    pasos > 1 ==> true
    lento.terminate(); w.postMessage({ a: f32.buffer, v: f32, f: new Date(5) }); 1 ==> 1
    [r.ultimo.suma, r.ultimo.mismo, [...r.ultimo.v], r.ultimo.v instanceof Float32Array, +r.ultimo.m.get(1), f32[0]].join() ==> 18,true,2,3,4,true,5,1
    r.c = new MessageChannel; r.c.port1.onmessage = e => r.doble = e.data; w.postMessage(0, [r.c.port2]); r.c.port1.postMessage(21); 1 ==> 1
    espera
    r.doble ==> 42
    r.n = 0; w.postMessage('fin'); w.postMessage('hola'); 1 ==> 1
    r.fotos.sort().join() ==> 1x1,5x3
    r.saca ==> true,true,3,2,0.0.255.255,true,1.2.3.255
    [r.n, f(() => new Worker('https://otro.test/x.js')), f(() => new Worker), w instanceof EventTarget, String(w)].join() ==> 0,SecurityError,TypeError,true,[object Worker]
"##);
    let mut p = load("<script>var m = ''; for (const s of ['null.x', 'importScripts(\"nada.js\")', 'esto no es']) new Worker(URL.createObjectURL(new Blob([s]))).onerror = e => { m += e.message + '|' }; new Worker('nada.js').onerror = e => { m += 'no está|' }</script>"); drive(&mut p, &[], 1000); let (m, l) = (pev(&mut p, "m"), log(&mut p)); for w in ["TypeError", "importScripts", "SyntaxError", "no está"] { assert!(m.contains(w) && (w == "no está" || l.contains(w)), "{m}\n{l}"); }
}
/// WebGL visto desde un guion: un triángulo, sus objetos, texturas, sitios donde dibujar, preguntas y errores.
#[test] fn pagina_webgl() { all(r#"<!doctype html><canvas id=c width=16 height=16></canvas><canvas id=c2 width=8 height=8></canvas><canvas id=d width=4 height=4></canvas><canvas id=foto width=2 height=2></canvas><script>
    var g = c.getContext('webgl', { antialias: false, alpha: false }), h = c2.getContext('webgl2'), f = s => { try { return s() } catch (e) { return e.name } }, px = (g, x, y) => { const p = new Uint8Array(4); g.readPixels(x, y, 1, 1, g.RGBA, g.UNSIGNED_BYTE, p); return [...p].join() };
    var prog = (g, v, f) => { const p = g.createProgram(); for (const [t, s] of [[g.VERTEX_SHADER, v], [g.FRAGMENT_SHADER, f]]) { const x = g.createShader(t); g.shaderSource(x, s); g.compileShader(x); if (!g.getShaderParameter(x, g.COMPILE_STATUS)) throw Error(g.getShaderInfoLog(x)); g.attachShader(p, x); g.deleteShader(x); } g.linkProgram(p); if (!g.getProgramParameter(p, g.LINK_STATUS)) throw Error(g.getProgramInfoLog(p)); return p; };
    var p = prog(g, 'attribute vec2 a; uniform mat3 m; varying vec2 uv; void main() { uv = a * .5 + .5; gl_Position = vec4((m * vec3(a, 1.)).xy, 0., 1.); }', 'precision mediump float; uniform vec4 color; uniform float k[2]; uniform sampler2D t; varying vec2 uv; void main() { gl_FragColor = k[1] > .5 ? texture2D(t, uv) : color; }');
    var b = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, b); g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), g.STATIC_DRAW); g.useProgram(p); var a = g.getAttribLocation(p, 'a'); g.enableVertexAttribArray(a); g.vertexAttribPointer(a, 2, g.FLOAT, false, 0, 0); var U = n => g.getUniformLocation(p, n), r, tx</script>"#, r##"
    [g instanceof WebGLRenderingContext, h instanceof WebGL2RenderingContext, String(g), String(h), g.canvas === c, g === c.getContext('webgl'), g.drawingBufferWidth, WebGLRenderingContext.TRIANGLES, h.UNIFORM_BUFFER, g.UNIFORM_BUFFER, f(() => new WebGLBuffer), b instanceof WebGLBuffer, g.getContextAttributes().alpha].join() ==> true,true,[object WebGLRenderingContext],[object WebGL2RenderingContext],true,true,16,4,35345,,TypeError,true,false
    g.uniformMatrix3fv(U('m'), false, [1, 0, 0, 0, 1, 0, 0, 0, 1]); g.uniform4f(U('color'), 1, .5, 0, 1); g.clearColor(0, 0, 1, 1); g.clear(g.COLOR_BUFFER_BIT); g.drawArrays(g.TRIANGLES, 0, 3); [px(g, 2, 2), px(g, 15, 15), g.getError()].join('|') ==> 255,128,0,255|0,0,255,255|0
    (() => { const k = d.getContext('2d'); k.drawImage(c, 0, 0, 4, 4); return [...k.getImageData(0, 3, 1, 1).data].join() + '|' + [...k.getImageData(3, 0, 1, 1).data].join() })() ==> 255,128,0,255|0,0,255,255
    [[...g.getUniform(p, U('color'))], g.getUniform(p, U('m')).length, U('nada'), U('k[1]') instanceof WebGLUniformLocation, g.getProgramParameter(p, g.ACTIVE_ATTRIBUTES), g.getActiveAttrib(p, 0).name, g.getActiveAttrib(p, 0).type === g.FLOAT_VEC2].join() ==> 1,0.5,0,1,9,,true,1,a,true
    r = []; for (let i = 0; i < g.getProgramParameter(p, g.ACTIVE_UNIFORMS); i++) { const u = g.getActiveUniform(p, i); r.push(u.name + ':' + u.size + ':' + u.type.toString(16)) } r.sort().join() ==> color:1:8b52,k[0]:2:1406,m:1:8b5b,t:1:8b5e
    for (const x of [-1, 1, -1, 1]) { g.uniformMatrix3fv(U('m'), false, [x, 0, 0, 0, 1, 0, 0, 0, 1]); g.drawArrays(g.TRIANGLES, 0, 3); } [px(g, 2, 2), px(g, 13, 2), g.getError()].join('|') ==> 255,128,0,255|255,128,0,255|0
    (() => { const k = foto.getContext('2d'); k.fillStyle = 'red'; k.fillRect(0, 0, 1, 1); k.fillStyle = 'lime'; k.fillRect(1, 0, 1, 1); k.fillStyle = 'rgba(0,0,255,.5)'; k.fillRect(0, 1, 2, 1); tx = g.createTexture(); g.bindTexture(g.TEXTURE_2D, tx); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, true); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, foto); for (const k of [g.TEXTURE_MIN_FILTER, g.TEXTURE_MAG_FILTER]) g.texParameteri(g.TEXTURE_2D, k, g.NEAREST); g.uniform1fv(U('k'), [0, 1]); g.uniform1i(U('t'), 0); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); return [px(g, 2, 13), px(g, 13, 13), px(g, 2, 2), g.getError()].join('|') })() ==> 255,0,0,255|0,255,0,255|0,0,255,255|0
    g.texSubImage2D(g.TEXTURE_2D, 0, 0, 0, 1, 1, g.RGBA, g.UNSIGNED_BYTE, new Uint8Array([9, 8, 7, 255])); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); [px(g, 2, 2), g.getParameter(g.TEXTURE_BINDING_2D) === tx, g.getParameter(g.CURRENT_PROGRAM) === p, g.getParameter(g.ARRAY_BUFFER_BINDING) === b, g.isTexture(tx), f(() => g.isBuffer(tx))].join('|') ==> 9,8,7,255|true|true|true|true|TypeError
    (() => { const t = g.createTexture(), fb = g.createFramebuffer(), rb = g.createRenderbuffer(); g.bindTexture(g.TEXTURE_2D, t); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, 4, 4, 0, g.RGBA, g.UNSIGNED_BYTE, null); g.bindFramebuffer(g.FRAMEBUFFER, fb); const s = g.checkFramebufferStatus(g.FRAMEBUFFER); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, t, 0); g.bindRenderbuffer(g.RENDERBUFFER, rb); g.renderbufferStorage(g.RENDERBUFFER, g.DEPTH_COMPONENT16, 4, 4); g.framebufferRenderbuffer(g.FRAMEBUFFER, g.DEPTH_ATTACHMENT, g.RENDERBUFFER, rb); const s2 = g.checkFramebufferStatus(g.FRAMEBUFFER) === g.FRAMEBUFFER_COMPLETE; g.clearColor(1, 1, 0, 1); g.clear(g.COLOR_BUFFER_BIT); const a = px(g, 1, 1); g.bindFramebuffer(g.FRAMEBUFFER, null); g.bindTexture(g.TEXTURE_2D, tx); return [s !== g.FRAMEBUFFER_COMPLETE, s2, a, px(g, 2, 2), g.getError()].join('|') })() ==> true|true|255,255,0,255|9,8,7,255|0
    g.enable(1); g.enable(1); [g.getError(), g.getError(), f(() => g.uniform1f({}, 1)), f(() => WebGLRenderingContext.prototype.clear.call({}, 1)), (g.uniform2f(U('color'), 1, 2), g.getError()), (g.useProgram(null), g.drawArrays(g.TRIANGLES, 0, 3), g.getError())].join() ==> 1280,0,TypeError,TypeError,1282,1282
    r = g.createShader(g.FRAGMENT_SHADER); g.shaderSource(r, 'precision mediump float;\nvoid main() { gl_FragColor = vec4(q); }'); g.compileShader(r); [g.getShaderParameter(r, g.COMPILE_STATUS), g.getShaderInfoLog(r).startsWith('ERROR: 0:2'), g.getShaderPrecisionFormat(g.FRAGMENT_SHADER, g.HIGH_FLOAT).precision, g.getParameter(g.VERSION), h.getParameter(h.VERSION), g.getParameter(g.MAX_TEXTURE_SIZE) >= 4096].join('|') ==> false|true|23|WebGL 1.0|WebGL 2.0|true
    r = g.getExtension('OES_vertex_array_object'); [g.getSupportedExtensions().includes('OES_vertex_array_object'), h.getSupportedExtensions().includes('OES_vertex_array_object'), g.getExtension('oes_VERTEX_array_object') === r, r.createVertexArrayOES() instanceof WebGLVertexArrayObject, g.getExtension('nada'), g.getExtension('ANGLE_instanced_arrays').VERTEX_ATTRIB_ARRAY_DIVISOR_ANGLE].join() ==> true,false,true,true,,35070
    (() => { const p = prog(h, `#version 300 es\nin vec2 a; in float x; flat out int id; void main() { id = gl_InstanceID; gl_Position = vec4(a.x * .5 + x, a.y, 0, 1); }`, `#version 300 es\nprecision highp float; flat in int id; layout(std140) uniform B { vec4 c[2]; }; out vec4 o; void main() { o = c[id]; }`); h.useProgram(p); const v = h.createVertexArray(); h.bindVertexArray(v); const put = (n, l, k, d) => { h.bindBuffer(h.ARRAY_BUFFER, h.createBuffer()); h.bufferData(h.ARRAY_BUFFER, new Float32Array(l), h.STATIC_DRAW); const i = h.getAttribLocation(p, n); h.enableVertexAttribArray(i); h.vertexAttribPointer(i, k, h.FLOAT, false, 0, 0); h.vertexAttribDivisor(i, d); }; put('a', [-1, -1, 1, -1, -1, 1, 1, 1], 2, 0); put('x', [-.5, .5], 1, 1); h.bindBufferBase(h.UNIFORM_BUFFER, 3, h.createBuffer()); h.bufferData(h.UNIFORM_BUFFER, new Float32Array([1, 0, 0, 1, 0, 1, 0, 1]), h.STATIC_DRAW); h.uniformBlockBinding(p, h.getUniformBlockIndex(p, 'B'), 3); h.drawArraysInstanced(h.TRIANGLE_STRIP, 0, 4, 2); return [px(h, 1, 4), px(h, 6, 4), h.getError()].join('|') })() ==> 255,0,0,255|0,255,0,255|0
    U.h = f => { const p = prog(h, `#version 300 es\nvoid main() { gl_Position = vec4(0, 0, 0, 1); gl_PointSize = 64.; }`, `#version 300 es\nprecision highp float; precision highp int; out vec4 o; ` + f); h.bindVertexArray(null); h.useProgram(p); U.d = () => { h.drawArrays(h.POINTS, 0, 1); return px(h, 3, 3) + '|' + h.getError(); }; return p; }; U.h(`struct S { int a; float b; }; uniform S s; void main() { o = vec4(s == S(0, -0.), S(2143289344, 1.) == S(2143289344, 1.), S(0, 1.) != S(1, 1.), 1); }`); U.d() ==> 255,255,255,255|0
    (() => { const p = U.h(`layout(std140) uniform B { vec4 c; } b[2]; void main() { o = b[0].c + b[1].c; }`); [[1, 0, 0, 1], [0, 1, 0, 0]].forEach((l, i) => { h.bindBufferBase(h.UNIFORM_BUFFER, i + 4, h.createBuffer()); h.bufferData(h.UNIFORM_BUFFER, new Float32Array(l), h.STATIC_DRAW); h.uniformBlockBinding(p, h.getUniformBlockIndex(p, `B[${i}]`), i + 4); }); return U.d(); })() ==> 255,255,0,255|0
    (() => { U.h(`uniform highp usamplerCube t; void main() { o = vec4(texture(t, vec3(0, -1, .1))) / 255.; }`); h.bindTexture(h.TEXTURE_CUBE_MAP, h.createTexture()); for (let i = 0; i < 6; i++) h.texImage2D(h.TEXTURE_CUBE_MAP_POSITIVE_X + i, 0, h.RGBA8UI, 1, 1, 0, h.RGBA_INTEGER, h.UNSIGNED_BYTE, new Uint8Array([i * 10, 0, 0, 255])); for (const k of [h.TEXTURE_MIN_FILTER, h.TEXTURE_MAG_FILTER]) h.texParameteri(h.TEXTURE_CUBE_MAP, k, h.NEAREST); return U.d(); })() ==> 30,0,0,255|0
    (() => { g.clearColor(.2, .6, 1, 1); g.colorMask('x', [], {}, 1); g.clear(g.COLOR_BUFFER_BIT); const t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); for (const k of [g.TEXTURE_MIN_FILTER, g.TEXTURE_MAG_FILTER]) g.texParameteri(g.TEXTURE_2D, k, g.NEAREST); g.copyTexImage2D(g.TEXTURE_2D, 0, g.LUMINANCE, 0, 0, 1, 1, 0); g.useProgram(p); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); return px(g, 5, 5) + '|' + g.getError(); })() ==> 51,51,51,255|0
    [(g.drawArrays(g.TRIANGLES, 0xffffffff, 3), g.getError()), (h.colorMask(1, 1, 1, 1), h.deleteSync(null), h.clientWaitSync(h.fenceSync(h.SYNC_GPU_COMMANDS_COMPLETE, 0), 0, 0) === h.TIMEOUT_EXPIRED), h.TIMEOUT_IGNORED, f(() => new Uint8Array(new ArrayBuffer(8), -1)), f(() => new DataView(new ArrayBuffer(8)).getInt8(-1)), f(() => new ArrayBuffer(-1)), (h.unpackColorSpace = 'display-p3', h.unpackColorSpace = 'nada', h.unpackColorSpace), (h.unpackColorSpace = 'srgb')].join() ==> 1281,true,-1,RangeError,RangeError,RangeError,display-p3,srgb
    r = []; for (const [d, o] of [[[200, 100, 0, 128]], [[200, 100, 0, 128], { premultiplyAlpha: 'none' }], [[9, 8, 7, 0], { premultiplyAlpha: 'none', imageOrientation: 'flipY' }]]) createImageBitmap(new ImageData(new Uint8ClampedArray(d), 1, 1), o).then(b => r.push(b)); 1 ==> 1
    r.map(b => { g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, b); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); return px(g, 5, 5); }).join('|') + g.getError() ==> 100,50,0,255|200,100,0,255|9,8,7,2550
    (() => { const l = []; for (const i in new Uint8Array(2)) l.push(i); for (const i in new Map) l.push(i); for (const i in /a/) l.push(i); return l.join(); })() ==> 0,1
    (() => { const p = U.h(`uniform sampler2D t; uniform float k; void main() { o = textureLod(t, vec2(.5), k); }`), see = k => (h.uniform1f(h.getUniformLocation(p, 'k'), k), U.d().slice(0, -2)), up = (l, n, c) => h.texImage2D(h.TEXTURE_2D, l, h.RGBA, n, n, 0, h.RGBA, h.UNSIGNED_BYTE, new Uint8Array(Array(n * n).fill([c, 0, 0, 255]).flat())); h.bindTexture(h.TEXTURE_2D, h.createTexture()); h.texParameteri(h.TEXTURE_2D, h.TEXTURE_MIN_FILTER, h.NEAREST_MIPMAP_NEAREST); up(0, 8, 10); h.generateMipmap(h.TEXTURE_2D); up(3, 1, 40); up(0, 1, 20); const a = see(3); up(0, 2, 30); h.generateMipmap(h.TEXTURE_2D); const b = see(1); up(0, 8, 50); up(1, 4, 60); return [a, b, see(0), see(1), see(2), see(3), h.getError()].join('|'); })() ==> 20,0,0,255|30,0,0,255|50,0,0,255|60,0,0,255|10,0,0,255|40,0,0,255|0
    (() => { const p = U.h(`uniform highp isamplerCube t; uniform float k; void main() { o = vec4(textureLod(t, vec3(1, 0, 0), k)) / 255.; }`); h.bindTexture(h.TEXTURE_CUBE_MAP, h.createTexture()); for (let l = 0; l < 3; l++) for (let i = 0; i < 6; i++) h.texImage2D(h.TEXTURE_CUBE_MAP_POSITIVE_X + i, l, h.RGBA8I, 4 >> l, 4 >> l, 0, h.RGBA_INTEGER, h.BYTE, new Int8Array(Array((4 >> l) ** 2).fill([l * 20 + 10, i, 0, 127]).flat())); h.texParameteri(h.TEXTURE_CUBE_MAP, h.TEXTURE_MIN_FILTER, h.NEAREST_MIPMAP_NEAREST); h.texParameteri(h.TEXTURE_CUBE_MAP, h.TEXTURE_MAG_FILTER, h.NEAREST); return [0, 1, 9].map(k => (h.uniform1f(h.getUniformLocation(p, 'k'), k), U.d())).join(); })() ==> 10,0,0,127|0,30,0,0,127|0,50,0,0,127|0
    (() => { const p = U.h(`uniform vec4 c; void main() { o = c; }`), see = (...c) => (h.uniform4f(h.getUniformLocation(p, 'c'), ...c), U.d()), make = () => { const f = h.createFramebuffer(); h.bindFramebuffer(h.FRAMEBUFFER, f); for (const [a, k] of [[h.COLOR_ATTACHMENT0, h.RGBA8], [h.DEPTH_STENCIL_ATTACHMENT, h.DEPTH24_STENCIL8]]) { const r = h.createRenderbuffer(); h.bindRenderbuffer(h.RENDERBUFFER, r); h.renderbufferStorage(h.RENDERBUFFER, k, 8, 8); h.framebufferRenderbuffer(h.FRAMEBUFFER, a, h.RENDERBUFFER, r); } return f; }, a = make(), b = make(), r = []; h.enable(h.DEPTH_TEST); r.push(see(1, 0, 0, 1), see(0, 1, 0, 1)); h.bindFramebuffer(h.FRAMEBUFFER, a); h.clearStencil(5); h.clearDepth(0); h.clear(h.STENCIL_BUFFER_BIT | h.DEPTH_BUFFER_BIT); h.bindFramebuffer(h.READ_FRAMEBUFFER, a); h.bindFramebuffer(h.DRAW_FRAMEBUFFER, b); h.blitFramebuffer(0, 0, 8, 8, 0, 0, 8, 8, h.STENCIL_BUFFER_BIT, h.NEAREST); h.bindFramebuffer(h.FRAMEBUFFER, b); h.enable(h.STENCIL_TEST); h.depthFunc(h.EQUAL); h.stencilFunc(h.EQUAL, 5, 255); r.push(see(0, 0, 1, 1)); h.stencilFunc(h.EQUAL, 6, 255); r.push(see(1, 1, 1, 1)); h.disable(h.STENCIL_TEST); h.disable(h.DEPTH_TEST); h.depthFunc(h.LESS); h.bindFramebuffer(h.FRAMEBUFFER, null); return r.join(); })() ==> 255,0,0,255|0,255,0,0,255|0,0,0,255,255|0,0,0,255,255|0
    // dos niveles seguidos borrados del mismo color (las tarjetas AMD se saltaban el segundo) y leer más allá del final de la lista
    (() => { const t = h.createTexture(), q = h.createFramebuffer(), r = []; h.bindTexture(h.TEXTURE_2D, t); h.texStorage2D(h.TEXTURE_2D, 3, h.RGBA8, 8, 8); h.bindFramebuffer(h.FRAMEBUFFER, q); h.clearColor(0, 1, 0, 1); for (let l = 0; l < 3; l++) { h.framebufferTexture2D(h.FRAMEBUFFER, h.COLOR_ATTACHMENT0, h.TEXTURE_2D, t, l); h.clear(h.COLOR_BUFFER_BIT); r.push(px(h, 0, 0)); } for (const o of [4, 5, 9]) { h.readPixels(0, 0, 1, 1, h.RGBA, h.UNSIGNED_BYTE, new Uint8Array(8), o); r.push(h.getError()); } h.bindFramebuffer(h.FRAMEBUFFER, null); return r.join('|'); })() ==> 0,255,0,255|0,255,0,255|0,255,0,255|0|1282|1281
    [h.DRAW_BUFFER15, WebGL2RenderingContext.DRAW_BUFFER4, h.getParameter(h.DRAW_BUFFER1)].join() ==> 34868,34857,0
    (() => { const R = (l, o) => (h.readPixels(0, 0, 0, 0, h.RGBA, h.UNSIGNED_BYTE, new Uint8Array(l), o), h.getError()), t = h.createTexture(); h.bindTexture(h.TEXTURE_2D, t); h.texImage2D(h.TEXTURE_2D, 0, h.RGBA, 1, 1, 0, h.RGBA, h.UNSIGNED_BYTE, 'nada'); return [h.getError(), R(0, 1), R(1, 1)].join(); })() ==> 1282,1281,0
    (() => { const E = f => { try { f(); return h.getError(); } catch (e) { return e.name; } }; h.bindBuffer(h.ARRAY_BUFFER, h.createBuffer()); h.bufferData(h.ARRAY_BUFFER, 8, h.STATIC_DRAW); return [E(() => h.vertexAttrib1f(-1, 1)), E(() => h.vertexAttribPointer(-1, 3, h.FLOAT, false, 0, 0)), E(() => h.bufferSubData(h.ARRAY_BUFFER, -Infinity, new Uint8Array(2))), E(() => h.bufferSubData(h.ARRAY_BUFFER, -1, new Uint8Array(2))), E(() => h.texImage2D(h.TEXTURE_2D, 0, h.RGBA, 2, 2, 0, h.RGBA, h.UNSIGNED_BYTE))].join(); })() ==> 1281,1281,0,1281,TypeError
    (() => { const q = document.createElement('canvas'); q.width = q.height = 2; const k = q.getContext('2d'); k.fillStyle = '#f00'; k.fillRect(0, 0, 2, 2); const t = h.createTexture(), f = h.createFramebuffer(), b = new Uint32Array(1); h.bindTexture(h.TEXTURE_2D, t); h.texImage2D(h.TEXTURE_2D, 0, h.RGB10_A2, h.RGBA, h.UNSIGNED_INT_2_10_10_10_REV, q); let e = h.getError(); h.bindFramebuffer(h.FRAMEBUFFER, f); h.framebufferTexture2D(h.FRAMEBUFFER, h.COLOR_ATTACHMENT0, h.TEXTURE_2D, t, 0); h.readPixels(0, 0, 1, 1, h.RGBA, h.UNSIGNED_INT_2_10_10_10_REV, b); h.texImage2D(h.TEXTURE_2D, 0, h.RGB10_A2UI, h.RGBA_INTEGER, h.UNSIGNED_INT_2_10_10_10_REV, q); e += ' ' + h.getError(); h.bindFramebuffer(h.FRAMEBUFFER, null); h.uniform1iv(null, new Float32Array(2)); h.uniform2fv(null, new Int32Array(2)); return [e, h.getError(), b[0].toString(16)].join(); })() ==> 0 1280,0,c00003ff
    // muchos niveles sueltos de medidas que no casan: no se comen la memoria de la tarjeta
    (() => { const t = h.createTexture(); h.bindTexture(h.TEXTURE_2D, t); for (const k of [h.RGBA, h.RGB, h.ALPHA, h.LUMINANCE]) for (let l = 0; l < 14; l++) for (const [a, b] of [[1 << l, 1], [1, 1 << l]]) h.texImage2D(h.TEXTURE_2D, 13 - l, k, a, b, 0, k, h.UNSIGNED_BYTE, null); const e = h.getError(); U.h(`void main() { o = vec4(1., 0., 1., 1.); }`); return U.d() + e + h.isContextLost(); })() ==> 255,0,255,255|00false
    U.q = [0, 1].map(k => { const q = h.createQuery(); h.beginQuery(h.ANY_SAMPLES_PASSED, q); h.enable(h.SCISSOR_TEST); h.scissor(0, 0, k, k); U.d(); h.disable(h.SCISSOR_TEST); h.endQuery(h.ANY_SAMPLES_PASSED); return q; }); f(() => h.texImage2D(h.TEXTURE_2D, 0, h.RGBA, 1, 1, 0, h.RGBA, h.UNSIGNED_BYTE, new Uint8Array(8), -1)) + '|' + h.getError() ==> undefined|1282
    U.q.map(q => h.getQueryParameter(q, h.QUERY_RESULT)).join() ==> 0,1
    // una foto con lo transparente en rojo: al subirla no se pierde el color; y `decode` espera a que esté
    r = {}; r.i = new Image; r.i.src = URL.createObjectURL(new Blob([Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4nGP4z8DA8J+BgRkADAACAirTLU8AAAAASUVORK5CYII='), c => c.charCodeAt(0))])); r.i.decode().then(() => createImageBitmap(r.i, { premultiplyAlpha: 'none' })).then(b => { r.b = b; r.n = r.i.naturalWidth; }, e => r.n = String(e)); 1 ==> 1
    espera
    [r.n, ...[r.i, r.b].map(s => { const p = U.h(`uniform sampler2D t; void main() { o = vec4(texelFetch(t, ivec2(0), 0).rgb, texelFetch(t, ivec2(1, 0), 0).r); }`); h.bindTexture(h.TEXTURE_2D, h.createTexture()); h.texParameteri(h.TEXTURE_2D, h.TEXTURE_MIN_FILTER, h.NEAREST); h.texImage2D(h.TEXTURE_2D, 0, h.RGBA, h.RGBA, h.UNSIGNED_BYTE, s); return U.d(); })].join() ==> 2,255,0,0,255|0,255,0,0,255|0
    r = []; c.addEventListener('webglcontextlost', e => { r.push(e.type); e.preventDefault(); }); r.x = g.getExtension('WEBGL_lose_context'); r.x.loseContext(); g.isContextLost() ==> true
    r.join() + (r.x.restoreContext(), g.isContextLost()) ==> webglcontextlosttrue
    [g.isContextLost(), g.getExtension('WEBGL_lose_context') === r.x].join() ==> false,true
    c.width = 32; [g.drawingBufferWidth, c.width, px(g, 20, 3)].join('|') ==> 32|32|0,0,0,255
"##); }
/// `<canvas>` visto desde un guion: formas, estado, píxeles, fotos, permisos y sus parientes.
#[test] fn pagina_lienzo() { all(r#"<!doctype html><style>*{margin:0}#w{width:200px;display:block}</style><canvas id=c width=100 height=50></canvas><canvas id=w width=400 height=100></canvas><canvas id=d></canvas><img id=otra src="https://otro.test/a.png"><script>
    var g = c.getContext('2d'), px = (x, y, k) => [...(k || g).getImageData(x, y, 1, 1).data].join(), f = s => { try { return s() } catch (e) { return e.name } }, l = [], nuevo = (w = 20, h = 20, o) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c.getContext('2d', o) }, r = null, red = nuevo(4, 4); red.fillStyle = 'red'; red.fillRect(0, 0, 4, 4)</script>"#, r##"
    r = document.createElement('canvas'); r.width = 20.7; r.height = -1; [r.width, r.getAttribute('width'), r.height, (r.width = 'x', r.width)].join() ==> 20,20,150,0
    [g === c.getContext('2d'), g.canvas === c, g instanceof CanvasRenderingContext2D, c.getContext('webgl'), c.getContext('webgl2'), String(g), (r = document.createElement('canvas')).getContext('webgl') === r.getContext('experimental-webgl'), r.getContext('2d'), r.getContext('webgl2')].join() ==> true,true,true,,,[object CanvasRenderingContext2D],true,,
    [c.width, c.offsetWidth, w.offsetWidth, w.offsetHeight, d.width, d.height, d.offsetWidth].join() ==> 100,100,200,50,300,150,300
    [g.fillStyle, g.strokeStyle, g.lineWidth, g.lineCap, g.lineJoin, g.miterLimit, g.globalAlpha, g.globalCompositeOperation, g.font, g.textAlign, g.textBaseline, g.shadowColor, g.shadowBlur, g.imageSmoothingEnabled, g.getLineDash().length].join('|') ==> #000000|#000000|1|butt|miter|10|1|source-over|10px sans-serif|start|alphabetic|rgba(0, 0, 0, 0)|0|true|0
    g.fillStyle = 'rgb(255 0 0 / .5)'; g.strokeStyle = 'nada'; g.lineWidth = -3; g.lineCap = 'mal'; g.globalAlpha = .1; g.font = 'bold 12px/2 "Segoe UI", Arial'; g.font = '12'; [g.fillStyle, g.strokeStyle, g.lineWidth, g.lineCap, g.globalAlpha, g.font].join('|') ==> rgba(255, 0, 0, 0.5)|#000000|1|butt|0.1|bold 12px "Segoe UI", Arial
    g.save(); g.fillStyle = 'blue'; g.restore(); g.restore(); g.fillStyle ==> rgba(255, 0, 0, 0.5)
    c.width = 100; g.fillStyle + g.globalAlpha + px(0, 0) ==> #00000010,0,0,0
    g.fillStyle = '#f00'; g.fillRect(10, 10, 5, 5); [px(10, 10), px(14, 14), px(15, 15), px(-1, -1)].join('|') ==> 255,0,0,255|255,0,0,255|0,0,0,0|0,0,0,0
    g.save(); g.translate(20, 0); g.scale(2, 2); g.beginPath(); g.moveTo(0, 0); g.lineTo(5, 0); g.lineTo(5, 5); g.lineTo(0, 5); g.closePath(); g.fillStyle = 'lime'; g.fill(); g.restore(); [px(20, 0), px(29, 9), px(30, 10), g.isPointInPath(25, 5), g.isPointInPath(35, 5)].join('|') ==> 0,255,0,255|0,255,0,255|0,0,0,0|true|false
    g.clearRect(0, 0, 100, 50); g.beginPath(); g.arc(50, 25, 20, 0, 2 * Math.PI); g.clip(); g.fillRect(0, 0, 100, 50); px(50, 25) + px(0, 0) ==> 255,0,0,2550,0,0,0
    c.height = 50; f(() => g.arc(0, 0, -1, 0, 1)) + f(() => g.createRadialGradient(0, 0, -1, 0, 0, 1)) + f(() => g.createLinearGradient(0, 0, NaN, 0)) + f(() => g.getImageData(0, 0, 0, 1)) + f(() => g.drawImage({}, 0, 0)) + f(() => CanvasRenderingContext2D.prototype.fill.call({})) + f(() => new CanvasRenderingContext2D) ==> IndexSizeErrorIndexSizeErrorTypeErrorIndexSizeErrorTypeErrorTypeErrorTypeError
    r = g.createLinearGradient(0, 0, 100, 0); r.addColorStop(0, 'black'); r.addColorStop(1, 'white'); g.fillStyle = r; g.fillRect(0, 0, 100, 50); var a = g.getImageData(0, 0, 100, 1); [a.data[0] < 5, Math.abs(a.data[200] - 128) < 4, a.data[396] > 250, a.data.length, a.width, a instanceof ImageData, a.data instanceof Uint8ClampedArray, r instanceof CanvasGradient, g.fillStyle instanceof CanvasGradient, f(() => r.addColorStop(2, 'red')), f(() => r.addColorStop(0, 'x'))].join() ==> true,true,true,400,100,true,true,true,true,IndexSizeError,SyntaxError
    a = new ImageData(2, 2); a.data.set([1, 2, 3, 255, 4, 5, 6, 255], 0); g.putImageData(a, 7, 8); g.putImageData(a, 20, 20, 1, 0, 1, 1); [px(7, 8), px(8, 8), px(7, 9), px(21, 20)].join('|') + (px(20, 20) === px(20, 21)) + g.createImageData(a).width + g.createImageData(3, -4).height ==> 1,2,3,255|4,5,6,255|0,0,0,0|4,5,6,255true24
    c.width = 100; g.drawImage(red.canvas, 5, 5); g.drawImage(red.canvas, 0, 0, 2, 2, 20, 20, 10, 10); g.drawImage(c, 5, 5, 4, 4, 50, 5, 4, 4); [px(8, 8), px(9, 9), px(29, 29), px(53, 8)].join('|') ==> 255,0,0,255|0,0,0,0|255,0,0,255|255,0,0,255
    a = g.createPattern(red.canvas, 'repeat-x'); g.fillStyle = a; g.fillRect(0, 0, 100, 50); [a instanceof CanvasPattern, px(99, 3), px(99, 4), f(() => g.createPattern(red.canvas, 'x'))].join('|') ==> true|255,0,0,255|0,0,0,0|SyntaxError
    a = new Path2D('M0 0h10v10h-10z'); a.addPath(new Path2D('M0 0h5v5h-5z'), { e: 20, f: 0 }); c.width = 100; g.fillStyle = 'red'; g.fill(a); [px(5, 5), px(22, 2), px(12, 2), g.isPointInPath(a, 5, 5), g.isPointInPath(5, 5), a instanceof Path2D, f(() => Path2D())].join('|') ==> 255,0,0,255|255,0,0,255|0,0,0,0|true|false|true|TypeError
    g.setTransform(2, 0, 0, 2, 5, 6); a = g.getTransform(); g.rotate(Math.PI / 2); [a instanceof DOMMatrix, a.a, a.e, a.f, String(g.getTransform()), a.inverse().transformPoint({ x: 7, y: 8 }).x, new DOMMatrix('matrix(1,2,3,4,5,6)').multiply({ a: 2 }).a].join() ==> true,2,5,6,matrix(0, 2, -2, 0, 5, 6),1,2
    g.setTransform(new DOMMatrix([1, 0, 0, 1, 3, 0])); g.setLineDash([1, 2, 3]); g.lineDashOffset = 1.5; [g.getTransform().e, g.getLineDash(), g.lineDashOffset].join() ==> 3,1,2,3,1,2,3,1.5
    c.width = 100; g.font = '20px sans-serif'; a = g.measureText('Hola'); g.fillText('Hola', 10, 30); r = g.getImageData(0, 0, 100, 50).data; [a.width > 25 && a.width < 60, a.actualBoundingBoxAscent > 10, a.fontBoundingBoxAscent >= a.actualBoundingBoxAscent, a instanceof TextMetrics, r.filter((v, i) => i % 4 === 3 && v > 128).length > 50].join() ==> true,true,true,true,true
    [c.toDataURL().slice(0, 26), c.toDataURL().length > 1000, nuevo(0, 5).canvas.toDataURL()].join() ==> data:image/png;base64,iVBO,true,data:,
    l = []; r = new Image; r.onload = () => { const h = nuevo(4, 4); h.drawImage(r, 0, 0); l.push(r.width, h.getImageData(1, 1, 1, 1).data.join()) }; r.src = red.canvas.toDataURL(); r.src.length > 50 ==> true
    red.canvas.toBlob(b => { l.push(b.type, b.size > 60); const i = new Image; i.onload = () => { l.push('blob' + i.width); createImageBitmap(i, 1, 1, 2, 2).then(m => { const h = nuevo(4, 4); h.drawImage(m, 0, 0); l.push(m.width, m instanceof ImageBitmap, h.getImageData(1, 1, 1, 1).data.join()); m.close(); l.push(m.width) }) }; i.src = URL.createObjectURL(b) }); 0 ==> 0
    var l2 = []; Promise.all([createImageBitmap(red.getImageData(0, 0, 4, 4)), new Promise(y => red.canvas.toBlob(y)).then(createImageBitmap), createImageBitmap(new Blob(['x'])).catch(e => e.name)]).then(([a, b, c]) => l2.push(a.width, b.height, c)); 0 ==> 0
    espera
    l2.join() ==> 4,4,InvalidStateError
    a = new OffscreenCanvas(8, 8); r = a.getContext('2d'); r.fillRect(0, 0, 8, 8); [a instanceof OffscreenCanvas, a instanceof HTMLCanvasElement, r.canvas === a, a.width].join() + (r = a.transferToImageBitmap()).width ==> true,false,true,88
    c.width = 100; g.drawImage(r, 0, 0); a.convertToBlob().then(b => l.push(b.size)); px(7, 7) + px(8, 8) ==> 0,0,0,2550,0,0,0
    a = nuevo(5, 5, { alpha: false }); [...a.getImageData(0, 0, 1, 1).data].join() + a.getContextAttributes().alpha + (a.clearRect(0, 0, 5, 5), [...a.getImageData(0, 0, 1, 1).data].join()) ==> 0,0,0,255false0,0,0,255
    d.getContext('bitmaprenderer').transferFromImageBitmap(red.canvas.getContext('2d') && new OffscreenCanvas(9, 9).transferToImageBitmap()); d.width + '' + d.getContext('2d') ==> 9null
    g.globalCompositeOperation = 'destination-out'; g.shadowBlur = 4; g.shadowOffsetX = 2; g.reset(); [g.globalCompositeOperation, g.shadowBlur, g.shadowOffsetX].join() ==> source-over,0,0
    for (var i = 0; i < 300; i++) nuevo(300, 300).fillRect(0, 0, 9, 9); g.fillStyle = 'red'; g.beginPath(); g.roundRect(0, 0, 20, 20, [10, 0]); g.ellipse(50, 20, 10, 5, 0, 0, 7); g.arcTo(1, 2, 3, 4, 5); g.quadraticCurveTo(1, 2, 3, 4); g.bezierCurveTo(1, 2, 3, 4, 5, 6); g.fill('evenodd'); c.width = 100; g.fillStyle = 'red'; g.beginPath(); g.roundRect(0, 0, 20, 20, [10, 0]); g.fill(); px(0, 0) + px(19, 0) + px(10, 10) ==> 0,0,0,0255,0,0,255255,0,0,255
"##); }
/// El sonido que calcula la página: las clases, los tiempos y los avisos. Nadie ha pulsado nada, así que empieza callado.
#[test] fn pagina_sonido_calculado() { all("<!doctype html><script>var l = [], x = new AudioContext, f = s => { try { return s() } catch (e) { return e.name } }</script>", r#"
    [x.state, x.sampleRate, x instanceof BaseAudioContext, webkitAudioContext === AudioContext, String(x), x.destination instanceof AudioDestinationNode, f(() => new AudioNode), f(() => new AudioParam), f(() => new BaseAudioContext)].join() ==> suspended,44100,true,true,[object AudioContext],true,TypeError,TypeError,TypeError
    var g = x.createGain(), o = x.createOscillator(), s = x.createBufferSource(); o.connect(g).connect(x.destination); g.gain.value = .5; g.gain.linearRampToValueAtTime(0.25, 1); [g.gain.value, o.type, o.frequency.value, s instanceof AudioBufferSourceNode, f(() => o.stop()), f(() => g.connect({})), x.createAnalyser().frequencyBinCount, o.numberOfInputs, g.context === x].join() ==> 0.5,sine,440,true,InvalidStateError,TypeError,1024,0,true
    [f(() => g.connect(new AudioContext().destination)), f(() => g.connect(x.destination, 1)), f(() => { o.type = 'custom' }), (o.type = 'square', o.type = 'nada', o.type), f(() => { g.gain.value = NaN }), f(() => g.gain.setValueAtTime(1, -1)), f(() => g.gain.exponentialRampToValueAtTime(0, 1)), new GainNode(x, { gain: 3 }).gain.value, new BiquadFilterNode(x, { type: 'notch', Q: 2 }).type, x.createPanner().refDistance, f(() => new GainNode), x.createDelay(2).delayTime.value, x.createChannelSplitter(2).numberOfOutputs].join() ==> InvalidAccessError,IndexSizeError,InvalidStateError,square,TypeError,RangeError,RangeError,3,notch,1,TypeError,0,2
    s.buffer = x.createBuffer(2, 480, 48000); s.onended = () => l.push('fin'); s.start(); [s.buffer.duration, s.buffer.getChannelData(1).length, f(() => s.start()), f(() => { s.buffer = s.buffer })].join() ==> 0.01,480,InvalidStateError,InvalidStateError
    x.decodeAudioData(new ArrayBuffer(8), b => l.push(b.length), e => l.push(e.name)).catch(e => l.push('no')); x.resume().then(() => l.push('ya')); x.currentTime ==> 0
    l.join() + x.state ==> EncodingError,nosuspended
    x.suspend().then(() => x.close()).then(() => l.push(x.state)); x.onstatechange = () => l.push('aviso'); 0 ==> 0
    l.slice(2).sort().join() + f(() => g.connect(x.destination)) ==> aviso,closed[object AudioDestinationNode]
"#); }
/// Lo que sale de cada pieza, muestra a muestra, calculado de un tirón y sin altavoz.
#[test] fn pagina_sonido_mezclado() { all(r#"<!doctype html><script>var r, z, f = v => +v.toFixed(3), hz = 44100, go = (n, make, ch = 1) => { const x = new OfflineAudioContext(ch, n, hz); make(x, x.destination); r = z = null; x.startRendering().then(b => { z = b; r = b.getChannelData(0) }); return 0 },
        top = (a, b) => f(r.subarray(a, b).reduce((m, v) => Math.max(m, Math.abs(v)), 0)), tono = (x, t, h, d, at = 0) => { const o = x.createOscillator(); o.type = t; o.frequency.value = h; o.connect(d); o.start(at); return o }, buf = (x, l, rate = hz) => { const b = x.createBuffer(1, l.length, rate); b.getChannelData(0).set(l); const s = x.createBufferSource(); s.buffer = b; return s }</script>"#, r#"
    go(1000, (x, d) => { const g = x.createGain(); g.gain.value = .5; tono(x, 'sine', 441, g); g.connect(d) }) ==> 0
    [r.length, z.sampleRate, z.numberOfChannels, f(r[0]), f(r[25]), f(r[50]), f(r[75]), f(r[525])].join() ==> 1000,44100,1,0,0.5,0,-0.5,0.5
    go(1000, (x, d) => { const g = x.createGain(); g.gain.setValueAtTime(0, 0).linearRampToValueAtTime(1, 500 / hz).setValueAtTime(.25, 600 / hz).exponentialRampToValueAtTime(1, 800 / hz); g.connect(d); const c = x.createConstantSource(); c.connect(g); c.start(); c.stop(900 / hz) }) ==> 0
    [r[0], r[250], r[499], r[550], r[600], r[700], r[850], r[899], r[900]].map(f).join() ==> 0,0.5,0.998,1,0.25,0.5,1,1,0
    go(1000, (x, d) => { const g = x.createGain(); g.gain.value = 0; g.connect(d); const c = x.createConstantSource(); c.connect(g); c.start(); const m = x.createConstantSource(); m.offset.value = .75; m.connect(g.gain); m.start(200 / hz); g.gain.setValueCurveAtTime([0, 1, 0], 400 / hz, 200 / hz) }) ==> 0
    [r[100], r[300], r[450], r[500], r[700]].map(f).join() ==> 0,0.75,1.25,1.75,0.75
    go(1000, (x, d) => { const s = buf(x, [1, 2, 3, 4].map(v => v / 8)); s.loop = true; s.connect(d); s.start(10 / hz); const t = buf(x, [1, 1, 1, 1], hz / 2); t.connect(d); t.start(100 / hz); s.stop(50 / hz); const u = buf(x, [.1, .2, .3, .4]); u.connect(d); u.start(200 / hz, 1 / hz, 2 / hz) }) ==> 0
    [...r.subarray(9, 16)].map(f).join() + '|' + [r[49], r[50]].map(f).join() + '|' + [r[99], r[103], r[107]].map(f).join() + '|' + [...r.subarray(199, 203)].map(f).join() ==> 0,0.125,0.25,0.375,0.5,0.125,0.25|0.5,0|0,1,0.5|0,0.2,0.3,0
    go(2000, (x, d) => { const e = x.createDelay(), g = x.createGain(); e.delayTime.value = 500 / hz; g.gain.value = .5; const s = buf(x, [1]); s.connect(e); e.connect(d); e.connect(g); g.connect(e); s.start() }) ==> 0
    [...r].map((v, i) => [i, f(v)]).filter(v => v[1]).join(' ') ==> 500,1 1128,0.5 1756,0.25
    go(9000, (x, d) => { const b = x.createBiquadFilter(); b.frequency.value = 500; b.connect(d); tono(x, 'sine', 8000, b); const c = new BiquadFilterNode(x, { type: 'highpass', frequency: 5000 }); c.connect(d); tono(x, 'sine', 100, c) }) ==> 0
    top(4000) < .01 ==> true
    go(9000, (x, d) => { const b = x.createBiquadFilter(); b.connect(d); b.frequency.value = 8000; tono(x, 'sine', 300, b) }) + (() => { const x = new OfflineAudioContext(1, 1, hz), b = x.createBiquadFilter(), m = new Float32Array(3), p = new Float32Array(3); b.frequency.value = 1000; b.getFrequencyResponse(new Float32Array([10, 1000, 10000]), m, p); return ' ' + [f(m[0]), f(m[1]), m[2] < .02, f(p[1])] })() ==> 0 1,1.122,true,-1.571
    top(4000) ==> 1.001
    go(3000, (x, d) => { const c = x.createConvolver(); c.normalize = false; c.buffer = buf(x, Array.from({ length: 1300 }, (_, i) => i === 0 ? 1 : i === 1200 ? .5 : 0)).buffer; c.connect(d); const s = buf(x, [1, .5]); s.connect(c); s.start() }) ==> 0
    [...r].map((v, i) => [i, f(v)]).filter(v => v[1]).join(' ') ==> 512,1 513,0.5 1712,0.5 1713,0.25
    go(1000, (x, d) => { const p = x.createStereoPanner(); p.pan.value = 1; p.connect(d); tono(x, 'square', 100, p) }, 2) ==> 0
    top(0, 900) + ' ' + (z.getChannelData(1)[100] > .9) ==> 0 true
    go(1000, (x, d) => { const p = x.createPanner(); p.setPosition(-3, 0, 0); p.connect(d); const c = x.createConstantSource(); c.connect(p); c.start() }, 2) ==> 0
    [r[500], z.getChannelData(1)[500]].map(f).join() ==> 0.333,0
    go(20000, (x, d) => { const c = x.createDynamicsCompressor(); c.connect(d); tono(x, 'sine', 1000, c) }) ==> 0
    top(15000) > .2 && top(15000) < .9 ==> true
    go(3000, (x, d) => { const w = x.createWaveShaper(); w.curve = new Float32Array([-1, 0, .5]); w.connect(d); const c = x.createConstantSource(); c.connect(w); c.start(); const m = x.createChannelMerger(2), s = x.createChannelSplitter(2), q = tono(x, 'sine', 441, m); m.connect(s); s.connect(d, 1) }) ==> 0
    [r[25], r[2000]].map(f).join() ==> 0.5,0.5
    go(3000, (x, d) => { const o = new OscillatorNode(x, { type: 'custom', frequency: 441, periodicWave: new PeriodicWave(x, { real: [0, 0, 0], imag: [0, 1, 0] }) }); o.connect(d); o.start(); window.a = x.createAnalyser(); a.fftSize = 1024; a.smoothingTimeConstant = 0; o.connect(a) }) ==> 0
    [f(r[25]), f(r[75])].join() ==> 1,-1
"#); }
/// Un archivo de sonido, leído por la página y puesto en un `<audio>`; con altavoz de mentira, avanza y avisa al acabar.
#[test] fn pagina_sonido_archivo() {
    let wav = |n: usize| { let d: Vec<u8> = (0..n).flat_map(|i| (((i as f64 * 0.1).sin() * 16000.) as i16).to_le_bytes()).collect(); let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec(); b.extend(8000u32.to_le_bytes()); b.extend(16000u32.to_le_bytes()); b.extend(b"\x02\0\x10\0data"); b.extend((d.len() as u32).to_le_bytes()); b.extend(d); crate::net::to_b64(&b) };
    let mut p = load(&format!("<!doctype html><script>var l = [], w = Uint8Array.from(atob('{}'), c => c.charCodeAt(0)), x = new AudioContext</script><audio id=a></audio>", wav(1600))); drive(&mut p, &[], 100); p.as_mut().unwrap().acted = true;
    pev(&mut p, "x.decodeAudioData(w.buffer).then(b => { l.push(b.length, b.sampleRate, b.numberOfChannels, b.duration, Math.max(...b.getChannelData(0)).toFixed(1)); const s = x.createBufferSource(); s.buffer = b; s.connect(x.destination); s.onended = () => l.push('fin', x.currentTime > .2, x.state); s.start() }).catch(e => l.push(e + e.stack)); 0"); drive(&mut p, &[], 1500);
    assert_eq!(pev(&mut p, "l.join()"), "8820,44100,1,0.2,0.5,fin,true,running");
    // El que calcula cada muestra en un guion: los trozos tienen que empalmar sin huecos.
    pev(&mut p, "var q = x.createScriptProcessor(512, 1, 1), z = x.createAnalyser(), lleno = 0, veces = 0; q.onaudioprocess = e => { veces++; e.outputBuffer.getChannelData(0).fill(.5) }; q.connect(z).connect(x.destination); var i = setInterval(() => { const v = new Float32Array(2048); z.getFloatTimeDomainData(v); lleno = Math.max(lleno, v.filter(x => Math.abs(x - .5) < .001).length) }, 5); 0"); drive(&mut p, &[], 700);
    assert_eq!(pev(&mut p, "clearInterval(i); q.disconnect(); lleno + ' ' + (veces > 25 && veces < 90)"), "2048 true");
    pev(&mut p, "l = []; a.src = URL.createObjectURL(new Blob([w])); for (const k of ['loadedmetadata', 'canplaythrough', 'ended', 'error']) a.addEventListener(k, () => l.push(k + a.duration)); var m = x.createMediaElementSource(a), y = x.createAnalyser(), alto = 0; m.connect(y).connect(x.destination); setInterval(() => { const v = new Uint8Array(1024); y.getByteTimeDomainData(v); alto = Math.max(alto, ...v) }, 10); a.play().then(() => l.push('va')); 0");
    let t = std::time::Instant::now(); while t.elapsed().as_secs() < 5 && !pev(&mut p, "l.join()").contains("ended") { let q = p.as_mut().unwrap(); let ids: Vec<_> = q.im.av.keys().copied().collect(); let mut news = vec![]; q.avs(); for n in ids { let m = q.im.av.get_mut(&n).unwrap(); m.tick(); news.extend(m.news.drain(..).map(|s| (n, s))); } Page::js(&mut p, |v| v.native_top(|v| for (n, s) in news { web::av_news(v, n, s); })); drive(&mut p, &[], 20); }
    assert_eq!(pev(&mut p, "l.join() + ' ' + (alto > 170)"), "loadedmetadata0.2,canplaythrough0.2,va,ended0.2 true");
}
/// Con un lienzo en la página, las fotos escondidas se cargan, y la página no está lista hasta que llegan; sin él, solo si un guion pregunta por ellas.
#[test] fn lienzo_fotos_escondidas() {
    let state = |p: &mut Slot| p.as_ref().unwrap().im.v.iter().map(|i| i.now).collect::<Vec<_>>(); let h = "<!doctype html><script>var l = []; onload = () => l.push('lista')</script><div style='display:none'><img id=a src=/a.gif onload='l.push(this.id)'><img id=b src=/b.gif loading=lazy></div>";
    let mut p = load(&format!("{h}<canvas></canvas>")); drive(&mut p, &[], 200); assert_eq!((state(&mut p), pev(&mut p, "document.readyState + l")), (vec![true], "interactive".into())); let i = &mut p.as_mut().unwrap().im.v[0]; i.open(b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;".to_vec()); Page::js(&mut p, |v| v.native_top(|v| web::image_done(v, 0, true))); drive(&mut p, &[], 200); assert_eq!(pev(&mut p, "document.readyState + l"), "completea,lista");
    let mut p = load(h); drive(&mut p, &[], 200); assert_eq!((state(&mut p).contains(&true), pev(&mut p, "document.readyState + l + a.complete")), (false, "completelistafalse".into())); assert_eq!(state(&mut p), [true]); assert_eq!(pev(&mut p, "b.complete"), "false"); assert_eq!(state(&mut p), [true, false]);
}
/// Lo que se dibuja de otro sitio se ve, pero ningún guion puede leerlo; salvo que ese sitio dé permiso.
#[test] fn lienzo_ajeno() {
    let gif = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;".to_vec(); let mut p = load("<!doctype html><img id=a src='https://otro.test/a.gif'><img id=b src='/b.gif'><img id=k crossorigin src='https://otro.test/k.gif'><canvas id=c></canvas><canvas id=o></canvas>"); drive(&mut p, &[], 200);
    { let q = p.as_mut().unwrap(); for (n, cors) in [("a", false), ("b", false), ("k", true)] { let e = q.dom.all(DOC).find(|&x| q.dom.attr(x, crate::util::atom(b"id")) == n.as_bytes()).unwrap(); let i = q.im.ask(&q.dom, e).unwrap(); assert_eq!(q.im.v[i].cors, cors); let clean = q.im.v[i].cors || crate::page::mine(&q.url, &q.im.v[i].url); q.im.v[i].clean = clean; q.im.v[i].open(gif.clone()); } }
    assert_eq!(pev(&mut p, "var f = s => { try { return typeof s() } catch (e) { return e.name } }, g = c.getContext('2d'), h = o.getContext('2d'); g.drawImage(b, 0, 0); g.drawImage(k, 1, 0); f(() => g.getImageData(0, 0, 1, 1)) + f(() => c.toDataURL()) + g.getImageData(1, 0, 1, 1).data.join()"), "objectstring255,0,0,255");
    assert_eq!(pev(&mut p, "g.drawImage(a, 0, 0); f(() => g.getImageData(0, 0, 1, 1)) + f(() => c.toDataURL()) + f(() => c.toBlob(x => x)) + f(() => g.putImageData(new ImageData(1, 1), 0, 0))"), "SecurityErrorSecurityErrorSecurityErrorundefined");
    // la mancha pasa de un lienzo a otro, también en un motivo y en un mapa de bits; borrarlo no la quita, y empezar de cero sí
    assert_eq!(pev(&mut p, "h.drawImage(c, 0, 0); var r = f(() => o.toDataURL()); o.width = 9; r += f(() => o.toDataURL()); h.fillStyle = h.createPattern(a, 'repeat'); h.fillRect(0, 0, 1, 1); r += f(() => o.toDataURL()); g.clearRect(0, 0, 999, 999); r + f(() => c.toDataURL())"), "SecurityErrorstringSecurityErrorSecurityError");
    pev(&mut p, "var l = []; createImageBitmap(a).then(m => { const k = document.createElement('canvas'), q = k.getContext('2d'); q.drawImage(m, 0, 0); l.push(f(() => k.toDataURL())) })"); drive(&mut p, &[], 100); assert_eq!(pev(&mut p, "l.join()"), "SecurityError");
}
/// Un marco sin dirección tiene su documento y su ventana, sin mezclarse con la página; los que cargan otra cosa, o no dejan mirar dentro, no dan nada.
#[test] fn pagina_marcos() { all(r#"<!doctype html><style>*{margin:0}p{color:red}iframe{border:0;display:block}body{color:blue;font-size:30px}</style><script>var l = [], r = []</script><iframe id=a onload="l.push('a')"></iframe><iframe id=b src="https://otro.test/"></iframe><iframe id=s sandbox></iframe><iframe id=t srcdoc="x"></iframe><iframe id=m sandbox="allow-same-origin"></iframe><p id=p>x</p>"#, r#"
    l.join() ==> a
    [b, s].map(f => { const w = f.contentWindow; try { w.document } catch (e) { return f.contentDocument + e.name + (w.parent === window) + (w === f.contentWindow) } }).join() ==> nullSecurityErrortruetrue,nullSecurityErrortruetrue
    var d = a.contentDocument, w = a.contentWindow; [d === a.contentDocument, w.document === d, w.parent === window, w.top === window, w.window === w, w.frameElement === a, d.defaultView === w, d !== document, d.body.isConnected].every(x => x) ==> true
    d.body.innerHTML = '<style>p{width:50px;height:20px}#p{height:99px}</style><p id=q>hola</p>'; var q = d.getElementById('q'), c = getComputedStyle(q); [c.color, c.width, c.height, c.fontSize].join() ==> rgb(0, 0, 0),50px,20px,16px
    [getComputedStyle(p).color, p.offsetWidth, p.offsetHeight < 99, document.getElementById('q'), d.getElementById('p')].join() ==> rgb(255, 0, 0),800,true,,
    [a.offsetWidth, a.offsetHeight, d.documentElement.offsetHeight].join() ==> 300,150,150
    a.style.marginTop = '40px'; q.style.cssText = 'position:fixed;inset:10px;margin:0;width:auto;height:auto'; var b1 = q.getBoundingClientRect(); [b1.x, b1.y, b1.width, b1.height].join() ==> 10,10,280,130
    q.className = 'z'; var e = d.createElement('style'); e.textContent = '.z{color:lime}'; d.head.append(e); getComputedStyle(q).color ==> rgb(0, 255, 0)
    e.remove(); getComputedStyle(q).color ==> rgb(0, 0, 0)
    e = d.createElement('script'); e.textContent = 'window.X = window.parent.l; var y = 1; window.Y = document === window.document && parent.document.getElementById("a") === window.frameElement'; d.head.append(e); [w.X === l, w.Y, typeof X, typeof y].join() ==> true,true,undefined,undefined
    document.addEventListener('click', () => r.push('pag')); d.addEventListener('click', () => r.push('doc')); w.addEventListener('click', () => r.push('win')); q.click(); p.click(); r.join() ==> doc,win,pag
    e = m.contentDocument.createElement('script'); e.textContent = 'parent.malo = 1'; m.contentDocument.head.append(e); m.contentDocument.body.innerHTML = '<b onclick="parent.malo = 2">x</b>'; m.contentDocument.querySelector('b').click(); typeof malo ==> undefined
    var k = document.createElement('iframe'), n = 0; k.onload = () => n++; [k.contentDocument, document.body.append(k)].join() ==> ,
    n ==> 1
    k.contentDocument.open(); k.contentDocument.write('<p id=u>dentro</p><scr' + 'ipt>window.parent.z = 7</scr' + 'ipt>'); k.contentDocument.close(); k.contentDocument.getElementById('u').textContent + z ==> dentro7
    n ==> 2
    var j = document.createElement('iframe'), nj = 0; j.onload = () => { nj++; const d = j.contentDocument; d.open(); d.write('<i>' + nj + '</i>'); d.close(); }; document.body.append(j); 0 ==> 0
    nj + j.contentDocument.body.innerHTML ==> 1<i>1</i>
    k.src = 'https://otro.test/'; k.contentDocument + '' ==> null
    var A = a; A.remove(); A.contentDocument + '' + q.offsetWidth ==> null0
    var c1 = document.createElement('iframe'); document.body.append(c1); var d1 = c1.contentDocument; d1.body.innerHTML = '<style>#p{height:77px}</style>'; d1.body.append(c1); [c1.isConnected, c1.contentDocument, p.offsetHeight < 77].join() ==> true,,true
    document.body.append(c1); [c1.contentDocument === d1, c1.contentDocument.body.innerHTML].join() ==> false,
    c1.contentDocument.body.innerHTML = '<style>#p{height:77px}p{margin:3px}</style><div><iframe></iframe></div>'; var c2 = c1.contentDocument.querySelector('iframe'); c2.contentDocument.body.append('x'); [c2.contentWindow.parent === c1.contentWindow, c2.contentWindow.top === window, c1.contentDocument.querySelector('div').remove(), c2.contentDocument, c1.remove(), getComputedStyle(p).marginLeft].join() ==> true,true,,,,0px
    'a:b'.search(':') + 'a.b'.search('b') ==> 3
"#); }

/// WebAssembly: lo que se ve desde la página. Los resultados son los de Node.
#[test] fn programas() { let b: Vec<String> = include_bytes!("../datos/prueba.wasm").iter().map(u8::to_string).collect(); all(&format!("<script>var B = new Uint8Array([{}])</script>", b.join(",")), r#"
    WebAssembly.validate(B) + ',' + WebAssembly.validate(new Uint8Array([0, 97, 115, 109, 1, 0, 0])) + ',' + WebAssembly.validate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0])) ==> true,false,true
    var g = new WebAssembly.Global({ value: 'i32', mutable: true }, 3), tipo = new WebAssembly.Tag({ parameters: ['i32'] }), visto = []; var imp = { e: { di: (...a) => { visto.push(a.map(x => Object.is(x, -0) ? '-0' : typeof x + x).join()); return '42' }, nada() { throw new TypeError('de fuera') }, g, tipo } }; var m = new WebAssembly.Module(B), i = new WebAssembly.Instance(m, imp), x = i.exports; Object.keys(x).length ==> 19
    WebAssembly.Module.imports(m).map(i => i.module + i.name + i.kind).join() + ' ' + WebAssembly.Module.exports(m).slice(0, 5).map(i => i.name + i.kind).join() ==> edifunction,enadafunction,egglobal,etipotag memmemory,tabtable,cuentaglobal,fijoglobal,doblefunction
    Object.isFrozen(x) + Object.getPrototypeOf(x) + String(i) + (i instanceof WebAssembly.Instance) + (x.mem instanceof WebAssembly.Memory) + x.doble.name + x.doble.length + typeof x.doble + (x.doble instanceof Function) ==> 1[object WebAssembly.Instance]truetrue21functiontrue
    [x.doble(21), x.doble('4'), x.doble(), x.doble(2 ** 31 + 1), x.doble(-1.9), x.doble.call(null, 5), [1, 2, 3].map(x.doble).join()].join() ==> 42,8,0,2,-2,10,2,4,6
    x.doble(1n) ==> !TypeError: Cannot convert a BigInt value to a number
    new x.doble(1) ==> !TypeError: function is not a constructor
    [x.llama(5, 1), x.llama(5, 3), x.tab.get(1) === x.doble, x.tab.get(0), x.tab.length].join() ==> 10,10,true,,6
    x.llama(5, 2) ==> !RuntimeError: null function or function signature mismatch
    x.llama(5, 0) ==> !RuntimeError: null function or function signature mismatch
    x.llama(5, 77) ==> !RuntimeError: table index is out of bounds
    [x.fuera(), visto.join(), visto.length].join() ==> 42,number-1,bigint-9223372036854775808,number0.10000000149011612,-0,1
    [x.largo(7n), x.largo(-9223372036854775808n), x.largo(true), typeof x.largo(1n), x.fijo.value].join() ==> 2,9223372036854775803,-4,bigint,-5
    x.largo(1) ==> !TypeError: Cannot convert 1 to a BigInt
    x.fijo.value = 3n ==> !TypeError: set WebAssembly.Global.value: Can't set the value of an immutable global.
    g.value = 8; g.value + g.valueOf() ==> 16
    var viejo = x.mem.buffer, u = new Uint8Array(viejo); [String.fromCharCode(...u.slice(8, 12)), u[13], x.lee(9), x.crece(1), viejo.byteLength, u.length, u[8], x.mem.buffer.byteLength, x.mem.buffer === x.mem.buffer, new Uint8Array(x.mem.buffer)[8], x.crece(100), x.mem.grow(1), x.crece(0)].join() ==> hola,255,-1,1,0,0,,131072,true,104,-1,2,3
    x.mem.grow(50) ==> !RangeError: WebAssembly.Memory.grow(): Maximum memory size exceeded
    x.lee(3 * 65536 - 4) ==> !RuntimeError: memory access out of bounds
    x.lee(-1) ==> !RuntimeError: memory access out of bounds
    x.copia(100, 2, 4); String.fromCharCode(...new Uint8Array(x.mem.buffer, 100, 5)) ==> sivo 
    x.copia(100, 4, 4) ==> !RuntimeError: memory access out of bounds
    x.rec(5000) ==> 5000
    x.rec(1e7) ==> !RangeError: Maximum call stack size exceeded
    x.div(7, -2) + ',' + x.div(1, 3) ==> -3,0
    x.div(1, 0) ==> !RuntimeError: divide by zero
    x.div(-2147483648, -1) ==> !RuntimeError: divide result unrepresentable
    [NaN, -5, 1e20, 3.99].map(x.sat).join() ==> 0,0,-1,3
    [0, 1, 2, 3].map(n => x.atrapa(n) + ':' + g.value).join() ==> 100:8,200:8,300:9,400:-1
    x.atrapa(4) ==> !RuntimeError: unreachable
    x.relanza(1) ==> ![object WebAssembly.Exception]
    x.relanza(3) ==> !TypeError: de fuera
    [x.relanza(0), x.relanza(2), g.value].join() ==> 1,9,55
    try { x.relanza(1) } catch (e) { [e instanceof WebAssembly.Exception, e.is(tipo), e instanceof Error].join() } ==> true,false,false
    var ex = new WebAssembly.Exception(tipo, [77]); imp.e.nada = () => { throw ex }; x = new WebAssembly.Instance(m, imp).exports; [x.atrapa(3), g.value, ex.getArg(tipo, 0), ex.is(tipo)].join() ==> 300,77,77,true
    new WebAssembly.Instance(m, { e: { ...imp.e, g: 5 } }) ==> !LinkError: WebAssembly.Instance(): Import #2 "e" "g": imported mutable global must be a WebAssembly.Global object
    new WebAssembly.Instance(m, { e: { ...imp.e, di: 5 } }) ==> !LinkError: WebAssembly.Instance(): Import #0 "e" "di": function import requires a callable
    new WebAssembly.Instance(m) ==> !TypeError: WebAssembly.Instance(): Imports argument must be present and must be an object
    new WebAssembly.Module(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8])) ==> !CompileError: WebAssembly.Module(): expected magic word 00 61 73 6d, found 01 02 03 04 @+0
    var t = new WebAssembly.Table({ element: 'anyfunc', initial: 2, maximum: 4 }); t.set(0, x.doble); [t.get(0) === x.doble, t.get(1), t.grow(2, x.doble), t.length, t.get(3)(4)].join() ==> true,,2,4,8
    t.grow(1) ==> !RangeError: WebAssembly.Table.grow(): failed to grow table by 1
    t.set(0, () => 1) ==> !TypeError: WebAssembly objects are opaque: function-typed object must be null (if nullable) or a Wasm function object
    t.get(9) ==> !RangeError: WebAssembly.Table.get(): invalid address 9 in funcref table of size 4
    var r = new WebAssembly.Table({ element: 'externref', initial: 2 }, 'hola'); r.set(1, { a: 1 }); r.get(0) + r.get(1).a ==> hola1
    var o = {}; o.f = x.doble; o.f(4) + [3, 1, 2].sort((a, b) => x.doble(a) - x.doble(b)).join('') ==> 8123
    var w3 = new WebAssembly.Instance(new WebAssembly.Module(Uint8Array.fromHex('0061736d01000000010a025f017f0160017f017f030403010101050502000104010' + '70d0301730000017400010' + '16d00020a3b030f002000fb0000fb020000fb1cfb1d0b12002000450' + '47f41070520004101' + '6b12010b0b16004208200036420100410828020042082842' + '01006a0b'))).exports; [w3.s(5), w3.s(0x40000000), w3.t(1e5), w3.m(9)].join() ==> 5,-1073741824,7,9
    var t64 = new WebAssembly.Table({ initial: 10n, maximum: 20n, element: 'anyref', address: 'i64' }, 7); t64.set(2n, 'a'); [t64.length, t64.grow(2n), t64.get(1n), t64.get(2n), t64.get(11n)].join() + typeof t64.length ==> 10,10,7,a,bigint
    Object.keys(Object.getOwnPropertyDescriptor(window, 'visualViewport')).join() ==> value,writable,enumerable,configurable
    imp.e.di = () => x2.doble(4) + x2.fuera2; var x2 = new WebAssembly.Instance(m, imp).exports; x2.fuera() ==> 0
    imp.e.di = n => n < -20 ? 1 : x3.fuera(); var veces = 0; imp.e.di = () => ++veces < 50 ? x3.fuera() + 1 : 0; var x3 = new WebAssembly.Instance(m, imp).exports; x3.fuera() + ',' + veces ==> 49,50
    new WebAssembly.RuntimeError('a') + ',' + (new WebAssembly.LinkError instanceof Error) + ',' + Object.prototype.toString.call(WebAssembly) ==> RuntimeError: a,true,[object WebAssembly]
    var hecho; WebAssembly.instantiate(B, imp).then(r => { hecho = [r.module instanceof WebAssembly.Module, r.instance.exports.doble(8)].join() }); 0 ==> 0
    espera
    hecho ==> true,16
    WebAssembly.instantiate(m, imp).then(r => { hecho = r instanceof WebAssembly.Instance }); 0 ==> 0
    espera
    hecho ==> true
    WebAssembly.compile(new Uint8Array(3)).catch(e => { hecho = e.name + (e instanceof WebAssembly.CompileError) }); 0 ==> 0
    hecho ==> CompileErrortrue
    var N = new Uint8Array([0,97,115,109,1,0,0,0,1,18,4,96,1,127,1,127,96,1,127,0,96,0,2,127,105,96,0,0,2,14,2,1,101,1,116,4,0,1,1,101,1,102,0,1,3,5,4,0,0,0,0,7,17,4,1,102,0,1,1,103,0,2,1,104,0,3,1,107,0,4,10,97,4,19,0,2,127,31,127,1,0,0,0,32,0,8,0,11,11,65,1,106,11,18,0,2,2,31,64,1,1,0,0,32,0,8,0,11,0,11,10,11,35,1,1,105,2,105,31,64,1,3,0,32,0,16,0,11,65,9,15,11,33,1,32,0,65,1,70,4,64,32,1,10,11,65,5,11,20,0,2,64,31,64,1,2,0,32,0,16,0,65,9,15,11,11,65,6,11]), t = new WebAssembly.Tag({ parameters: ['i32'] }), x = new WebAssembly.Instance(new WebAssembly.Module(N), { e: { t, f: n => { if (n < 3) throw 'js' + n; } } }).exports, p = f => { try { return f() } catch (e) { return typeof e === 'string' ? e : 'E' + e.getArg(t, 0) } }; [p(() => x.f(4)), p(() => x.g(8)), p(() => x.h(1)), p(() => x.h(2)), p(() => x.h(3)), p(() => x.k(1)), p(() => x.k(3))].join() ==> 5,E8,js1,5,9,6,9
"#); }

/// Compara con otro motor: `WASM_DIR` es una carpeta con programas (`x.wasm`) y lo que tienen que dar (`x.node`); al lado, `arnes.js`.
#[test] #[ignore] fn programas_comparados() {
    let Some(d) = std::env::var_os("WASM_DIR") else { return }; let d = std::path::PathBuf::from(d); let harness = std::fs::read_to_string(d.join("../arnes.js")).unwrap(); let (mut ok, mut bad) = (0, vec![]); let only = std::env::var("WASM_SOLO").unwrap_or_default();
    let mut l: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wasm") && (only.is_empty() || p.file_stem().is_some_and(|s| *s == *only))).collect(); l.sort(); let stress = std::env::var("WASM_ESTRES").is_ok();
    for f in l {
        let b: Vec<String> = std::fs::read(&f).unwrap().iter().map(u8::to_string).collect(); let mut p = load("<p>x"); pev(&mut p, &harness); if stress { Page::js(&mut p, |v| { v.h.stress = 60; v.h.gc_at = 0; }); }
        pev(&mut p, &format!("var B = new Uint8Array([{}])", b.join(","))); let got = Page::js(&mut p, |v| { v.stop_at = Instant::now() + Duration::from_secs(20); v.ticks = 3000; v.lim = super::parse::here() - (3 << 20); match v.typed("prueba(B)") { Ok(x) => v.show(x), Err(e) => { v.fatal = ""; format!("REVIENTA {}", v.show(e)) } } }).unwrap_or("sin motor".into());
        std::fs::write(f.with_extension("mio"), &got).unwrap(); let want = std::fs::read_to_string(f.with_extension("node")).unwrap(); if got == want { ok += 1; continue; }
        let (n, (a, b)) = got.lines().chain([""; 1]).zip(want.lines().chain([""; 1])).enumerate().find(|(_, (a, b))| a != b).unwrap_or((0, ("largo", "distinto"))); bad.push(format!("{}:{} {} | {}", f.file_stem().unwrap().to_string_lossy(), n + 1, a.chars().take(150).collect::<String>(), b.chars().take(150).collect::<String>()));
    }
    println!("{ok} iguales, {} distintos\n{}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")); assert!(bad.is_empty());
}
/// IndexedDB: la misma prueba que se ha pasado en Chrome, con lo que da allí.
#[test] fn base_de_datos() { for stress in [0, 400] {
    let mut p = load(&format!("<script>{}</script>", include_str!("../datos/prueba_idb.js"))); drive(&mut p, &[], 200); Page::js(&mut p, |v| { v.h.stress = stress; if stress > 0 { v.h.gc_at = 0; } }); pev(&mut p, "var R = null; prueba_idb().then(l => R = l.join('\\n'), e => R = e.stack); 0"); for _ in 0..60 { drive(&mut p, &[], 100); if pev(&mut p, "R !== null") == "true" { break; } }
    let got = pev(&mut p, "R"); let want = include_str!("../datos/prueba_idb.txt"); if let Ok(f) = std::env::var("IDB_SALE") { std::fs::write(f, &got).unwrap(); } let bad: Vec<String> = want.trim_end().lines().zip(got.lines().chain(std::iter::repeat("(nada)"))).filter(|(w, g)| w != g).map(|(w, g)| format!("debía: {w}\n sale: {g}")).collect(); assert!(bad.is_empty() && got.lines().count() == want.trim_end().lines().count(), "{}\n{}", bad.join("\n"), log(&mut p));
} }
/// Módulos y guiones desde una dirección `blob:`, y programas WebAssembly dentro de un trabajador (y mandados a él).
#[test] fn blob_y_trabajadores() {
    let b: Vec<String> = include_bytes!("../datos/prueba.wasm").iter().map(u8::to_string).collect(); let mut p = load(&format!("<script>var R = [], B = new Uint8Array([{}]), U = s => URL.createObjectURL(new Blob([s], {{ type: 'text/javascript' }}));</script>", b.join(",")));
    drive(&mut p, &[], 100); pev(&mut p, r#"var otro = U('export const y = 20'), a = U(`import { y } from '${otro}'; export default y + 1; export const u = import.meta.url`); import(a).then(m => R.push('mod' + m.default + (m.u === a)), e => R.push(String(e))); URL.revokeObjectURL(a); import('blob:http://nada/9').catch(e => R.push(e.name));
        var s = document.createElement('script'); s.src = U('R.push("guion")'); s.onload = () => R.push('cargado'); document.head.append(s); var z = document.createElement('script'); z.src = 'blob:http://nada/8'; z.onerror = () => R.push('no está'); document.head.append(z);
        var w = new Worker(U(`onmessage = async e => { const g = new WebAssembly.Global({ value: 'i32', mutable: true }, 3), t = new WebAssembly.Tag({ parameters: ['i32'] }), i = { e: { di() {}, nada() {}, g, tipo: t } }; const m = e.data instanceof WebAssembly.Module ? e.data : (await WebAssembly.instantiate(e.data, i)).module; postMessage([e.data.constructor.name, (await WebAssembly.instantiate(m, i)).exports.doble(21), typeof document]) }`)); w.onmessage = e => R.push(e.data.join()); w.onerror = e => R.push('error ' + e.message); w.postMessage(B); w.postMessage(new WebAssembly.Module(B)); try { structuredClone(new WebAssembly.Module(B)) } catch (e) { R.push('copia ' + e.name) } 0"#);
    for _ in 0..40 { drive(&mut p, &[], 50); if pev(&mut p, "R.length") == "8" { break; } } assert_eq!(pev(&mut p, "R.sort().join('|')"), "Module,42,undefined|TypeError|Uint8Array,42,undefined|cargado|copia DataCloneError|guion|mod21true|no está"); assert_eq!(log(&mut p), "No se ha cargado el script blob:http://nada/8");
}
/// Una página suelta y lo que se le pregunte, de dos archivos: `NAV_HTML` y `NAV_PREG`. `NAV_AGOBIO`: cada cuánto se recoge la memoria.
#[test] #[ignore] fn suelta() { let f = |k| std::fs::read_to_string(std::env::var(k).unwrap()).unwrap(); let stress = std::env::var("NAV_AGOBIO").map_or(0, |s| s.parse().unwrap()); let mut p = load(&f("NAV_HTML")); drive(&mut p, &[], 1500); for q in f("NAV_PREG").lines() { Page::js(&mut p, |v| { v.h.stress = stress; if stress > 0 { v.h.gc_at = 0; } }); let r = pev(&mut p, q); drive(&mut p, &[], 30); println!("{q}\n   = {r} {}", log(&mut p)); } }
/// `crypto.subtle` entero, contra cuentas hechas con otra biblioteca.
#[test] fn cifrado_de_las_webs() {
    let mut p = load(&format!("<script>{}</script>", include_str!("../datos/prueba_cifrado.js"))); drive(&mut p, &[], 100); pev(&mut p, "var R = null; cifras.then(l => R = String(l), e => R = String(e.stack)); 0"); drive(&mut p, &[], 90000); assert_eq!((pev(&mut p, "R"), log(&mut p)), ("bien 88".into(), String::new()));
}
/// Lo que algunas webs exigen antes de abrirse, y estados que miran las hojas.
#[test] fn lo_que_preguntan_las_webs() {
    all("<style>#q:required,#o:optional,#w:read-write,#r:read-only,#d:open,#l:lang(es),x-si:defined,x-no:not(:defined),#x:target{color:rgb(1,2,3)}</style><div id=x lang=es-ES><?xml raro?><input id=q required><input id=o><input id=w><input id=r readonly><details id=d open>a</details><p id=l>hola<x-si>a</x-si><x-no>b</x-no></div>", r#"
        ['q','o','w','r','d','l','x'].filter(i => getComputedStyle(document.getElementById(i)).color !== 'rgb(1, 2, 3)').join() + '.' ==> .
        customElements.define('x-si', class extends HTMLElement {}); ['x-si', 'x-no'].map(t => getComputedStyle(document.querySelector(t)).color).join('|') ==> rgb(1, 2, 3)|rgb(1, 2, 3)
        document.querySelector(':target').id + document.getElementById('x').firstChild.nodeType ==> x8
        ['selector(:has(a))', 'selector(& > a)', '(display: grid) and (not (display: nada-)) or selector(:inventado)', 'not selector(:inventado)', 'selector(a::inventado)', 'font-format(woff2)'].map(q => CSS.supports(q)).join() ==> true,true,false,true,false,true
        [...new Intl.Segmenter('es', { granularity: 'word' }).segment("Hola, l'home 👨‍👩‍👧 3.5")].map(x => x.segment + (x.isWordLike ? '+' : '')).join('|') ==> Hola+|,| |l'home+| |👨‍👩‍👧| |3.5+
        [...new Intl.Segmenter().segment('e\u0301🇪🇸👍🏽a')].map(x => x.segment.length).join() + new Intl.Segmenter('es', { granularity: 'sentence' }).segment('Uno. Dos?  Tres').containing(6).segment + '.' ==> 2,4,4,1Dos?  .
        CSS.registerProperty({ name: '--med', syntax: '<length>', inherits: false, initialValue: '7px' }); document.body.style.setProperty('--med', '9px'); [getComputedStyle(document.body).getPropertyValue('--med'), getComputedStyle(document.getElementById('x')).getPropertyValue('--med')].join() ==> 9px,7px
        try { CSS.registerProperty({ name: '--med', syntax: '*', inherits: true }) } catch (e) { e.name } ==> InvalidModificationError
        var visto = 0; try { new Worker('http://[', { get type() { visto++; return 'module'; } }) } catch (e) { e.name + visto } ==> SyntaxError1
        var ကျွန်တော် = 5; ကျွန်တော် + 1 ==> 6
        navigator.userAgent.endsWith(' Plume/0.4') + navigator.appVersion.slice(0, 5) ==> true5.0 (
    "#);
}
/// Un toque vale por un clic, arrastrar mueve la página, y lo que la página se queda no hace ninguna de las dos cosas.
#[test] fn dedos() {
    let mut p = load("<body style='height:3000px'><div id=a style='height:100px'>a</div><div id=b style='height:100px;touch-action:pan-y'>b</div><div id=c style='height:100px'>c</div><script>var O = []; for (const e of [a, b, c]) for (const k of ['down', 'move', 'cancel', 'up']) e.addEventListener('pointer' + k, v => O.push('p' + k + v.pointerType[0])); for (const e of [a, b, c]) for (const k of ['start', 'move', 'end', 'cancel']) e.addEventListener('touch' + k, v => { O.push('t' + k + v.touches.length + v.changedTouches[0].identifier); if (e === c && k === 'start') v.preventDefault() }); addEventListener('touchstart', v => v.preventDefault())</script>");
    drive(&mut p, &[], 300); let of = |p: &Slot, id: &str| { let d = &p.as_ref().unwrap().dom; d.page().find(|&n| d.attr(n, crate::a!("id")) == id.as_bytes()).unwrap() };
    let mut go = |id: &str, l: &[(u8, f32, f32, u8)]| { let n = of(&p, id); for &(how, y, d, m) in l { Page::js(&mut p, |v| web::mouse(v, "finger", n, 20., y, &[how as f64, 0., d as f64, m as f64])); } let asked = drive(&mut p, &[], 60); format!("{} > {asked}", pev(&mut p, "O.splice(0).join(' ')")) };
    assert_eq!(go("a", &[(0, 10., 0., 0), (2, 10., 0., 0)]), "pdownt tstart10 pupt tend00 > dedo 0 0, dedo 2 0");
    assert_eq!(go("a", &[(0, 90., 0., 0), (1, 85., 0., 0), (1, 60., -30., 0), (1, 50., -10., 0), (6, 50., 0., 0)]), "pdownt tstart10 pmovet tmove10 pmovet tmove10 pcancelt tmove10 tend00 > dedo 0 0, dedo 1 0, dedo 1 -30, dedo 1 -10, dedo 6 0");
    assert_eq!(go("b", &[(0, 110., 0., 0), (1, 111., -30., 2), (6, 111., 0., 0)]), "pdownt tstart10 pmovet tmove10 pupt tend00 > dedo 0 0, dedo 6 0"); assert!(go("b", &[(0, 110., 0., 0), (1, 190., 80., 0), (3, 190., 0., 0)]).ends_with("dedo 1 80, dedo 3 0"));
    assert_eq!(go("c", &[(0, 210., 0., 0), (1, 220., 10., 0), (5, 220., 0., 0), (7, 220., 120., 0), (2, 220., 0., 0)]), "pdownt tstart10 pmovet tmove10 pupt tend00 > dedo 6 0");
}
