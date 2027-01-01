//! Comprobaciones del motor: `cargo test`. No necesitan ventana ni red.
use crate::adblock::Adblock;
use crate::app::{App, Cmd, Cursor, Key, Mods};
use crate::css::{Env, Style, Wsp};
use crate::ext::{Exts, json, url_match};
use crate::html::by_id;
use crate::net::{self, Kind, parse, resolve, site};
use crate::page::{Page, to_utf8};
use crate::paint::{self, Canvas, paint_page};
use crate::util::*;
use crate::{a, is, plat, shape, ttf};
use std::path::{Path, PathBuf};
use std::time::Instant;

struct T(Page);
fn env(vw: f32, s: f32) -> Env { Env { s, vw, vh: 600., rem: 0., paper: false, cq: [0.; 2] } }
fn t(h: &str) -> T { tw(h, 800.) }
fn tw(h: &str, vw: f32) -> T { let mut p = Page::new("https://a.com/x/y.html", h.as_bytes().to_vec(), env(vw, 1.)); p.update(); T(p) }
impl T {
    fn id(&self, i: &str) -> Id { let n = by_id(&self.0.dom, i); assert_ne!(n, NONE, "falta #{i}"); n }
    fn st(&self, i: &str) -> &Style { &self.0.sty.v[self.0.sty.of[self.id(i) as usize][0] as usize] }
    fn bx(&self, i: &str) -> [f32; 4] { self.0.lay.pos(self.id(i)).unwrap_or([-1.; 4]) }
    fn tag(&self, n: Id) -> Atom { self.0.dom.n[n].tag }
}
/// Carpeta propia para cada prueba, junto a los archivos de compilación.
pub fn dir(n: &str) -> PathBuf { let d = std::env::current_exe().unwrap().parent().unwrap().join("pruebas").join(n); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(d.join("listas")).unwrap(); d }

#[test]
fn direcciones() {
    let r = |b: &str, x: &str| resolve(b, x.as_bytes());
    assert_eq!(r("https://a.com/b/c?d", "../e"), "https://a.com/e"); assert_eq!(r("https://a.com/b/", "//x.org/q"), "https://x.org/q"); assert_eq!(r("https://a.com/b/c?d#z", "#k"), "https://a.com/b/c?d#k"); assert_eq!(r("https://a.com/b?x", "?y"), "https://a.com/b?y");
    assert_eq!(r("https://a.com", "HTTP://B.com:80"), "http://b.com/"); assert_eq!(r("https://a.com/", "a bñ"), "https://a.com/a%20b%C3%B1"); assert_eq!(r("https://a.com/x", "/a/./b/../c/"), "https://a.com/a/c/"); assert_eq!(r("https://a.com/x", ""), "https://a.com/x"); assert_eq!(r("file:///C:/a/b.html", "c.png"), "file:///C:/a/c.png"); assert_eq!(r("about:inicio", "x"), "");
    assert_eq!(site("www.bbc.co.uk"), "bbc.co.uk"); assert_eq!(site("a.b.example.com"), "example.com"); assert_eq!(site("10.0.0.1"), "10.0.0.1"); assert_eq!(site("localhost"), "localhost"); for (h, s) in [("x.a.tokyo.jp", "a.tokyo.jp"), ("a.b.on.ca", "b.on.ca"), ("a.kiev.ua", "a.kiev.ua"), ("ec2-1.eu-west-1.compute.amazonaws.com", "ec2-1.eu-west-1.compute.amazonaws.com"), ("a.b.ck", "a.b.ck"), ("x.a.b.ck", "a.b.ck"), ("x.www.ck", "www.ck"), ("a.city.kawasaki.jp", "city.kawasaki.jp"), ("ck", "ck"), ("", ""), ("a.surge.sh", "a.surge.sh"), ("www.example.com", "example.com"), ("x.y.zuerich", "y.zuerich"), ("a.b.github.io", "b.github.io"), ("github.io", "github.io"), ("www.rae.es", "rae.es"), ("x.y.gob.es", "y.gob.es"), ("a.gouv.fr", "a.gouv.fr"), ("b.a.or.jp", "a.or.jp"), ("[::1]", "[::1]")] { assert_eq!(site(h), s); } assert!(net::shared("com") && net::shared("co.uk") && net::shared("vercel.app") && !net::shared("ejemplo.com") && !net::shared("www.ejemplo.com"));
    for (h, n) in [("localhost", true), ("router", true), ("192.168.1.1", true), ("10.0.0.1.", true), ("172.32.0.1", false), ("169.254.169.254", true), ("[::1]", true), ("[::ffff:127.0.0.1]", true), ("[fe80::1]", true), ("[2606:4700::1111]", false), ("8.8.8.8", false), ("nas.local", true), ("ejemplo.com", false)] { assert_eq!(net::near_host(h), n, "{h}"); }
    let u = parse(b"https://user:p@evil.com:8080/x").unwrap(); assert_eq!((&u.host[..], u.port), ("evil.com", 8080)); assert_eq!(parse("https://BÜCHER.example/".as_bytes()).unwrap().host, "xn--bcher-kva.example"); assert_eq!(parse("https://españa.es/".as_bytes()).unwrap().host, "xn--espaa-rta.es"); assert_eq!(parse("http://例え.テスト/".as_bytes()).unwrap().host, "xn--r8jz45g.xn--zckzah"); assert!(parse(b"https://a b.com/").is_none());
    assert_eq!(net::b64(b"SG9sYQ=="), b"Hola");
    for (b, x, w) in [("x:/", "a/b", "x:/a/b"), ("x:/a/b/c", "../d?q#h", "x:/a/d?q#h"), ("x:/a/b", "/z", "x:/z"), ("app://sitio/a/b", "c", "app://sitio/a/c"), ("app://sitio", "c", "app://sitio/c"), ("about:blank", "c", ""), ("data:,x", "/c", ""), ("wss://a.com/x", "y", "wss://a.com/y")] { assert_eq!(r(b, x), w, "{b} {x}"); }
}
#[test]
fn html_mal_formado() {
    let t = t("<title>A &amp; B</title><p id=a>uno<p id=b>dos &eacute;&#x41;&notanentity;<ul><li id=l1>x<li id=l2>y</ul><table><tr><td id=c>z</table>"); let d = &t.0.dom;
    assert_eq!(t.0.title, "A & B"); assert_eq!(d.n[t.id("b")].parent, d.body); assert!(d.text_of(t.id("b")).text().starts_with("dos éA")); assert_eq!(d.n[t.id("l2")].prev, t.id("l1")); let q = tw("<!doctype html><html><head id=h lang=es><title>x</title><head lang=no></head><body>", 800.).0; assert_eq!(q.dom.attr(by_id(&q.dom, "h"), a!("lang")), b"es"); let tr = d.n[t.id("c")].parent; assert!(is!(t.tag(d.n[tr].parent), "tbody"));
    assert!(tw(&("<div>".repeat(5000) + "x"), 800.).0.lay.h > 0.);   // anidamiento hostil
    for h in ["<div", "<a href='x", "<!--", "</", "&#", "<style>a{", "<p style='width:calc(1px + '>", "<style>a{b:\"\\", "<svg/><![CDATA[", "<table><p><tr><b><td>"] { tw(h, 800.); }
}
/// Lo fijo no se mueve al desplazar la página, ni a lo alto ni a lo ancho: ni al pintarlo, ni al pulsarlo, ni donde se escribe.
#[test]
fn fijo_a_los_lados() {
    let mut k = tw("<style>body{margin:0}#b{position:fixed;left:10px;top:20px;width:100px;height:50px;background:#f00}#b i{position:absolute;left:30px;top:10px;width:20px;height:20px;background:#0f0}#s{position:sticky;top:90px;width:60px;height:9px}#w{width:2000px;height:3000px}</style><div id=b><i id=i></i></div><div id=s></div><div id=w></div>", 400.);
    let mut c = Canvas::new(400, 600).unwrap(); for (sx, sy) in [(0., 0.), (700., 0.), (0., 900.), (700., 900.)] {
        paint_page(&mut k.0, &mut c, sx, sy, 0.); let ink = |x: usize, y: usize| c.px[y * 400 + x] & 0xFF_FFFF; assert_eq!([ink(12, 22), ink(45, 35), ink(5, 22), ink(112, 22)], [0xFF_0000, 0xFF00, 0xFF_FFFF, 0xFF_FFFF], "{sx} {sy}");
        let hit = |x: f32, y: f32| k.0.dom.attr(k.0.lay.hit(&k.0.sty.v, x + sx, y + sy, [sx, sy], 600.), a!("id")).text(); assert_eq!([hit(12., 22.), hit(45., 35.), hit(5., 22.)], ["b", "i", "w"]); let at = |i: &str| k.0.lay.shown(&k.0.sty.v, by_id(&k.0.dom, i), [sx, sy], 600.).unwrap();
        assert_eq!([at("b"), at("i"), at("w")], [[sx + 10., sy + 20., 100., 50.], [sx + 40., sy + 30., 20., 20.], [0., 9., 2000., 3000.]]); if sy > 0. { assert_eq!(at("s"), [0., sy + 90., 60., 9.]); }
    }
}
/// Qué queda encima de qué: lo pintado y lo que se pulsa tienen que coincidir.
#[test]
fn capas() {
    let at = |h: &str, x: f32, y: f32, scroll: f32| { let mut k = tw(&format!("<style>body{{margin:0}}div,b{{background:#00f}}</style>{h}"), 400.); let n = k.0.lay.hit(&k.0.sty.v, x, y + scroll, [0., scroll], 600.); let mut c = Canvas::new(400, 600).unwrap(); paint_page(&mut k.0, &mut c, 0., scroll, 0.); (k.0.dom.attr(n, a!("id")).text(), c.px[y as usize * 400 + x as usize] & 0xFF_FFFF) };
    let alto = "<div id=z style='position:relative;height:3000px'></div>"; let r = |s: &str| (s.to_string(), 0xFF_0000);
    // la foto de un artículo: por encima de los párrafos que la rodean, y por debajo de lo que tiene posición
    let foto = |h: &str, x: f32| at(&format!("<style>p{{margin:0;height:90px;background:#0f0}}b{{float:right;width:50px;height:50px}}</style>{h}<b id=f></b><p id=p></p>"), x, 10., 0.); assert_eq!(foto("", 380.), ("f".into(), 0xFF)); assert_eq!(foto("", 100.), ("p".into(), 0xFF00)); assert_eq!(foto("<div id=o style='position:absolute;right:0;top:0;width:20px;height:20px;background:red'></div>", 390.), r("o"));
    // un aviso fijo dentro de una caja con posición pero sin z propia (el de Wikipedia): por encima de lo que viene después
    assert_eq!(at(&format!("<div style='position:relative'><b id=a style='position:fixed;bottom:0;left:0;width:300px;height:100px;z-index:1;background:red'></b></div>{alto}"), 9., 550., 700.), r("a"));
    assert_eq!(at(&format!("<div style='position:fixed;top:0;left:0;right:0;height:60px;z-index:1'><div style='position:fixed;top:20px;left:0;width:300px;height:30px;overflow:auto'><b id=a style='display:block;height:30px;background:red'></b></div></div>{alto}"), 9., 30., 700.), r("a"));   // fijo dentro de fijo: baja una sola vez
    // con z propia sí es una capa cerrada, por mucha z que haya dentro
    assert_eq!(at("<div style='position:relative;z-index:0'><b style='position:absolute;width:90px;height:90px;z-index:99'></b></div><div id=a style='position:absolute;top:0;z-index:1;width:50px;height:50px;background:red'></div>", 9., 9., 0.), r("a"));
    // un menú que cuelga se sale de una caja que recorta, salvo que sea ella la que lo coloca
    let menu = |p: &str| at(&format!("<div style='position:relative'><div style='overflow:hidden;height:20px;{p}'><b id=a style='position:absolute;top:0;left:0;width:50px;height:80px;background:red'></b></div></div>"), 9., 60., 0.); assert_eq!(menu(""), r("a")); assert_ne!(menu("position:relative"), r("a")); assert_ne!(menu("overflow:visible;mask-image:linear-gradient(#000,#fff)"), r("a"));
    // una cabecera pegajosa acompaña mientras se vea su caja, y ni un punto más
    let pega = |y: f32| at(&format!("<div><b id=a style='display:block;position:sticky;top:5px;height:40px;background:red'></b><div style='height:960px'></div></div>{alto}"), 9., 20., y); assert_eq!(pega(0.), r("a")); assert_eq!(pega(500.), r("a")); assert_eq!(pega(1100.).0, "z");
}
/// Lo que usan las webs de hoy para colocar: `:has()`, líneas de rejilla con nombre y tablas de columnas fijas.
#[test]
fn colocacion_moderna() {
    let w = |css: &str, h: &str| { let x = t(&format!("<style>body{{margin:0}}div{{width:10px}}{css}</style>{h}")); x.bx("a")[2] };
    for (s, yes) in [("#a:has(b)", true), ("#a:has(i)", false), ("#a:has(> b)", false), ("#a:has(>p>b,i)", true), ("#a:has(+ div)", true), ("#a:has(~ .z u)", true), ("#a:has(~ .z)", true), ("#a:has(+ .z)", false), ("#a:not(:has(i))", true), ("body:has(.z) #a", true), ("body:has(.no) #a", false), ("#a:has(.x\\:y)", true), ("#a:has(b:hover)", false), ("#a:has(p b.x\\:y)", true)] { assert_eq!(w(&format!("{s}{{width:50px}}"), "<div id=a><p><b class='x:y'></b></p></div><div></div><div class=z><u></u></div>"), if yes { 50. } else { 10. }, "{s}"); }
    let mut x = t("<style>body{margin:0}#a{width:9px}body:has(.k) #a{width:70px}</style><div id=a></div><p id=p></p>"); assert_eq!(x.bx("a")[2], 9.); let p = crate::html::by_id(&x.0.dom, "p"); x.0.dom.set_attr(p, a!("class"), b"k"); x.0.style_dirty = true; x.0.update(); assert_eq!(x.bx("a")[2], 70.);   // una clase que antes no estaba
    for k in ["max-content", "min-content", "fit-content"] { let x = t(&format!("<style>body{{margin:0}}img,input,svg{{max-width:{k};min-width:{k};padding:0 5px;border:0}}</style><div><img id=a><input id=b><svg id=c viewBox='0 0 20 10'></svg></div>")); assert_eq!((x.bx("a")[2], x.bx("c")[2]), (10., 30.), "{k}"); assert!(x.bx("b")[2] > 50.); }   // el ancho propio de una foto no se pregunta a sí mismo
    assert_eq!(w(":root{--miAncho:50px}#a{width:var(--miAncho,3px)}", "<div id=a></div>"), 50.);   // los nombres distinguen mayúsculas
    // lo que no cabe acaba en «…», en una línea o en la última de las que se enseñan
    let e = |css: &str| { let x = t(&format!("<style>body{{margin:0}}#a{{width:100px;overflow:hidden;{css}}}</style><div id=a>uno dos <b>tres</b> cuatro cinco seis siete ocho nueve</div>")); let b = x.bx("a"); let i = x.0.lay.b.0.iter().find(|k| k.frags.len() > 0).unwrap(); let l = i.frags.last().unwrap(); (x.0.lay.txt(l.off, l.len).to_string(), l.x + l.w <= 100.5, b[3]) };
    let one = e("white-space:nowrap").2; assert_eq!(e("white-space:nowrap;text-overflow:ellipsis"), ("…".into(), true, one)); assert_eq!(e("display:-webkit-box;-webkit-line-clamp:2"), ("…".into(), true, 2. * one)); assert_eq!(e("-webkit-line-clamp:50").0, "nueve"); assert!(e("overflow:visible;white-space:nowrap;text-overflow:ellipsis").0 != "…"); assert_eq!(e("width:1px;white-space:nowrap;text-overflow:ellipsis").0, "…");
    // un selector hostil no se queda mirando para siempre
    let t0 = std::time::Instant::now(); t(&format!("<style>{}</style>{}", "div:has(* * * i){color:red}".repeat(300), "<div>".repeat(300) + &"<b></b>".repeat(3000))); assert!(t0.elapsed().as_secs() < 30);
    let g = |css: &str| { let x = t(&format!("<style>body{{margin:0}}#g{{display:grid;width:400px;grid-template-columns:[full-start] 50px [content-start] 1fr [content-end] 100px [full-end]}}#a{{{css}}}</style><div id=g><div id=a>x</div></div>")); let b = x.bx("a"); (b[0], b[2]) };
    assert_eq!(g("grid-column:content"), (50., 250.)); assert_eq!(g("grid-column:full"), (0., 400.)); assert_eq!(g("grid-column:content-start / full-end"), (50., 350.)); assert_eq!(g("grid-column:content;grid-column-end:full-end"), (50., 350.)); assert_eq!(g("grid-column-end:-1;grid-column-start:2"), (50., 350.)); assert_eq!(g("grid-column-start:3"), (300., 100.)); assert_eq!(g("grid-column:nada"), (0., 50.)); assert_eq!(g("grid-column:1/3;grid-column-end:full-end"), (0., 400.));
    assert_eq!(g("grid-column:span calc(6 / 3)"), (0., 300.)); assert_eq!(g("grid-column:calc(1 + 1) / span calc(4 / 2)"), (50., 350.));
    let w = |cols: &str| { let x = t(&format!("<style>body{{margin:0}}#g{{display:grid;width:300px;grid-template-columns:{cols}}}</style><div id=g><b id=a></b><b id=b></b><b id=c></b><b id=d></b></div>")); ["a", "b", "c", "d"].map(|i| x.bx(i)[2]) }; assert_eq!(w("minmax(50px,1fr) 10px minmax(0,500px) minmax(0,1fr)"), [50., 10., 240., 0.]); assert_eq!(w("minmax(50px,1fr) 10px minmax(0,100px) 40px"), [150., 10., 100., 40.]); assert_eq!(w("minmax(100px,200px) minmax(100px,200px) minmax(100px,200px) 50px"), [100., 100., 100., 50.]);
    let p = |css: &str| { let x = t(&format!("<style>body{{margin:0}}#f{{position:relative;width:200px;height:100px;{css}}}#a{{position:absolute;width:20px;height:10px}}</style><div id=f><i></i><b id=a></b></div>")); let b = x.bx("a"); (b[0], b[1]) }; assert_eq!(p("display:flex;align-items:center;justify-content:center"), (90., 45.)); assert_eq!(p("display:flex;flex-direction:column;align-items:flex-end"), (180., 0.)); assert_eq!(p("display:grid;place-items:center"), (90., 45.)); assert_eq!(p("display:flex;justify-content:space-between"), (0., 0.));
    let x = t("<style>body{margin:0}#g{display:grid;width:300px;grid-template-columns:repeat(3,[c] 100px);grid-template-areas:'h h m'}</style><div id=g><div id=a style='grid-column:h-end/m-end'>x</div></div>"); assert_eq!(x.bx("a")[0], 200.);
    let c = |css: &str| { let x = t(&format!("<style>body{{margin:0}}table{{border-spacing:0;width:400px;{css}}}td{{padding:0;white-space:nowrap}}</style><table><tr><td id=a style='width:100px'>x</td><td id=b></td><td></td></tr><tr><td>x</td><td>{}</td></tr></table>", "largo ".repeat(90))); (x.bx("a")[2], x.bx("b")[2]) }; assert_eq!(c("table-layout:fixed"), (100., 150.)); assert!(c("").1 > 1000.); assert!(c("table-layout:fixed;width:auto").1 > 1000.);
}
/// Dibujos SVG: cada punto mirado tiene el color que toca, y los rotos o tramposos ni rompen nada ni tardan.
#[test]
fn dibujos() {
    use crate::svg::{decode, size}; let pic = |s: &str| decode(format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'>{s}</svg>").as_bytes(), 100, 100).unwrap(); let at = |s: &str, l: &[(usize, usize, u32)]| { let p = pic(s); for &(x, y, c) in l { assert_eq!(p[y * 100 + x], c, "{x},{y} de {s}"); } };
    const R: u32 = 0xFFFF_0000; const G: u32 = 0xFF00_8000; const B: u32 = 0xFF00_00FF; const K: u32 = 0xFF00_0000; let near = |a: u32, b: u32, d: i32| (0..4).all(|i| ((a >> (8 * i) & 255) as i32 - (b >> (8 * i) & 255) as i32).abs() <= d);
    // medidas: las que dice, las de su recuadro o las de costumbre
    let sz = |a: &str| size(format!("<?xml version='1.0'?>\n<!-- a > b --><svg {a}><path/></svg>").as_bytes()); assert_eq!(sz("width='30' height=\"20px\""), Some((30, 20))); assert_eq!(sz("viewBox='0 0 40 20' width='80'"), Some((80, 40))); assert_eq!(sz("viewBox='0,0,40,20' width='100%'"), Some((40, 20))); assert_eq!(sz("data-x='>'"), Some((300, 150))); assert_eq!(size(b"<html><svg width='9'></svg>"), None); assert_eq!(size(b"<!DOCTYPE svg PUBLIC 'x' [ <!ENTITY a '<b>'> ]><!-- <svg width='1'> --><svg width='9' height='9'/>"), Some((9, 9))); assert_eq!(size(b"hola <svg>"), None);
    // formas
    at("<rect x='10' y='10' width='20' height='20' fill='red'/><circle cx='70' cy='70' r='20'/>", &[(9, 15, 0), (10, 10, R), (29, 29, R), (30, 15, 0), (70, 70, K), (70, 51, K), (70, 48, 0), (54, 54, 0)]);
    at("<path d='M10 10h30v30H10zm50,0l30 0 0 30-30 0z' fill='blue'/><polygon points='10,60 40,60 40,90' style='fill:green'/>", &[(20, 20, B), (45, 20, 0), (70, 20, B), (88, 38, B), (35, 70, G), (15, 85, 0)]);
    let ring = "M0 0H100V100H0zM25 25H75V75H25z"; at(&format!("<path d='{ring}'/>"), &[(50, 50, K)]); at(&format!("<path fill-rule='evenodd' d='{ring}'/>"), &[(50, 50, 0), (10, 50, K)]);
    at("<path fill='red' d='M10 50A40 40 0 0 1 90 50'/>", &[(50, 20, R), (50, 60, 0), (50, 8, 0)]); at("<path fill='red' d='M10 50a40 40 0 0090 0z'/>", &[(50, 40, 0), (50, 80, R)]);   // los dos avisos de un arco pueden ir pegados
    at("<path fill='red' d='M0 50C0 0 100 0 100 50S50 100 50 50Q25 100 0 50'/>", &[(50, 20, R), (50, 8, 0), (25, 70, R)]);
    let area: f32 = pic("<ellipse cx='50' cy='50' rx='40' ry='20'/>").iter().map(|p| (p >> 24) as f32 / 255.).sum(); assert!((area - 2513.3).abs() < 6., "{area}");
    // trazos
    at("<path d='M20 50H80' stroke='red' stroke-width='10'/>", &[(50, 45, R), (50, 54, R), (50, 44, 0), (18, 50, 0)]); at("<path d='M20 50H80' stroke='red' stroke-width='10' stroke-linecap='square'/>", &[(16, 50, R), (14, 50, 0)]); at("<line x1='20' y1='50' x2='80' y2='50' stroke='red' stroke-width='20' stroke-linecap='round'/>", &[(12, 50, R), (11, 42, 0)]);
    at("<path d='M20 80V20H80' fill='none' stroke='red' stroke-width='20'/>", &[(11, 11, R), (50, 50, 0)]); at("<path d='M20 80V20H80' fill='none' stroke='red' stroke-width='20' stroke-linejoin='bevel'/>", &[(11, 11, 0), (18, 18, R)]); at("<path d='M0 50H100' stroke='red' stroke-width='10' stroke-dasharray='10 20'/>", &[(5, 50, R), (15, 50, 0), (35, 50, R), (55, 50, 0)]);
    // colores, grupos, transformaciones y copias
    at("<g fill='red' transform='translate(10 10) scale(2)'><rect width='10' height='10'/><rect x='20' width='10' height='10' fill='currentColor'/><rect y='20' width='10' height='10' fill='none'/></g>", &[(10, 10, R), (29, 29, R), (31, 10, 0), (60, 20, K), (20, 60, 0)]);
    at("<rect width='20' height='4' transform='rotate(90 50 50)' fill='red'/>", &[(97, 10, R), (10, 2, 0)]); at("<symbol id='a' viewBox='0 0 10 10'><rect width='5' height='10'/></symbol><use href='#a' x='50' width='40' height='40' fill='blue'/>", &[(60, 20, B), (75, 20, 0), (10, 10, 0)]); at("<defs><g id='g'><path d='M0 0h10v10H0z'/></g></defs><use xlink:href='#g' transform='translate(50,50)' fill='red'/>", &[(5, 5, 0), (55, 55, R)]);
    at("<style>.x{fill:red}#y{fill:blue}</style><rect class='x' width='10' height='10'/><rect id='y' x='20' width='10' height='10' fill='green'/><g display='none'><rect width='100' height='100'/></g>", &[(5, 5, R), (25, 5, B), (50, 50, 0)]);
    assert!(near(pic("<rect width='100' height='100' fill='red' fill-opacity='.5'/>")[5050], 0x8080_0000, 1)); assert!(near(pic("<g opacity='.5'><rect width='100' height='100' fill='#fff'/></g>")[5050], 0x8080_8080, 2));
    // degradados y recortes
    let l = pic("<defs><linearGradient id='b'><stop offset='0' stop-color='red'/><stop offset='100%' style='stop-color:#00f'/></linearGradient><linearGradient id='c' xlink:href='#b' x2='0' y2='1'/></defs><rect width='100' height='50' fill='url(#b)'/><rect y='50' width='100' height='50' fill='url(#c)'/>"); assert!(near(l[10 * 100], R, 4) && near(l[10 * 100 + 99], B, 4) && near(l[10 * 100 + 50], 0xFF80_0080, 4) && near(l[50 * 100 + 7], R, 6) && near(l[99 * 100 + 7], B, 6));
    let r = pic("<radialGradient id='b' cx='50' cy='50' r='50' gradientUnits='userSpaceOnUse'><stop stop-color='#fff'/><stop offset='1' stop-opacity='0'/></radialGradient><path d='M0 0h100v100H0z' fill='url(#b)'/>"); assert!(near(r[50 * 100 + 50], !0, 6) && r[0] == 0 && near(r[50 * 100 + 75], 0x8040_4040, 70));
    at("<clipPath id='c'><circle cx='50' cy='50' r='20'/></clipPath><rect width='100' height='100' clip-path='url(#c)' fill='red'/><rect width='10' height='10'/>", &[(50, 50, R), (50, 20, 0), (5, 5, K)]); at("<mask id='c'><path fill='#fff' d='M0 0h50v100H0z'/></mask><g mask='url(#c)'><rect width='100' height='100' fill='red'/></g>", &[(25, 50, R), (75, 50, 0)]);
    // texto: deja tinta donde toca, también centrado
    let ink = |s: &str, x0: usize, x1: usize| { let p = pic(s); (0..100).any(|y| (x0..x1).any(|x| p[y * 100 + x] >> 24 > 200)) }; assert!(ink("<text x='5' y='50' font-size='40'>HH</text>", 5, 60) && !ink("<text x='5' y='50' font-size='40'>HH</text>", 90, 100)); assert!(ink("<text x='50' y='50' font-size='20' text-anchor='middle'>H<tspan>H</tspan></text>", 34, 50));
    // encaje: centrado, estirado o llenando
    let wide = |a: &str| { let p = decode(format!("<svg viewBox='0 0 10 10' {a}><rect width='10' height='10'/></svg>").as_bytes(), 40, 20).unwrap(); [0, 15, 39].map(|x| p[10 * 40 + x] >> 24 != 0) }; assert_eq!(wide(""), [false, true, false]); assert_eq!(wide("preserveAspectRatio='none'"), [true; 3]); assert_eq!(wide("preserveAspectRatio='xMinYMin'"), [true, true, false]);
    // dentro de una página: hereda el color del texto, y como máscara pone el del fondo
    let look = |h: &str| { let mut k = tw(h, 100.); let mut c = Canvas::new(100, 100).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., 0.); c.px[10 * 100 + 10] & 0xFF_FFFF };
    assert_eq!(look("<style>body{margin:0;color:red}svg{display:block;width:20px;height:20px}path{fill:currentColor}</style><svg viewBox='0 0 1 1'><path d='M0 0h1v1H0z'/></svg>"), 0xFF_0000); assert_eq!(look("<style>body{margin:0}</style><svg style='display:none'><symbol id=s viewBox='0 0 2 2'><path d='M0 0h2v2H0z'/></symbol></svg><svg width=20 height=20 fill=blue style='display:block'><use href='#s'/></svg>"), 0xFF);
    // rotos y hostiles
    let t0 = std::time::Instant::now(); let whole = "<svg viewBox='0 0 9 9'><path d='M1 1a3 2 9 1 0 4-1.5e1.2C1 2 3 4 5 6Zl3 3' transform='rotate(3)skewX(4)' stroke='red' stroke-dasharray='1,2'/><use href='#x'/><text>a<tspan>b</tspan></text></svg>"; for i in 0..whole.len() { let _ = decode(&whole.as_bytes()[..i], 9, 9); }
    pic("<g id='a'><use href='#a'/><use href='#a'/></g><use href='#a'/>"); let mut bomb = String::from("<g id='x0'><circle r='90'/></g>"); for i in 1..30 { bomb += &format!("<g id='x{i}'>{}</g>", format!("<use href='#x{}'/>", i - 1).repeat(10)); } pic(&(bomb + "<use href='#x29'/>"));
    for d in ["M1e38 1e38L-1e38 5 1e-40 NaN", "M0 0A1e-30 1e30 1e9 1 1 5 5", "M0 0l", "M", "zzz", "M0 0T1 1 2 2z z z M"] { pic(&format!("<path d='{d}' stroke='red' stroke-width='1e9' stroke-dasharray='1e-9'/>")); } pic(&format!("<path stroke='red' stroke-dasharray='.01' d='M0 0{}'/>", "h9e6h-9e6".repeat(3000))); pic("<g transform='scale(0)'><rect width='9' height='9'/></g><g transform='matrix(1 2 3)'><rect width='9' height='9'/></g><g transform='scale(1e30 1e30)scale(1e30)'><circle r='9' stroke='red'/></g>");
    pic(&format!("<path id='p' stroke='red' stroke-linejoin='round' d='M0 0{}'/>{}", "l1 1 -1 0".repeat(60_000), "<use href='#p'/>".repeat(3000)));
    pic(&format!("<clipPath id='c'><rect width='100' height='100' clip-path='url(#c)'/></clipPath>{}", "<g clip-path='url(#c)'>".repeat(5000))); pic("<linearGradient id='a' href='#b'/><linearGradient id='b' href='#a'/><rect width='9' height='9' fill='url(#a)'/>"); let s = t0.elapsed().as_secs_f32(); println!("trampas en {s:.1} s"); assert!(s < 60., "{s}");
}
#[test]
fn codificaciones() {
    assert_eq!(to_utf8(b"ma\xF1ana \x80".to_vec(), "text/html; charset=iso-8859-1", true), "mañana €".as_bytes()); assert_eq!(to_utf8(b"<meta charset=\"windows-1252\">\xE1".to_vec(), "text/html", true), "<meta charset=\"windows-1252\">á".as_bytes()); assert_eq!(to_utf8("ñ".into(), "text/html", true), "ñ".as_bytes()); assert_eq!(to_utf8(b"\xF1".to_vec(), "", true), "ñ".as_bytes());
}
#[test]
fn cascada() {
    let x = t("<style>:root{--m:10px;--c:#123456}#a{color:red!important}p.k{color:blue}div>p:nth-child(2){margin-left:calc(var(--m)*2 + 5px)}.z{color:var(--no,var(--c))}p:not(.k):hover{color:green}[data-x^=ab]{width:50%}.n{&.o{height:7px} & b{height:9px}}</style><div><p id=a class=k>1<p id=b class=k>2<p id=z class=z data-x=abc>3</div><i class='n o' id=n><b id=nb></b></i>");
    assert_eq!(x.st("a").i.color, 0xFFFF_0000); assert_eq!(x.st("b").i.color, 0xFF00_00FF); assert_eq!(x.st("b").m[3].px, 25.); assert_eq!(x.st("z").i.color, 0xFF12_3456); assert_eq!(x.st("z").w.pct, 0.5); assert_eq!(x.st("n").h.px, 7.); assert_eq!(x.st("nb").h.px, 9.);
    let x = t("<style>@media (max-width:500px){p{color:red}}@media (min-width:600px) and (max-width:900px){p{color:lime}}@media (700px<=width<=900px){p{height:3px}}*{border-width:0;border-style:solid}#w{border-bottom:2px dashed}</style><p id=p>x<p id=w>y"); assert_eq!(x.st("p").i.color, 0xFF00_FF00); assert_eq!(x.st("p").h.px, 3.); assert_eq!(x.st("p").bw[0], 0.); assert_eq!((x.st("w").bw[2], x.st("w").bs[2]), (2., 2));
    assert!(t("<style>:root{--a:var(--b);--b:var(--a)}p{color:var(--a,red);width:min(100px,50%)}</style><p id=p>x").st("p").w.set());   // ciclo de variables
    let x = t("<style>p::before{content:\"a\"/\"(ext)\"}pre{white-space:pre-wrap;white-space:-o-pre-wrap}</style><p id=p>x<pre id=r>1\n2</pre>"); let b = x.0.sty.of[x.id("p") as usize][1]; assert_eq!(x.0.sty.strs.get(x.0.sty.v[b as usize].content), b"a"); assert_eq!(x.st("r").i.wsp, Wsp::PreWrap);
    let x = t("<style>html{font-size:20px}#a{width:2rem;color:hsl(120 100% 25%);border-color:color-mix(in srgb,red 50%,blue)}#b{color:oklch(0.628 0.2577 29.23)}</style><p id=a>x<p id=b>"); assert_eq!(x.st("a").w.px, 40.); assert_eq!(x.st("a").i.color, 0xFF00_8000); assert_eq!(x.st("a").bc[0], 0xFF80_0080); assert_eq!(x.st("b").i.color >> 16 & 255, 255);
}
/// HTML y CSS corruptos al azar (semilla fija): no debe romperse ni colgarse.
fn corrupt(mut seed: u32) {
    let base = "<!doctype html><style>@media (min-width:1px){.a>b:not(.c)~i:nth-child(2n+1){margin:calc(1px + 2%) auto;color:rgba(1,2,3,.5)}}.g{display:grid;grid-template-columns:repeat(auto-fill,minmax(50px,1fr)) 2fr;gap:3px;grid-template-areas:'a b' 'c d'}.f{display:flex;flex-wrap:wrap}.f *{flex:1 1 10%;float:left;position:absolute;inset:0}p::after{content:\"\\201C\" attr(x)}:root{--x:var(--y,3px)}td{width:var(--x);border-radius:50%}</style><table border=1 cellpadding=2><caption>c</caption><tr><td colspan=3 rowspan=2>a<td>b<tr><th>c</table><div class=g><p>uno<b>dos</b><i>tres</i></p><img src=x width=10><ul><li>&eacute;&#x1F600;<ol start=3><li>z</ol></ul></div><div class='f a'><span style='padding:3px;border:1px dotted'>lorem ipsum dolor ñandú</span><select><option>1<option selected>2</select><textarea>t</textarea></div>".as_bytes();
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as usize % n }; let junk = b"<>\"'=/{}()[];:,&#%-*\\ \n0a9~+@!\x80\xFF"; let t0 = Instant::now(); let mut c = Canvas::new(200, 100).unwrap();
    for _ in 0..1000 {
        let mut s = base.to_vec(); for _ in 0..1 + rnd(12) { let at = rnd(s.len()); let j = junk[rnd(junk.len())]; match rnd(4) { 0 => s[at] = j, 1 => { let e = (at + rnd(20)).min(s.len()); s.drain(at..e); } 2 => { let b = rnd(s.len()); let e = (b + rnd(60)).min(s.len()); let x = s[b..e].to_vec(); s.splice(at..at, x); } _ => s.insert(at, j) } }
        let mut p = Page::new("https://a.com/", s, env(rnd(1500) as f32, 1.)); p.update(); let y = rnd(300) as f32; paint_page(&mut p, &mut c, 0., y, 0.); p.lay.hit(&p.sty.v, 50., 50., [0., 0.], 600.);
    }
    assert!(t0.elapsed().as_secs() < 30);
}
#[test] fn corruptos_1() { corrupt(12345); }
#[test] fn corruptos_2() { corrupt(777); }
#[test] fn corruptos_3() { corrupt(424242); }
#[test] fn corruptos_4() { corrupt(9_999_991); }

#[test]
fn bloques() {
    let x = t("<style>body{margin:0}</style><div id=o style='width:300px;padding:10px;border:1px solid'><div id=i style='margin:20px 0;height:30px'></div></div>"); assert_eq!(x.bx("o")[2..], [322., 92.]); assert_eq!(x.bx("i")[..3], [11., 31., 300.]);
    let x = t("<style>body{margin:0}p{margin:10px 0;height:20px}</style><div id=d><p id=a></p><p id=b></p></div>"); assert_eq!((x.bx("a")[1], x.bx("b")[1], x.bx("d")[3]), (10., 40., 50.));   // márgenes fundidos
    let x = t("<style>body{margin:0}</style><div style='float:left;width:100px;height:50px'></div><div id=t style='overflow:hidden;height:10px'></div><div id=c style='clear:both;height:1px'></div>"); assert_eq!((x.bx("t")[0], x.bx("t")[2], x.bx("c")[1]), (100., 700., 50.));
    let x = t("<style>body{margin:0}#r{position:relative;width:200px;height:100px;margin:50px}#a{position:absolute;right:10px;bottom:10px;width:20px;height:20px}</style><div id=r><div id=a></div></div>"); assert_eq!(x.bx("a")[..2], [220., 120.]);
    let x = t("<style>body{margin:0;font:16px Arial}</style><div id=d style='width:120px'>palabra (<a id=l href=x>enlace largo</a>), fin y sigue</div>"); assert!(x.bx("d")[3] > 30.); let [lx, ly, ..] = x.bx("l"); assert!(lx >= 0.); assert_eq!(x.0.lay.hit(&x.0.sty.v, lx + 2., ly + 5., [0., 0.], 600.), x.id("l"));
    let x = t("<style>body{margin:0}.c{position:fixed;top:0;left:0;width:90px;height:90px;pointer-events:none}.c i{position:absolute;left:50px;top:0;width:9px;height:9px;pointer-events:auto}</style><div id=d style='height:90px'></div><div class=c><i id=l></i></div>"); assert_eq!(x.0.lay.hit(&x.0.sty.v, 5., 5., [0., 0.], 600.), x.id("d")); assert_eq!(x.0.lay.hit(&x.0.sty.v, 52., 5., [0., 0.], 600.), x.id("l"));
}
#[test]
fn flex_grid_tablas() {
    let x = t("<style>body{margin:0}#f{display:flex;gap:10px;width:310px}#f div{height:20px}</style><div id=f><div id=a style='flex:1'></div><div id=b style='flex:2'></div><div id=c style='width:0;height:50px'></div></div>"); assert!((x.bx("a")[2] - 290. / 3.).abs() < 0.5); assert!((x.bx("b")[2] - 580. / 3.).abs() < 0.5); assert_eq!(x.bx("f")[3], 50.);
    let x = t("<style>body{margin:0}#f{display:flex;flex-direction:column;height:200px;width:100px}</style><div id=f><div id=a style='height:20px'></div><div id=b style='flex:1'></div><div id=c style='margin-top:auto;height:10px'></div></div>"); assert_eq!((x.bx("b")[3], x.bx("c")[1]), (170., 190.));
    let x = t("<style>body{margin:0}#f{display:flex;height:40px}#a{display:flex}#b{height:100%;width:9px}#c{height:60px}</style><div id=f><div id=a><div id=b><div id=c></div></div></div></div>"); assert_eq!((x.bx("a")[3], x.bx("b")[3]), (40., 40.));   // el % de una caja estirada
    let x = t("<style>body{margin:0;display:flex;flex-direction:column;min-height:300px}#m{flex:1}#i{height:900px}</style><div id=m><div id=i></div></div><div id=p style='height:10px'></div>"); assert_eq!((x.bx("m")[3], x.bx("p")[1]), (900., 900.));   // `flex:1` no baja del alto de su contenido
    let x = t("<style>body{margin:0}#g{display:grid;grid-template-columns:100px 1fr 2fr;gap:10px;width:420px}#g div{height:10px}</style><div id=g><div></div><div id=b></div><div id=c></div><div id=d style='grid-column:2/4'></div></div>"); assert_eq!((x.bx("b")[0], x.bx("b")[2], x.bx("c")[2]), (110., 100., 200.)); assert_eq!((x.bx("d")[1], x.bx("d")[2]), (20., 310.));
    let x = t("<style>body{margin:0}#g{display:grid;grid-template-areas:'h h' 's m';grid-template-columns:50px 1fr;width:200px}#h{grid-area:h;height:5px}#s{grid-area:s}#m{grid-area:m}</style><div id=g><div id=m>x</div><div id=s></div><div id=h></div></div>"); assert_eq!((x.bx("h")[2], x.bx("h")[1]), (200., 0.)); assert_eq!(x.bx("m")[..2], [50., 5.]);
    let x = t(r#"<style>body{margin:0;font:10px/10px monospace}*{box-sizing:border-box}#g{display:grid;grid-template-columns:[a] 100px [m] 1fr [z];grid-template-rows:auto auto;gap:10px;width:310px}#s{display:grid;grid-column:1/-1;grid-template-columns:subgrid;padding:0 5px;border-left:1px solid}#s i{display:block;height:7px}#s2{grid-column:m/z}#c{display:grid;grid-template-columns:repeat(2,100px);gap:0 10px}.k{display:grid;grid-row:span 3;grid-template-rows:subgrid;padding:4px 0;gap:6px}.k i{display:block}#l{display:grid;grid-template-columns:auto 1fr;width:300px}#l li{display:grid;grid-column:1/-1;grid-template-columns:subgrid}#l b{width:max-content}</style><div id=g><div id=s><i id=s1></i><i id=s2></i><i id=s3></i></div></div><div id=c><div class=k id=k1><i id=a1 style=height:10px></i><i id=a2 style=height:30px></i><i id=a3 style=height:5px></i></div><div class=k id=k2><i id=b1 style=height:20px></i><i id=b2 style=height:8px></i><i id=b3 style=height:9px></i></div><i id=fin></i></div><ul id=l style="padding:0;margin:0;list-style:none"><li><b style="padding-left:30px" id=l1></b><u id=l2>x</u></li><li><b style="padding-left:80px" id=l3></b><u id=l4>x</u></li></ul>"#); let q = |l: &[&str]| l.iter().map(|i| { let b = x.bx(i); format!("{:.0} {:.0} {:.0} {:.0}", b[0], b[1], b[2], b[3]) }).collect::<Vec<_>>().join("|");   // `subgrid`: comprobado con otro navegador
    assert_eq!(q(&["s", "s1", "s2", "s3"]), "0 0 310 14|6 0 94 7|110 0 195 7|6 7 94 7"); assert_eq!(q(&["k1", "a1", "a2", "a3"]), "0 24 100 79|0 28 100 10|0 54 100 30|0 90 100 5"); assert_eq!(q(&["k2", "b1", "b2", "b3", "fin"]), "110 24 100 79|110 28 100 20|110 54 100 8|110 90 100 9|0 103 100 0"); assert_eq!(q(&["l1", "l2", "l3", "l4"]), "0 103 30 10|80 103 220 10|0 113 80 10|80 113 220 10");
    let x = t("<style>body{margin:0}#g{--p:min(1240px,calc(100% - 64px));--c:min(calc(300px + 48px),var(--p));display:grid;width:1000px;grid-template-columns:calc((var(--p) - var(--c))/2) minmax(0,calc((var(--c) - 72px)/2)) 1fr}#a{width:max(50%,calc(100% - 700px))}</style><div id=g><b id=b>x</b><b id=c>x</b></div><div id=a></div>"); assert_eq!((x.bx("b")[2], x.bx("c")[2]), (294., 138.)); assert_eq!(x.bx("a")[2], 400.);   // cuentas con % que no se pueden resumir
    let x = t("<style>body{margin:0}table{border-spacing:0}td{padding:0}</style><table id=t width=400><tr><td id=a width=100>a<td id=b>b<tr><td id=c colspan=2>c</table>"); assert_eq!((x.bx("a")[2], x.bx("b")[2], x.bx("c")[2]), (100., 300., 400.));
    let x = t("<style>body{margin:0}table{border-spacing:0;width:400px}td{padding:0;width:25%}</style><table><tr><td id=a>a<td id=b>b</table>"); assert_eq!((x.bx("a")[2], x.bx("b")[2]), (200., 200.));   // no llegan a 100: lo que sobra se reparte
    let x = t("<style>b{float:left;clear:left;letter-spacing:3px}</style><b id=a>eee</b><b id=b>ééé</b>"); assert_eq!(x.bx("a")[2], x.bx("b")[2]);   // el espacio entre letras cuenta letras, no bytes
    let t0 = Instant::now(); t(&("<style>.f{display:flex;flex-direction:column}</style>".to_string() + &"<div class=f>".repeat(60) + "x")); assert!(t0.elapsed().as_millis() < 1000);   // flex anidado sin coste exponencial
}
/// Pintado a varias escalas: con radios fraccionarios no debe colgarse ni salirse del lienzo.
/// Con NAV_BR=carpeta: cada `x.br` tiene que dar lo mismo que `x`.
#[test]
fn brotli() {
    let p = |b: &[u8]| crate::brotli::unpack(b, 1 << 26); let b = crate::net::b64(b"GxwBkBwJdozOogOHMjsPuA6tTiq7Ip1iQWuQt7C+jnHAPjzJhuebD257jK1vW8a2D9K0AACrOOwZ3nmfHiSQAKgRDVocvw4="); let want = "El navegador propio: «hola», the first of the time; the first of the time. function(){return}".repeat(3); assert_eq!(p(&b).unwrap(), want.as_bytes()); assert!(crate::brotli::unpack(&b, 100).is_none()); for i in 0..b.len() { p(&b[..i]); let mut c = b.clone(); for k in 0..8 { c[i] ^= 1 << k; p(&c); } }
    if let Ok(d) = std::env::var("NAV_BR") { let mut n = 0; for f in std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "br")) { let got = p(&std::fs::read(&f).unwrap()); assert!(got.as_deref() == Some(&std::fs::read(f.with_extension("")).unwrap()[..]), "{f:?}: {:?}", got.map(|g| g.len())); n += 1; } println!("{n} iguales"); }
}
/// Una letra de prueba hecha para esto: A es un cuadrado que ensancha con el grosor (de 400 a 900), B es la A más arriba, C tiene una curva; U+E000, o la palabra «search», es un icono.
const MINI: &str = "d09GMgABAAAAAAH4AA0AAAAABQQAAAGoAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAHFgGYAB4LyQKgiSBQjBIATYCJAMoCxwABCAFgQcHIBumAwCuCjK5uh3NuDjaEjEQphsbvf1+bkT0+5U9/71FUIcpH3ZRrE8HHaCPBbJXcXqNDTlAn43+5rZOLMvJZBARjLJ/xiaY9hpC/g/tmwWS52D8Nyeo6Kg6Df7fW7zt+QCPyj9xhjfIgOLjpkAju0SGiWcTDLTnxwUcfN7+NioxT2R993laBUMHTsq1lBtIhVaQp1MZhCCqiuiLHcJfZDv1DQyNRHSVfEg6KljmoIsqnPiqvEbBuwBfP6GLBgVrRbBW3QVrc0V1wlXsJszyfNXihMsd7KX2W+c/rb2VEx0BAHTBQFcw14g1+s/UdogcU15DgAnYwQgncQF9jEGQVkRrjdOZ1NFa0a/r2aI7KqNGLZvtxt3N8Sj+u/Pegb9McX77bWMBPQ05OYe7kW35Kwg4a7KJzjHR8xjWvlyCF5cjJ59fihfvCMLDo//9mP0/pfyFP333S8rytzdXNCCU1y2SJAzQ22uuA9N5a5eTKoKJKgE0oDGCriMBRBcBjZ6uQOiaKFIHYmzlbjWmDhth7JRFZOD/5ftzXXcU7hAXVgl1LMx1YlJmiwAA";
#[test]
fn letras_propias() {
    let b = crate::net::b64(MINI.as_bytes()); let css = "@font-face{font-family:'Mi Letra';src:url(x.eot);src:url('x.eot?#a') format('embedded-opentype'),url(mini.woff2) format(\"woff2\"),url(no.ttf);font-weight:400 900;unicode-range:U+20,U+41-5A,U+E0??}@font-face{font-family:Otra;src:local(Arial),url(otra.woff)}body{margin:0;font:20px 'mi letra',monospace}b,p,i{display:inline-block}";
    let mut x = t(&format!("<style>{css}</style><b id=a>AB</b><p id=b style='font-weight:900'>AC</p><i id=c>&#xE000;</i><i id=d style='font-family:monospace'>AB</i><i id=e style='font-family:Otra'></i>")); let id = |u: &str| u.to_string(); let near = |a: f32, b: f32| if (a - b).abs() < 1.1 { Ok(()) } else { Err(format!("{a}, y no {b}")) };
    let before = x.bx("a")[2]; near(before, x.bx("d")[2]).unwrap(); let l = x.0.webs.wanted(id); assert!(l.len() == 1 && l[0].ends_with("mini.woff2"), "{l:?}"); assert!(x.0.webs.wanted(id).is_empty());   // cada una se pide una vez, y solo si hay algo escrito con ella
    assert!(!x.0.webs.arrived("http://otra.com/x", id, Some(&b)) && x.0.webs.arrived(&l[0], id, Some(&b))); x.0.layout_dirty = true; x.0.update(); near(x.bx("a")[2], 27.6).unwrap(); near(x.bx("b")[2], 30.).unwrap(); near(x.bx("c")[2], 20.).unwrap(); near(x.bx("d")[2], before).unwrap();
    let ink = |s: &str, w: u16| { let mut st = x.st(s).clone(); st.i.weight = w; let f = crate::paint::font(&st); let mut c = Canvas::new(40, 40).unwrap(); c.fill(0., 0., 40., 40., 0xFFFF_FFFF); c.text(&f, 0., 0., "A", 0xFF00_0000, 0.); c.px.iter().map(|p| 255 - (p >> 8 & 255)).sum::<u32>() as f32 / 255. }; near(ink("a", 400), 8. * 14.).unwrap(); assert!(ink("a", 900) > 13. * 14., "{}", ink("a", 900));   // 8 y 14 píxeles de ancho por 14 de alto
    let mut y = t(&format!("<style>{css}</style><b id=a>AB</b>")); let l = y.0.webs.wanted(id); assert!(y.0.webs.arrived(&l[0], id, None)); y.0.layout_dirty = true; y.0.update(); near(y.bx("a")[2], before).unwrap(); near(x.bx("a")[2], 27.6).unwrap();   // si no llega, la de repuesto; y cada página tiene las suyas
    let mut z = t("<style>@font-face{font-family:I;src:url(i.woff2);font-display:block}body{margin:0;font:20px I,monospace}b{display:inline-block;font-weight:400}</style><b id=a>search</b><b id=b>sea <u>search</u>s</b><b id=c>\u{E000}</b>"); let l = z.0.webs.wanted(id); assert_eq!(l.len(), 1); assert!(z.0.webs.arrived(&l[0], id, Some(&b))); z.0.layout_dirty = true; z.0.update(); near(z.bx("a")[2], 20.).unwrap(); near(z.bx("b")[2], 18. + 12. + 20. + 6.).unwrap(); near(z.bx("c")[2], 20.).unwrap();
}
/// Con NAV_WOFF=carpeta: cada `x.woff2` y `x.woff` tiene que dar las mismas letras que `x.ttf`.
#[test]
fn letras_web() {
    if let Ok(d) = std::env::var("NAV_WOFF") { for f in std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "woff" || e == "woff2") && f.with_extension("ttf").exists()) {
        let face = |p: &Path| { let b = std::fs::read(p).unwrap(); let t = Instant::now(); let o = crate::woff::open(&b); let ms = t.elapsed().as_secs_f32() * 1e3; let o = o.unwrap_or_else(|| panic!("{p:?}")); println!("{p:?}: {} -> {} en {ms:.1} ms", b.len(), o.len()); ttf::Face::new(ttf::Blob::Web(std::rc::Rc::new(o)), 0, 0).unwrap() }; let (a, b) = (face(&f), face(&f.with_extension("ttf")));
        for g in 0..=u16::MAX { let l = |f: &ttf::Face| { let mut o = vec![]; f.outline(g, 100., 0., 0., &mut o); (o, f.adv(g)) }; assert!(l(&a) == l(&b), "{f:?} {g}"); } for c in (32..0x3000).chain(0x1F300..0x1F700).filter_map(char::from_u32) { assert_eq!(a.gid(c), b.gid(c)); }
    } }
}
/// Con NAV_VAR=carpeta: `x.woff2`, que trae todos los grosores, puesto en uno tiene que dar lo mismo que `x@700.ttf` y `x@350.ttf`, hasta el redondeo.
#[test]
fn grosores() {
    if let Ok(d) = std::env::var("NAV_VAR") { for f in std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "ttf")) {
        let n = f.file_stem().unwrap().to_string_lossy().to_string(); let (n, w) = n.split_once('@').unwrap(); let face = |p: &Path| ttf::Face::new(ttf::Blob::Web(std::rc::Rc::new(crate::woff::open(&std::fs::read(p).unwrap()).unwrap())), 0, 0).unwrap(); let (a, b) = (face(&f.with_file_name(format!("{n}.woff2"))).weigh(w.parse().unwrap()), face(&f)); let (mut worst, mut wide, mut moved) = (0f32, 0, 0); let plain = face(&f.with_file_name(format!("{n}.woff2")));
        let mut all = 0; for g in (32..0x30000).filter_map(char::from_u32).map(|c| a.gid(c)).filter(|&g| g != 0) { all += 1; let l = |f: &ttf::Face| { let mut o = vec![]; f.outline(g, f.em, 0., 0., &mut o); o }; let (p, q) = (l(&a), l(&b)); assert_eq!(p.len(), q.len()); moved += (p != l(&plain)) as i32; for (p, q) in p.iter().flatten().zip(q.iter().flatten()) { worst = worst.max((p.0 - q.0).abs()).max((p.1 - q.1).abs()); } wide = wide.max((a.adv(g) - b.adv(g)).abs()); }
        println!("{n} {w}: se aparta {worst} de {}, a lo ancho {wide}, cambian {moved}", a.em); assert!(worst <= 1.6 && wide <= 1 && (moved * 2 > all || w == "350"));
    } }
}
#[test]
fn raton() {
    let page = |css: &str, body: &str| tw(&format!("<style>*{{margin:0}}{css}</style>{body}"), 300.).0; let id = |p: &Page, s: &str| crate::html::by_id(&p.dom, s); let col = |p: &Page, s: &str| { let n = id(p, s); p.sty.v[p.sty.of[n as usize][0] as usize].i.color & 0xFF_FFFF };
    // colores: basta con repintar, y lo pintado es lo mismo que calculándolo todo de nuevo
    let mut p = page("a:hover{color:red}a:hover+i{color:lime}.m:hover b{color:blue}.m:not(:hover) u{color:#123}u{color:#456}", "<div class=m id=m><a id=a href=x>uno</a><i id=i>dos</i><b id=b style='font-size:20px'>tres</b></div><p id=p><u id=u>x</u></p><div class=m><u id=v>y</u></div>"); let seen = |p: &Page| ["a", "i", "b", "u", "v"].map(|s| col(p, s));
    let zero = seen(&p); assert_eq!((zero[3], zero[4]), (0x445566, 0x112233)); let (a, b, v) = (id(&p, "a"), id(&p, "b"), id(&p, "v")); assert!(p.point(0, a)); assert!(!p.layout_dirty && !p.style_dirty && p.fresh); assert_eq!(seen(&p), [0xFF0000, 0x00FF00, 0x0000FF, 0x445566, 0x112233]);
    let same = |p: &mut Page| { let one = |p: &mut Page| { let mut c = Canvas::new(300, 100).unwrap(); paint_page(p, &mut c, 0., 0., 0.); c.px }; let x = one(p); let l = seen(p); p.style_dirty = true; p.update(); assert_eq!(seen(p), l); assert!(one(p) == x); }; same(&mut p);
    assert!(p.point(0, b)); assert_eq!(seen(&p), [zero[0], zero[1], 0x0000FF, 0x445566, 0x112233]); same(&mut p); assert!(p.point(0, v)); assert_eq!(seen(&p), [zero[0], zero[1], zero[2], 0x445566, 0x445566]); assert!(p.point(0, NONE)); assert_eq!(seen(&p), zero); same(&mut p); let u = id(&p, "p"); p.fresh = false; assert!(!p.point(0, u) && !p.dirty());
    // lo que cambia de tamaño o aparece sí recoloca
    let mut p = page("#n ul{display:none}#n li:hover>ul{display:block}#n li:hover{padding-top:9px}", "<div id=n><li id=l>menú<ul><li id=s>dentro</ul></li></div>"); let (l, s) = (id(&p, "l"), id(&p, "s")); assert!(p.lay.pos(s).is_none()); assert!(p.point(0, l) && p.layout_dirty); p.update(); assert!(p.lay.pos(s).is_some()); assert!(p.point(0, s)); p.update(); assert!(p.lay.pos(s).is_some()); assert!(p.point(0, NONE)); p.update(); assert!(p.lay.pos(s).is_none());
    // `:has`, hermanos, la pulsación y el foco; y una página sin nada de esto no guarda las reglas
    let mut p = page("body:has(a:hover) p{color:red}h1:hover~p{color:lime}a:active{color:blue}input:focus{color:#111}div:focus-within{color:#222}input:focus-visible{background:#333}", "<h1 id=h>t</h1><a id=a href=x>x</a><p id=p>y</p><div id=d><input id=i></div>"); let (a, h, i, d) = (id(&p, "a"), id(&p, "h"), id(&p, "i"), id(&p, "d")); p.point(0, a); p.update(); assert_eq!(col(&p, "p"), 0xFF0000); p.point(0, h); p.update(); assert_eq!(col(&p, "p"), 0x00FF00);
    p.point(1, a); p.update(); assert_eq!(col(&p, "a"), 0x0000FF); p.active = i; assert!(p.dirty()); p.update(); assert_eq!((col(&p, "i"), col(&p, "d")), (0x111111, 0x222222)); p.active = d; p.update(); assert_eq!(col(&p, "d"), 0x222222); assert_ne!(col(&p, "i"), 0x111111); p.active = NONE; p.update(); assert_eq!(col(&p, "d"), 0);
    // pasar mucho rato el ratón por encima no acumula sin fin
    let mut p = page(":root{--c:red}a:hover{--d:1px;color:var(--c)}", "<a id=a href=x>x</a><a id=b href=x>x</a>"); let (a, b) = (id(&p, "a"), id(&p, "b")); for _ in 0..6000 { p.point(0, a); p.point(0, b); if p.dirty() { p.update(); p.fresh = false; } } assert!(p.sty.v.len() < 5000); assert_eq!(col(&p, "b"), 0xFF0000);
}
/// Transiciones y animaciones, con el reloj quieto para saber qué toca en cada momento.
#[test]
fn animaciones() {
    let page = |css: &str, body: &str| { let mut p = Page::new("https://a.com/", format!("<style>*{{margin:0}}{css}</style>{body}").into_bytes(), env(300., 1.)); p.clock = Some(0.); p.update(); p };
    let id = |p: &Page, s: &str| by_id(&p.dom, s); let st = |p: &Page, s: &str| -> Style { let n = by_id(&p.dom, s); p.sty.v[p.sty.of[n as usize][0] as usize] }; let at = |p: &mut Page, ms: f64| { p.clock = Some(ms); p.animate() };
    let op = |p: &Page, s: &str| { let b = p.lay.box_of(by_id(&p.dom, s)).unwrap(); p.lay.fx.get(&b).map_or(1., |f| f.op) }; let near = |a: f32, b: f32| (a - b).abs() < 0.02; let news = |p: &mut Page| { let l: Vec<_> = std::mem::take(&mut p.moves.news).iter().map(|n| format!("{}:{}", n.ty, n.name)).collect(); l.join(" ") };
    let shot = |p: &mut Page, x: usize, y: usize| { let mut c = Canvas::new(300, 200).unwrap(); paint_page(p, &mut c, 0., 0., 0.); c.px[y * 300 + x] & 0xFF_FFFF };
    // una transición al pasar el ratón: solo se repinta, y al acabar no queda nada en marcha
    let mut p = page("#a{width:100px;height:100px;background:red;opacity:1;transition:opacity 1s linear}#a:hover{opacity:0}", "<div id=a></div>"); assert!(p.moves.none() && p.due().is_none()); let a = id(&p, "a");
    p.point(0, a); assert!(!p.layout_dirty && !p.style_dirty); assert!(p.due().is_some()); assert_eq!(op(&p, "a"), 1.); at(&mut p, 500.); assert!(near(op(&p, "a"), 0.5)); assert!(matches!(shot(&mut p, 50, 50), 0xFF7F7F | 0xFF8080)); let r = at(&mut p, 600.).unwrap(); assert!(r[0] <= 0. && r[1] >= 100. && r[1] < 120., "{r:?}");
    p.point(0, NONE); at(&mut p, 700.); assert!(near(op(&p, "a"), 0.5) || op(&p, "a") > 0.4, "{}", op(&p, "a")); at(&mut p, 5000.); assert_eq!(op(&p, "a"), 1.); at(&mut p, 5001.); assert_eq!(news(&mut p), "transitionrun:opacity transitionstart:opacity transitioncancel:opacity transitionrun:opacity transitionstart:opacity transitionend:opacity"); assert!(p.due().is_none(), "queda algo en marcha");
    // colores y medidas: vuelven a calcularse solo ellos, y lo que cambia de tamaño recoloca
    let mut p = page("#a{color:#000;width:100px;height:10px;transition:all 1s linear}#a.x{color:#fff;width:200px}#a.y{display:none}#b:hover{color:red}", "<div id=a>x</div><p id=b>y</p>"); let a = id(&p, "a"); let class = |p: &mut Page, c: &str| { let a = by_id(&p.dom, "a"); p.dom.set_attr(a, a!("class"), c.as_bytes()); p.style_dirty = true; p.update(); }; class(&mut p, "x"); let w = |p: &Page| p.lay.pos(a).unwrap()[2];
    assert_eq!(w(&p), 100.); at(&mut p, 250.); assert!(near(w(&p), 125.)); assert!((0x3E..=0x41).contains(&(st(&p, "a").i.color & 0xFF))); at(&mut p, 1000.); assert_eq!(w(&p), 200.); assert_eq!(st(&p, "a").i.color & 0xFF_FFFF, 0xFF_FFFF); at(&mut p, 1001.); news(&mut p); assert!(p.due().is_none()); class(&mut p, "y"); assert!(p.moves.none()); class(&mut p, ""); assert_eq!(w(&p), 100., "lo que aparece no viene de ningún sitio");
    // el atributo `style`, que es lo que más cambian los scripts, no obliga a mirar toda la página
    let mut p = page("#b:hover{color:red}#a{transition:transform 1s linear;width:50px;height:50px;background:red}", "<div id=a></div><p id=b></p>"); let a = id(&p, "a"); let style = |p: &mut Page, s: &str| { let n = by_id(&p.dom, "a"); p.dom.set_attr(n, a!("style"), s.as_bytes()); p.restyle(n); assert!(!p.style_dirty); p.update(); };
    style(&mut p, "transform:translateX(100px)"); assert_eq!(p.lay.pos(a).unwrap()[0], 0.); at(&mut p, 500.); assert!(near(p.lay.pos(a).unwrap()[0], 50.)); assert_eq!(p.lay.flat(a).unwrap()[0], 0.); assert_eq!(p.lay.hit(&p.sty.v, 90., 20., [0., 0.], 600.), a); assert_ne!(p.lay.hit(&p.sty.v, 20., 20., [0., 0.], 600.), a); assert_eq!((shot(&mut p, 90, 20), shot(&mut p, 20, 20)), (0xFF0000, 0xFFFFFF)); at(&mut p, 1e4); assert_eq!(p.lay.pos(a).unwrap()[0], 100.);
    // `@keyframes`, con espera, vueltas, ida y vuelta, y lo que queda al final
    let k = "@keyframes k{from{opacity:0;transform:rotate(0)}50%{opacity:1}to{opacity:.5;transform:rotate(90deg)}}"; let mut p = page(&format!("{k}#a{{width:100px;height:20px;background:red;animation:k 1s linear .5s 2 alternate both}}"), "<div id=a></div>");
    assert_eq!(op(&p, "a"), 0.); for (t, o) in [(400., 0.), (750., 0.5), (1000., 1.), (1250., 0.75), (1500., 0.5), (2000., 1.), (2250., 0.5), (9000., 0.)] { at(&mut p, t); assert!(near(op(&p, "a"), o), "{t}: {}", op(&p, "a")); } assert_eq!(news(&mut p), "animationstart:k animationiteration:k animationend:k"); at(&mut p, 9001.); assert!(p.due().is_none());
    // una que no acaba nunca sigue siempre, y sin gastar memoria; quitarla la para
    let mut p = page("@keyframes g{to{color:red;width:200px}}#a{width:100px;animation:g 1s infinite}#a.n{animation:none}#b:hover{color:red}", "<div id=a>x</div><p id=b></p>"); for i in 0..400 { at(&mut p, i as f64 * 16.); } assert!(p.sty.v.len() < 20, "{}", p.sty.v.len()); assert!(p.due().is_some() && !p.moves.busy()); class(&mut p, "n"); assert!(p.moves.none()); assert_eq!(w2(&p), 100.);
    // al volver a calcular la página entera a mitad, sigue por donde iba
    let mut p = page("@keyframes g{to{width:200px}}#a{width:100px;animation:g 1s linear forwards}", "<div id=a>x</div><p id=b></p>"); at(&mut p, 500.); assert!(near(w2(&p), 150.)); p.style_dirty = true; p.update(); assert!(near(w2(&p), 150.)); at(&mut p, 800.); assert!(near(w2(&p), 180.)); at(&mut p, 3000.); assert_eq!(w2(&p), 200.); p.style_dirty = true; p.update(); assert_eq!(w2(&p), 200.); p.sleep(); p.update(); assert_eq!(w2(&p), 200., "al despertar sigue como quedó");
}
fn w2(p: &Page) -> f32 { p.lay.pos(by_id(&p.dom, "a")).unwrap()[2] }
#[test]
fn texto_desde_atributos() {
    let p = tw("<style>[data-t]::before{content:'<' attr(data-t, 'x') '>'}</style><b id=a data-t='hola'></b><b id=b>&lt;hola></b><b id=c data-t></b><b id=d>&lt;></b>", 400.).0; let w = |i| p.lay.pos(by_id(&p.dom, i)).unwrap()[2];
    assert!(w("a") > 20. && w("a") == w("b") && w("c") == w("d"));
}
#[test]
fn columnas_ceñidas() {
    let p = tw("<style>*{margin:0;padding:0}div{display:grid;width:300px}b{display:block;width:20px;height:9px}</style><div style='grid-template-columns:min-content minmax(0,auto)'><b id=a></b><p id=b>x</div><div style='grid-template-columns:min-content max-content'><b></b><p id=c><b></b></div><div style='grid-template-columns:fit-content(50px) 1fr'><p id=d>aa aa aa aa aa aa aa</p><p id=e>x</div>", 400.).0;
    assert_eq!(["b", "c", "e"].map(|i| p.lay.pos(by_id(&p.dom, i)).unwrap()[0]), [20., 20., 50.]); assert_eq!(p.lay.pos(by_id(&p.dom, "b")).unwrap()[2], 280.);
}
#[test]
fn topes_con_porcentaje() {
    let l = [("min(100%,800px)", 200.), ("min(100%,80px)", 80.), ("max(50%,150px)", 150.), ("max(50%,30px)", 100.), ("clamp(50px,50%,80px)", 80.), ("clamp(50px,10%,80px)", 50.), ("calc(min(100%,800px) - 20px)", 180.), ("min(100% - 20px,60px*2)", 120.), ("calc(20px - max(-50%,-30px))", 50.), ("calc(min(100%,80px)/2)", 40.), ("min(50%,25%)", 50.), ("max(min(50%,90px),95px)", 95.)];
    let h: String = l.iter().enumerate().map(|(i, (w, _))| format!("<div style='width:200px'><p id=p{i} style='width:{w}'>x</p></div>")).collect(); let p = tw(&format!("<style>*{{margin:0;padding:0}}</style>{h}"), 1000.).0;
    for (i, (w, want)) in l.iter().enumerate() { assert_eq!(p.lay.pos(by_id(&p.dom, &format!("p{i}"))).unwrap()[2], *want, "{w}"); }
}
#[test]
fn contenedor_no_ensancha() {
    let p = tw("<style>*{margin:0}i{display:block;width:900px;height:9px}</style><div style='display:grid;width:200px'><p id=a>x</p><div style='container-type:inline-size;overflow:hidden'><i></i></div></div><div style='display:grid;width:200px'><p id=b>x</p><div><i></i></div></div>", 300.).0;
    assert_eq!(["a", "b"].map(|i| p.lay.pos(by_id(&p.dom, i)).unwrap()[2]), [200., 900.]);
    let p = tw("<style>*{margin:0;padding:0}u{float:left;width:20px;height:9px}input{appearance:none;width:20px;height:20px;border:0}input:checked:before{content:'';display:block;width:5px;height:7px}</style><div id=a style='display:inline-flex;flex-direction:column'><u></u><u style='width:30px'></u></div><input type=checkbox checked><input type=checkbox>", 300.).0;   // los flotantes de un contenedor flexible no van uno al lado del otro, y la página dibuja la marca de sus casillas
    let q = tw("<style>*{margin:0;padding:0}ul{list-style:none}b{display:inline-block;width:9px;height:9px}</style><ul><details><summary><b id=a></b></summary></details><details><summary style='list-style:none'><b id=b></b></summary></details><details><summary style='display:grid;grid-template-columns:1fr 26px'><p id=c>x</p></summary></details>", 300.).0;
    let x = ["a", "b", "c"].map(|i| q.lay.pos(by_id(&q.dom, i)).unwrap()); assert!(x[0][0] > 4. && x[1][0] == 0. && x[2][2] == 274., "{x:?}");
    assert_eq!(p.lay.pos(by_id(&p.dom, "a")).unwrap()[2], 30.); assert_eq!(p.lay.b.0.iter().filter(|b| (b.w, b.h) == (5., 7.)).count(), 1);
}
#[test]
fn capas_de_estilos() {
    let p = tw("<style>@layer a, b; p{width:1px} @layer b{#x{width:2px;height:2px;margin-top:2px!important;top:2px}} @layer a{#x.c{height:3px;margin-top:3px!important;top:3px;left:3px}} @layer{#x{left:4px}} p{margin-top:5px!important} @layer b{@layer z{#x{right:6px}} p{right:7px}}</style><p id=x class=c>", 300.).0;
    let s = &p.sty.v[p.sty.of[by_id(&p.dom, "x") as usize][0] as usize]; assert_eq!((s.w.px, s.h.px, s.m[0].px, s.inset[0].px, s.inset[3].px, s.inset[1].px), (1., 2., 3., 2., 4., 6.));
}
#[test]
fn ayuda_y_variables_en_dibujos() {
    let p = tw("<style>:root{--c:#0f0}#a::placeholder{color:#f00;opacity:.5}#b::placeholder{opacity:0}</style><input id=a placeholder=x><input id=b placeholder=x><input id=c placeholder=x><svg><rect id=d fill='var(--c)'/><rect id=e fill='var(--no)'/></svg>", 300.).0;
    let s = |i: &str| &p.sty.v[p.sty.of[by_id(&p.dom, i) as usize][0] as usize]; assert_eq!(["a", "b", "c"].map(|i| s(i).hint >> 24), [127, 0, 0]); assert_eq!((s("a").hint & 0xFF_FFFF, s("b").hint != 0, s("c").hint, s("d").i.fill.c, s("e").i.fill.c == s("d").i.fill.c), (0xFF_0000, true, 0, 0xFF00_FF00, false));
}
/// Una caja redonda que recorta deja sus esquinas como estaban, también con lo que lleva dentro por libre.
#[test]
fn recorte_redondo() {
    let shot = |css: &str| { let mut k = tw(&format!("<style>*{{margin:0}}</style><div style='width:40px;height:40px;border-radius:20px;{css}'><p style='height:40px;background:#f00'></p><b style='position:absolute;top:0;left:0;width:9px;height:9px;background:#00f'></b></div>"), 60.); let mut c = Canvas::new(60, 60).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., 0.); move |x: usize, y: usize| c.px[y * c.w as usize + x] & 0xFF_FFFF };
    let (a, b) = (shot("overflow:hidden;position:relative"), shot("")); assert_eq!([a(1, 1), a(38, 38), a(20, 20), a(8, 8), a(20, 1)], [0xFF_FFFF, 0xFF_FFFF, 0xFF_0000, 0x00_00FF, 0xFF_0000]); assert_eq!((b(1, 1), b(38, 38)), (0x00_00FF, 0xFF_0000));
}
/// El margen del primero con algo dentro sale por encima de los vacíos, y se queda en la caja que no lo deja pasar.
#[test]
fn margen_que_atraviesa() {
    let p = tw("<style>*{margin:0}</style><div style='position:absolute;top:0;width:200px'><div id=a><div><div></div></div><div style='margin:5px 0 8px'></div><div id=b style='margin-top:56px;height:30px'></div></div></div>", 300.).0;
    let at = |p: &Page, s: &str| p.lay.pos(by_id(&p.dom, s)).unwrap()[1]; assert_eq!((at(&p, "a"), at(&p, "b")), (56., 56.));
    // tampoco cuentan los espacios que rodean a lo que va por libre; y lo de dentro de un botón va centrado
    let p = tw("<style>*{margin:0}button{padding:0;border:0}</style><div style='position:absolute;top:0;width:200px'><div id=a> <span style='position:fixed'>x</span> <div id=b style='margin-top:56px;height:30px'></div></div></div><button style='position:absolute;top:0;height:60px'><span id=c style='display:inline-block;width:9px;height:20px;vertical-align:top'></span></button>", 300.).0;
    assert_eq!((at(&p, "a"), at(&p, "b")), (56., 56.)); let c = at(&p, "c"); assert_eq!(c, 20.);
}
/// Cajas con su propia barra: lo que se ve, lo que se pulsa y lo que no se mueve con ellas.
#[test]
fn cajas_que_ruedan() {
    let rows = (0..20).map(|i| format!("<p id=p{i}>{i}</p>")).collect::<String>(); let css = "<style>*{margin:0}p{height:20px}#a{height:100px;width:100px;border:5px solid #00f;overflow:auto;background:#eee}</style>"; let id = |p: &Page, s: &str| by_id(&p.dom, s); let hit = |p: &Page, x: f32, y: f32| p.dom.attr(p.lay.hit(&p.sty.v, x, y, [0., 0.], 600.), a!("id")).text(); let y = |p: &Page, s: &str| p.lay.pos(by_id(&p.dom, s)).unwrap()[1];
    let mut p = tw(&format!("{css}<div id=a><b id=f style='position:absolute;top:300px;left:0;width:9px;height:9px;background:red'></b><i id=s style='display:block;position:sticky;top:0;height:10px;background:lime'></i>{rows}<b id=x style='position:fixed;left:200px;top:9px;width:9px;height:9px'></b></div>"), 300.).0; let (a, n) = (id(&p, "a"), [f32::NAN, 90.]); let b = p.lay.box_of(a).unwrap();
    assert_eq!((p.lay.h, p.lay.rolls[&b].full, p.lay.rolls[&b].size), (600., [100., 410.], [100., 100.])); assert!(p.roll(a, n) && !p.roll(a, n) && p.fresh); assert_eq!((y(&p, "p0"), y(&p, "p5"), y(&p, "s"), y(&p, "f"), y(&p, "x")), (-75., 25., -85., 300., 9.)); assert_eq!((hit(&p, 50., 30.), hit(&p, 50., 7.), hit(&p, 4., 304.), hit(&p, 204., 12.), hit(&p, 50., 130.)), ("p5".into(), "s".into(), "f".into(), "x".into(), String::new()));
    let mut c = Canvas::new(300, 400).unwrap(); paint_page(&mut p, &mut c, 0., 0., 0.); let at = |x: usize, y: usize| c.px[y * 300 + x] & 0xFF_FFFF; assert_eq!((at(50, 7), at(50, 2), at(4, 304), at(50, 112)), (0xFF00, 0xFF, 0xFF0000, 0xFFFFFF)); assert_ne!(at(100, 40), 0xEEEEEE, "la raya que dice por dónde va");
    let q = tw(&format!("{css}<div style='display:flex;flex-direction:column;max-height:150px;width:120px'><u style='height:30px'></u><div id=a>{rows}</div><u style='height:20px'></u></div>"), 300.).0; let b = q.lay.box_of(id(&q, "a")).unwrap(); assert_eq!((q.lay.b[b].h, q.lay.rolls[&b].size[1]), (100., 90.), "encoge para caber en el alto máximo");
    // sigue ahí al recolocar, no se pasa del final y a mano solo se mueve si la página deja
    p.layout_dirty = true; p.update(); assert_eq!(y(&p, "p5"), 25.); assert!(p.roll(a, [0., 1e9])); assert_eq!(y(&p, "p19"), 85.); assert_eq!(p.nudge(&[a], [0., 9.]), None); assert_eq!(p.nudge(&[a], [0., -9.]), Some(a)); p.dom.set_attr(a, a!("style"), b"overflow:hidden"); p.style_dirty = true; p.update(); assert_eq!(y(&p, "p19"), 94.); assert_eq!(p.nudge(&[a], [0., -9.]), None); assert!(p.roll(a, [0., 0.])); p.dom.set_attr(a, a!("style"), b"overflow:visible"); p.style_dirty = true; p.update(); assert!(!p.roll(a, n)); assert_eq!(p.lay.h, 600.);
    // en `body` y `html` manda la ventana, salvo que los dos quieran lo suyo
    let tall = "<p style='height:2000px;width:900px'></p>"; for (css, h, w, own) in [("body{overflow-y:auto}", 2000., 900., false), ("html{overflow-y:scroll}", 2000., 900., false), ("body{overflow-x:hidden}", 2000., 300., false), ("html,body{height:100%;overflow-x:hidden}", 600., 300., true), ("html,body{height:100%}body{overflow:hidden}", 600., 300., false)] { let p = tw(&format!("<style>*{{margin:0}}{css}</style>{tall}"), 300.).0; assert_eq!((p.lay.h, p.lay.w, !p.lay.rolls.is_empty()), (h, w, own), "{css}"); }
}
/// Giros, tamaños y transparencias de un grupo entero.
#[test]
fn transformaciones() {
    let px = |css: &str, h: &str, l: &[(usize, usize)]| { let mut k = tw(&format!("<style>*{{margin:0}}{css}</style>{h}"), 300.); let mut c = Canvas::new(300, 200).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., 0.); l.iter().map(|&(x, y)| c.px[y * 300 + x] & 0xFF_FFFF).collect::<Vec<_>>() }; let (r, w) = (0xFF0000, 0xFFFFFF);
    let bar = "#a{position:absolute;left:50px;top:80px;width:100px;height:20px;background:red}"; assert_eq!(px(&format!("{bar}#a{{transform:rotate(90deg)}}"), "<div id=a></div>", &[(100, 50), (100, 130), (60, 90), (140, 90)]), [r, r, w, w]);
    assert_eq!(px(&format!("{bar}#a{{transform-origin:0 0;transform:scale(2,.5)}}"), "<div id=a></div>", &[(240, 85), (60, 95)]), [r, w]); assert_eq!(px(&format!("{bar}#a{{transform:matrix(1,0,0,1,30,40)}}"), "<div id=a></div>", &[(60, 90), (100, 130), (175, 135)]), [w, r, r]); assert_eq!(px(&format!("{bar}#a{{translate:10px 40px;scale:.5}}"), "<div id=a></div>", &[(110, 130), (90, 130), (75, 130), (150, 130)]), [r, r, w, w]); assert_eq!(px(&format!("{bar}#a{{transform:scale(0)}}"), "<div id=a></div>", &[(100, 90)]), [w]);
    // se pulsa donde se ve, y lo que cuelga de ello gira con él
    let k = tw(&format!("<style>*{{margin:0}}{bar}#a{{transform:rotate(90deg)}}#b{{position:absolute;left:0;top:0;width:10px;height:20px}}</style><div id=a><i id=b></i></div>"), 300.); let hit = |x: f32, y: f32| k.0.dom.attr(k.0.lay.hit(&k.0.sty.v, x, y, [0., 0.], 600.), a!("id")).text(); assert_eq!((hit(100., 45.), hit(100., 130.), hit(60., 90.)), ("b".into(), "a".into(), String::new())); let [x, y, bw, bh] = k.bx("b"); assert!((x - 90.).abs() < 0.1 && (y - 40.).abs() < 0.1 && (bw - 20.).abs() < 0.1 && (bh - 10.).abs() < 0.1, "{x} {y} {bw} {bh}");
    // el círculo de «cargando»: borde redondo con un lado de otro color, y otros sin ninguno
    let ring = |c: &str| px(&format!("#a{{box-sizing:border-box;width:100px;height:100px;border-radius:50%;border:10px solid {c}}}"), "<div id=a></div>", &[(50, 4), (95, 50), (50, 95), (4, 50), (3, 3), (50, 50), (22, 15), (15, 22)]); assert_eq!(ring("#00f;border-top-color:red"), [r, 0xFF, 0xFF, 0xFF, w, w, r, 0xFF]); assert_eq!(ring("transparent;border-left-color:red"), [w, w, w, r, w, w, w, r]);
    // el grupo se transparenta entero: lo de dentro no deja ver lo que tapa
    let g = "#g{opacity:.5;width:100px;height:100px;background:#00f}#h{width:50px;height:50px;background:red}"; let v = px(g, "<div id=g><div id=h></div></div>", &[(25, 25), (75, 75), (150, 50)]); let close = |a: u32, b: u32| (0..3).all(|i| ((a >> (i * 8) & 255) as i32 - (b >> (i * 8) & 255) as i32).abs() <= 2); assert!(close(v[0], 0xFF7F7F) && close(v[1], 0x7F7FFF) && v[2] == w, "{v:x?}"); assert_eq!(px("#a{opacity:0;height:50px;background:red}", "<div id=a></div>", &[(9, 9)]), [w]);
    // el truco de centrar una ventana: medio ancho hacia la derecha y medio propio hacia la izquierda
    let k = tw("<style>*{margin:0}#a{position:fixed;left:50%;top:50%;width:100px;height:50px;transform:translate(-50%,-50%)}</style><div id=a></div>", 300.); assert_eq!(k.bx("a"), [100., 275., 100., 50.]);
    // números imposibles o anidados sin fin no rompen nada
    for t in ["rotate(1e39deg)", "scale(1e30)", "matrix(0,0,0,0,0,0)", "translate(1e20px,-1e20px)", "scale(-1,1)", "skew(90deg)", "rotate(", "nada(3)", "scale(nan)", "matrix(1,2)"] { px(&format!("{bar}#a{{transform:{t}}}"), "<div id=a>hola</div>", &[(9, 9)]); }
    let deep = "<div style='transform:rotate(3deg);opacity:.9;width:200px;height:90px;background:#0f03'>".repeat(400); let t0 = Instant::now(); px("", &deep, &[(9, 9)]); assert!(t0.elapsed().as_secs() < 20, "{:?}", t0.elapsed());
}
#[test]
fn degradados() {
    // cómo queda un punto de una caja de 100 × 100 con ese fondo; el margen de 2 es por el redondeo
    let look = |css: &str, l: &[(usize, usize, u32)]| {
        let mut k = tw(&format!("<style>body{{margin:0}}#a{{width:100px;height:100px;{css}}}</style><div id=a></div>"), 100.); let mut c = Canvas::new(100, 100).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., 0.);
        for &(x, y, want) in l { let got = c.px[y * 100 + x] & 0xFF_FFFF; assert!((0..3).all(|i| ((got >> (i * 8) & 255) as i32 - (want >> (i * 8) & 255) as i32).abs() <= 3), "{css} en {x},{y}: {got:06x}, y no {want:06x}"); }
    };
    // recortado fuera del lienzo: no se pinta nada, y sobre todo no falla
    for s in ["", ";-webkit-background-clip:text;color:transparent", ";border-radius:9px"] { for at in ["left:250px;top:90px", "left:9px;top:250px", "left:-90px;top:-90px"] { let mut k = tw(&format!("<style>body{{margin:0}}p{{position:absolute;{at};width:50px;overflow:hidden}}b{{display:block;height:200px;background:linear-gradient(9deg,red,blue){s}}}</style><p><b>hola</b></p>"), 100.); paint_page(&mut k.0, &mut Canvas::new(100, 100).unwrap(), 0., 0., 0.); } }
    look("background:linear-gradient(red,blue)", &[(5, 0, 0xFE0001), (90, 50, 0x7E0081), (50, 99, 0x0100FE)]); look("background:linear-gradient(to right,red,blue)", &[(0, 5, 0xFE0001), (99, 90, 0x0100FE)]); look("background:-webkit-linear-gradient(left,red,blue)", &[(0, 5, 0xFE0001), (99, 90, 0x0100FE)]);
    look("background-image:linear-gradient(90deg,red 0 25%,lime 25% 50%,blue 50%)", &[(20, 5, 0xFF0000), (30, 5, 0x00FF00), (55, 5, 0x0000FF), (99, 5, 0x0000FF)]); look("background:linear-gradient(to top left,red,blue)", &[(99, 99, 0xFE0001), (0, 0, 0x0100FE), (99, 0, 0x7F007F), (0, 99, 0x7F007F)]);
    look("height:50px;background:linear-gradient(to bottom right,red,blue)", &[(99, 0, 0x7F007F), (0, 49, 0x7F007F)]); look("background:linear-gradient(45deg in oklch,red,blue)", &[(0, 99, 0xFE0001), (99, 0, 0x0100FE)]); look("background:linear-gradient(red,20%,blue)", &[(0, 20, 0x7F007F)]);
    look("background:linear-gradient(red,transparent),linear-gradient(blue,blue)", &[(0, 0, 0xFE0001), (0, 50, 0x7F007F), (0, 99, 0x0100FE)]); look("background:linear-gradient(transparent,#0000) lime", &[(50, 50, 0x00FF00)]); look("color:red;background:linear-gradient(currentcolor,currentcolor)", &[(50, 50, 0xFF0000)]);
    look("background:repeating-linear-gradient(90deg,red 0 10px,blue 10px 20px)", &[(5, 5, 0xFF0000), (15, 5, 0x0000FF), (45, 5, 0xFF0000), (95, 5, 0x0000FF)]); look("background:linear-gradient(red,red) 100% 0/20px 10px no-repeat,#fff", &[(85, 5, 0xFF0000), (75, 5, 0xFFFFFF), (85, 15, 0xFFFFFF)]);
    look("background:radial-gradient(circle,red,blue)", &[(50, 50, 0xFB0004), (0, 0, 0x0100FE), (0, 50, 0x4B00B4)]); look("background:radial-gradient(closest-side,red 50%,blue 50%)", &[(50, 30, 0xFF0000), (50, 10, 0x0000FF), (0, 0, 0x0000FF)]); look("background:radial-gradient(20px at 0 0,red 99%,blue)", &[(5, 5, 0xFF0000), (30, 0, 0x0000FF)]);
    look("background:conic-gradient(red 0 25%,lime 0 50%,blue 0 75%,#fff 0)", &[(75, 25, 0xFF0000), (75, 75, 0x00FF00), (25, 75, 0x0000FF), (25, 25, 0xFFFFFF)]); look("background:conic-gradient(from 90deg,red 90deg,blue 0)", &[(75, 75, 0xFF0000), (75, 25, 0x0000FF)]); look("background:repeating-conic-gradient(red 0 25%,blue 0 50%)", &[(75, 25, 0xFF0000), (75, 75, 0x0000FF), (25, 75, 0xFF0000)]);
    look("background:linear-gradient(red,red);border-radius:50%", &[(0, 0, 0xFFFFFF), (50, 50, 0xFF0000), (99, 99, 0xFFFFFF), (14, 14, 0xFFB4B4)]); look("background:linear-gradient(red,red);background:none", &[(50, 50, 0xFFFFFF)]); look("background:linear-gradient(red,red);background:lime", &[(50, 50, 0x00FF00)]);
    // el del cuerpo llena toda la ventana, y las letras que lo dejan ver salen de sus colores
    look("}html{height:100%}body{background:linear-gradient(red,red)", &[(50, 50, 0xFF0000), (99, 99, 0xFF0000)]); let mut k = tw("<style>body{margin:0;font:bold 60px Arial}b{background:linear-gradient(90deg,red,red 40px,blue 40px);-webkit-background-clip:text;color:transparent}</style><b>HHH</b>", 200.);
    let mut c = Canvas::new(200, 80).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., 0.); let has = |x: std::ops::Range<usize>, k: u32| x.clone().any(|x| (0..80).any(|y| c.px[y * 200 + x] & 0xFF_FFFF == k)); assert!(has(0..40, 0xFF0000) && !has(0..40, 0x0000FF) && has(45..120, 0x0000FF) && has(0..40, 0xFFFFFF) && !has(150..200, 0x0000FF));
    // nada de lo que se escriba mal o a lo grande puede romperlo
    for g in ["linear-gradient(", "linear-gradient()", "linear-gradient(,)", "linear-gradient(red)", "linear-gradient(1e39deg,red,blue)", "radial-gradient(0 0,red,blue)", "radial-gradient(circle at -1e30px 1e30px,red 1e30px,blue)", "conic-gradient(from,red)", "repeating-linear-gradient(red 0,blue 0)", "repeating-radial-gradient(red,blue 1e-30px)", "linear-gradient(red 5px,10%,20%,blue)", "linear-gradient(to,red -1e38%,blue 1e38%)", "gradient(red)", "-webkit-gradient(linear,0 0,0 100%,from(red),to(blue))"] {
        let mut k = tw(&format!("<style>p{{height:50px;background:{g}}}i{{background:{g};background-size:.1px 1e9px}}</style><p></p><i>x</i>"), 100.); paint_page(&mut k.0, &mut Canvas::new(100, 100).unwrap(), 0., 0., 0.);
    }
}
#[test]
fn pintado() {
    for s in [1., 1.1, 1.25, 1.5, 1.75, 2.3] {
        let mut p = Page::new("https://a.com/", b"<div style='background:#0b57d0;border:1px solid red;border-radius:9.3px;padding:7px;width:101.7px'>a<ul><li>b<ol><li>c</ol></ul><input value=x style='border-radius:50%'><input type=checkbox checked></div>".to_vec(), env(800., s)); p.update();
        let mut c = Canvas::new(400, 300).unwrap(); paint_page(&mut p, &mut c, 0., 0., 0.); paint_page(&mut p, &mut c, 0., 13.4, 7.); assert!(c.px.iter().filter(|&&v| v & 0xFF_FFFF == 0x0B_57D0).count() > 1000);
    }
}
#[test]
fn filtros() {
    assert!(url_match("||ads.com^", "https://x.ads.com/a")); assert!(!url_match("||ads.com^", "https://myads.com/a")); assert!(!url_match("||ads.com^", "https://a.com/?u=ads.com/")); assert!(url_match("/banner/*/img^", "http://e.com/banner/foo/img?x")); assert!(url_match("|https://a.*.js|", "https://a.com/x.js")); assert!(!url_match("|https://a.*.js|", "https://a.com/x.js?1"));
    let j = json(br#"{"a":[1,-2.5,"\u00f1\n"],"b":{"c":true},"d":null}"#).unwrap(); assert_eq!(j.get("a").arr()[2].str(), "ñ\n"); for bad in ["{", "[1,", "{\"a\"}", "[1 2]", &"[".repeat(500)] { assert!(json(bad.as_bytes()).is_none()); }
}
#[test]
fn extensiones() {
    let d = dir("ext").join("extensiones"); let e = d.join("una"); std::fs::create_dir_all(&e).unwrap();
    std::fs::write(e.join("manifest.json"), r#"{"name":"Una","version":"1","declarative_net_request":{"rule_resources":[{"path":"r.json"},{"path":"../fuera.json"}]},"content_scripts":[{"matches":["https://*.x.com/*"],"css":["c.css"]}]}"#).unwrap(); std::fs::write(e.join("c.css"), "p{color:red}").unwrap();
    std::fs::write(e.join("r.json"), r#"[{"action":{"type":"block"},"condition":{"requestDomains":["ads.com"],"domainType":"thirdParty"}},{"action":{"type":"allow"},"priority":2,"condition":{"urlFilter":"||ads.com/ok/"}},{"action":{"type":"block"},"condition":{"urlFilter":"/pixel.","resourceTypes":["image"]}}]"#).unwrap();
    let mut x = Exts::load(&d); assert!(!x.list[0].on && x.list[0].nrules == 0 && x.page_css("https://www.x.com/1", true).is_empty(), "una extensión nueva no hace nada hasta encenderla"); x.toggle("una"); let b = |x: &Exts, u: &str, k| x.blocked(u, &parse(u.as_bytes()).unwrap(), "www.x.com", k); assert_eq!((x.list.len(), x.list[0].nrules), (1, 3));
    assert!(b(&x, "https://i.ads.com/a.png", Kind::Img)); assert!(!b(&x, "https://i.ads.com/ok/a.png", Kind::Img)); assert!(b(&x, "https://z.com/pixel.gif", Kind::Img)); assert!(!b(&x, "https://z.com/pixel.css", Kind::Css)); assert!(!x.page_css("https://www.x.com/1", true).is_empty()); assert!(x.page_css("https://www.x.com/1", false).is_empty()); assert!(x.page_css("https://otra.com/", true).is_empty());
    x.toggle("una"); assert!(!x.list[0].on); assert!(!b(&x, "https://i.ads.com/a.png", Kind::Img)); x.toggle("una"); assert!(x.list[0].on);
    std::fs::write(e.join("c.css"), "p{color:blue; }").unwrap(); let y = Exts::load(&d); assert!(!y.list[0].on && y.list[0].changed, "si alguien cambia sus archivos, se apaga"); x.toggle("una"); x.toggle("una"); assert!(Exts::load(&d).list[0].on);
}
const LIST: &str = "[Adblock Plus 2.0]\n! Version: 202601010000\n||malo.com^\n||terceros.net^$third-party\n||solojs.com^$script\n||popup.com^$popup\n/banner/*/img^$image\n-ad-300x250.\n||cdn.com/ads/$domain=diario.es|~foro.diario.es\n@@||malo.com/bueno/$image\n@@||libre.es^$document\n@@||sinocultar.es^$elemhide\n@@||medio.es^$generichide\n##.anuncio\n###publi\n##div[data-ad]\n##.a > .b\n~casa.es##.menoscasa\ndiario.es##.propio\ndiario.es,otro.es#@#.anuncio\n~foro.diario.es,diario.es##.nof\ndiario.es#?#div:-abp-has(x)\ndiario.es##+js(x)\n##.ad:has(.x)\n##a[href^=\"//pub.com/\"]\n##a[href*=\"clic\"]\n##.x[style=\"a: b\"]\n##.y > [data-q] + .z\n##.y:not(.w)\n##.noesta[href^=\"//\"]\n";
#[test]
fn bloqueador() {
    let d = dir("adb"); std::fs::write(d.join("listas/easylist.txt"), LIST).unwrap(); std::fs::write(d.join("listas/easylist-es.txt"), "[Adblock Plus 2.0]\nes.es##.solo2\n").unwrap(); let mut x = Adblock::load(&d.join("listas"), &d.join("datos"));
    let b = |x: &Adblock, u: &str, p: &str, k| x.blocked(u, &parse(u.as_bytes()).unwrap(), p, k); use Kind::*;
    assert!(b(&x, "https://malo.com/x.png", "a.com", Img)); assert!(b(&x, "https://w.malo.com/x.css", "malo.com", Css)); assert!(!b(&x, "https://nomalo.com/", "a.com", Img)); assert!(!b(&x, "https://malo.com/bueno/1.png", "a.com", Img)); assert!(b(&x, "https://malo.com/bueno/1.css", "a.com", Css));
    assert!(b(&x, "https://t.terceros.net/1", "a.com", Frame)); assert!(!b(&x, "https://t.terceros.net/1", "www.terceros.net", Frame)); assert!(!b(&x, "https://solojs.com/a.png", "a.com", Img)); assert!(!b(&x, "https://popup.com/a.png", "a.com", Img));
    assert!(b(&x, "https://q.com/banner/7/img?x", "a.com", Img)); assert!(!b(&x, "https://q.com/banner/7/img?x", "a.com", Css)); assert!(b(&x, "https://q.com/x-ad-300x250.gif", "a.com", Img)); assert!(b(&x, "https://cdn.com/ads/1.png", "www.diario.es", Img)); assert!(!b(&x, "https://cdn.com/ads/1.png", "foro.diario.es", Img)); assert!(!b(&x, "https://cdn.com/ads/1.png", "a.com", Img)); assert!(!b(&x, "data:image/png,x", "a.com", Img));
    assert!(x.active("https://a.com/", "a.com")); assert!(!x.active("https://libre.es/x", "libre.es")); assert!(!x.active("about:inicio", ""));
    let show = |x: &Adblock, u: &str| { let mut p = Page::new(u, b"<i id=1 class=anuncio></i><i id=publi></i><div id=3 data-ad></div><p class=a><i id=4 class=b></i></p><i id=5 class=propio></i><i id=6 class=nof></i><i id=7 class=menoscasa></i><i id=8 class=publi></i>".to_vec(), env(800., 1.)); let mut h = x.hide(&x.rules(u), &net::host(u), &p.dom); h.names.sort(); p.hide = h.names; p.injected = h.css; p.update(); ["1", "publi", "3", "4", "5", "6", "7", "8"].iter().map(|i| if p.lay.pos(by_id(&p.dom, i)).is_some() { '1' } else { '0' }).collect::<String>() };
    assert_eq!(show(&x, "https://a.com/"), "00001101"); assert_eq!(show(&x, "https://www.diario.es/"), "10000001"); assert_eq!(show(&x, "https://foro.diario.es/"), "10000101"); assert_eq!(show(&x, "https://casa.es/"), "00001111"); assert_eq!(show(&x, "https://sinocultar.es/"), "11111111"); assert_eq!(show(&x, "https://medio.es/"), "11111111");
    // sin la carpeta valen las que lleva dentro el programa, y se leen igual
    let y = Adblock::open(&d.join("nada"), &d.join("datos"), [LIST.as_bytes(), b"[Adblock Plus 2.0]\nes.es##.solo2\n"]); assert_eq!(y.total, x.total); for u in ["https://a.com/", "https://www.diario.es/", "https://casa.es/", "https://medio.es/"] { assert_eq!(show(&y, u), show(&x, u)); }
    let css = |h: &str| x.hide(&x.rules("https://a.com/"), "a.com", &Page::new("https://a.com/", h.as_bytes().to_vec(), env(800., 1.)).dom).css.text(); let fixed = "div[data-ad]{display:none!important}\na[href*=\"clic\"]{display:none!important}\n";
    assert_eq!(css("<p>"), fixed); for (h, sel) in [("<a href=//pub.com/1>", "a[href^=\"//pub.com/\"]"), ("<a class='q x' style='a: b'>", ".x[style=\"a: b\"]"), ("<i class=y></i><i class=z>", ".y > [data-q] + .z"), ("<i class=y>", ".y:not(.w)"), ("<i class=a></i><i class=b>", ".a > .b")] { assert!(css(h).contains(&format!("{sel}{{")), "{sel}"); }
    assert!(!css("<a href=//pub.org/1 class=x>").contains("pub.com")); assert!(!css("<a href=//pub.org/1 class=x>").contains(".x["));
    x.toggle("www.a.com", false); assert!(x.is_off("m.a.com") && !d.join("datos/bloqueador.txt").exists() && !Adblock::load(&d.join("listas"), &d.join("datos")).is_off("a.com")); x.toggle("a.com", false); x.toggle("www.a.com", true); assert!(x.is_off("m.a.com")); assert!(!x.active("https://a.com/", "a.com")); assert!(Adblock::load(&d.join("listas"), &d.join("datos")).is_off("a.com")); x.toggle("a.com", true); assert!(!x.is_off("a.com"));
    assert!(!x.save(0, b"<html>error</html>")); assert!(!x.save(0, b"[Adblock Plus 2.0]\n")); assert!(x.save(0, format!("{LIST}||nuevo.com^\n").as_bytes())); assert!(b(&Adblock::load(&d.join("listas"), &d.join("datos")), "https://nuevo.com/1", "a.com", Img));
}
/// Las listas de verdad se leen enteras y no bloquean webs normales.
#[test]
fn listas_reales() {
    let l = PathBuf::from("../listas"); if !l.exists() { return; } let x = Adblock::load(&l, &dir("real")); assert!(x.total > 60_000, "{}", x.total); assert_eq!(x.versions.len(), 2);
    let b = |u: &str, p: &str, k| x.blocked(u, &parse(u.as_bytes()).unwrap(), p, k); assert!(b("https://ad.doubleclick.net/a.gif", "elmundo.es", Kind::Img)); assert!(b("https://pips.taboola.com/x.png", "a.com", Kind::Img)); assert!(b("https://tpc.googlesyndication.com/simgad/1", "a.com", Kind::Img));
    for u in ["https://upload.wikimedia.org/wikipedia/commons/a.jpg", "https://github.githubassets.com/assets/light.css", "https://www.python.org/static/style.css", "https://ichef.bbci.co.uk/news/1.jpg", "https://e00-elmundo.uecdn.es/assets/1.jpg"] { assert!(!b(u, "a.com", Kind::Img) && !b(u, "a.com", Kind::Css), "{u}"); }
}

// ---------- la aplicación, sin ventana ----------
fn wait(a: &mut App) { let t = Instant::now(); while a.net.inflight > 0 && t.elapsed().as_secs() < 5 { if let Ok(r) = a.net.rx.recv_timeout(std::time::Duration::from_millis(50)) { let _ = &r; a.net.inflight -= 1; a.test_response(r); } } a.ensure(); }
fn page(a: &App) -> &Page { a.tabs[a.cur].page.as_ref().unwrap() }
pub fn url_of(p: &std::path::Path) -> String { format!("file:///{}", p.to_string_lossy().replace('\\', "/").trim_start_matches('/')) }
#[test]
fn navegacion_y_formularios() {
    let d = dir("app"); std::fs::write(d.join("uno.html"), "<title>Uno</title><link rel=stylesheet href=e.css><style>body{margin:0}a,input,select,summary,label{display:block;height:20px}</style><a id=l href='dos.html#fin'>x</a><a id=n target=_blank href=dos.html>x</a><a id=i href='about:extensiones'>x</a><form id=f action='http://127.0.0.1:9/s?viejo'><input id=t name=t value='a b'><input id=c type=checkbox name=c><input id=r1 type=radio name=r value=1 checked><input id=r2 type=radio name=r value=2><label id=lab for=c>c</label><select id=s name=s><option value=x>X<option value=y>Y</select><input type=password name=p id=p><button id=go name=b value=v>Ir</button></form><details id=d><summary id=su>s</summary><p id=dentro>dentro</p></details>").unwrap();
    std::fs::write(d.join("dos.html"), "<title>Dos</title><p style='height:3000px'>x<p id=fin>fin<p style='height:3000px'>").unwrap(); std::fs::write(d.join("e.css"), "@import 'i.css';#l{color:#010203}").unwrap(); std::fs::write(d.join("i.css"), "#n{color:#040506}").unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.open(&url_of(&d.join("uno.html")), true); wait(&mut a); assert_eq!(page(&a).title, "Uno"); let at = |a: &App, i: &str| { let p = page(a); let [x, y, ..] = p.lay.pos(by_id(&p.dom, i)).unwrap(); (x as i32 + 3, (y - a.tabs[a.cur].sy) as i32 + 5) };
    let col = |a: &App, i: &str| { let p = page(a); p.sty.v[p.sty.of[by_id(&p.dom, i) as usize][0] as usize].i.color }; assert_eq!((col(&a, "l"), col(&a, "n")), (0xFF01_0203, 0xFF04_0506));   // hoja externa e @import
    let click = |a: &mut App, i: &str| { let (x, y) = at(a, i); a.click(x, y, 0, Mods::default()); a.ensure(); };
    // casillas, opciones, desplegable, detalles y escritura
    click(&mut a, "c"); let ck = |a: &App, i: &str| page(a).ctls[&by_id(&page(a).dom, i)].checked; assert!(ck(&a, "c")); click(&mut a, "lab"); assert!(!ck(&a, "c")); click(&mut a, "c"); click(&mut a, "r2"); assert!(ck(&a, "r2") && !ck(&a, "r1"));
    a.cmds.clear(); click(&mut a, "s"); assert!(a.cmds.iter().any(|c| matches!(c, Cmd::Menu { items, .. } if items.len() == 2 && items[1].text == "Y"))); a.menu_pick(1);
    assert!(page(&a).lay.pos(by_id(&page(&a).dom, "dentro")).is_none()); click(&mut a, "su"); assert!(page(&a).lay.pos(by_id(&page(&a).dom, "dentro")).is_some()); click(&mut a, "su"); assert!(page(&a).lay.pos(by_id(&page(&a).dom, "dentro")).is_none());
    a.cmds.clear(); click(&mut a, "t"); assert!(a.cmds.iter().any(|c| matches!(c, Cmd::Edit(Some(e)) if e.text == "a b" && !e.password))); a.edit_text("ñ&1".into()); a.end_edit(); click(&mut a, "p"); a.edit_text("z".into());
    // una web no abre páginas internas; los enlaces en pestaña nueva sí funcionan
    let n = a.tabs.len(); click(&mut a, "i"); assert_eq!((a.tabs.len(), &page(&a).title[..]), (n, "Uno")); click(&mut a, "n"); wait(&mut a); assert_eq!((a.tabs.len(), a.cur, &page(&a).title[..]), (2, 1, "Dos")); a.close(1); wait(&mut a); assert_eq!((a.tabs.len(), &page(&a).title[..]), (1, "Uno")); assert_eq!(page(&a).ctls[&by_id(&page(&a).dom, "t")].value, "ñ&1");
    // enlace con ancla, atrás y adelante
    click(&mut a, "l"); wait(&mut a); assert_eq!(page(&a).title, "Dos"); assert!(a.tabs[0].sy > 2900., "{}", a.tabs[0].sy); a.scroll_to(100.); assert!(a.shortcut(Key::Left, Mods { alt: true, ..Default::default() })); wait(&mut a); assert_eq!(page(&a).title, "Uno"); a.hist_go(false); wait(&mut a); assert_eq!((&page(&a).title[..], a.tabs[0].sy), ("Dos", 100.)); a.hist_go(true); wait(&mut a);
    // envío del formulario
    click(&mut a, "c"); click(&mut a, "t"); a.edit_text("ñ&1".into()); click(&mut a, "go"); assert_eq!(a.tabs[0].url, "http://127.0.0.1:9/s?t=%C3%B1%261&c=on&r=1&s=x&p=&b=v");
}
#[test]
fn pestanas_y_zoom() {
    let d = dir("tabs"); let mut a = App::new(&d, false); a.set_size(800, 600); a.open("about:inicio", true); let c = Mods { ctrl: true, ..Default::default() }; for _ in 0..4 { assert!(a.shortcut(Key::Char('T'), c)); } assert_eq!((a.tabs.len(), a.cur), (5, 4));
    a.shortcut(Key::Char('2'), c); assert_eq!(a.cur, 1); a.shortcut(Key::Tab, c); assert_eq!(a.cur, 2); assert!(a.tabs[0].page.as_ref().unwrap().style_dirty); a.close(0); assert_eq!((a.tabs.len(), a.cur), (4, 1)); a.close(3); a.select(2); a.close(2); assert_eq!((a.tabs.len(), a.cur), (2, 1));
    a.shortcut(Key::Plus, c); a.ensure(); assert!((page(&a).env.s - 1.1).abs() < 0.01); a.shortcut(Key::Char('0'), c); a.ensure(); assert_eq!(page(&a).env.s, 1.); a.close(0); a.cmds.clear(); a.close(0); assert!(a.cmds.iter().any(|c| matches!(c, Cmd::Quit)));
    a.go("about:bloqueador"); a.ensure(); assert_eq!(page(&a).title, "Bloqueador de anuncios"); a.go("hola qué tal"); assert_eq!(a.tabs[0].url, "https://html.duckduckgo.com/html/?q=hola+qu%C3%A9+tal"); a.go("ejemplo.com"); assert_eq!(a.tabs[0].url, "https://ejemplo.com/"); a.go("localhost:8080/x"); assert_eq!(a.tabs[0].url, "http://localhost:8080/x");
    let mut n = 0; a.paint_view(&mut |_, _, h| n += h); assert_eq!(n, 600); assert!(a.paint_chrome().is_some());
}
/// Un lienzo en 3D al que la página cambia el tamaño en cada imagen no se puede ver en blanco nunca.
#[test]
fn lienzo_que_cambia() {
    let d = dir("lienzo_cambia"); std::fs::write(d.join("a.html"), "<body style='margin:0;background:#fff'><canvas id=c style='display:block;width:400px;height:300px'></canvas><script>const c = document.getElementById('c'), g = c.getContext('webgl', { antialias: false, alpha: false }); let n = 0; (function f() { c.width = 200; c.height = 150; g.clearColor(0, 1, 0, 1); g.clear(16384); document.title = 'n' + ++n; requestAnimationFrame(f); })()</script>").unwrap();
    let mut a = App::new(&d, false); a.set_size(400, 300); a.open(&url_of(&d.join("a.html")), true); until(&mut a, "empieza", |a| page(a).title.len() > 1);
    let (mut seen, mut last) = (0, String::new()); let t = Instant::now(); while seen < 12 { assert!(t.elapsed().as_secs() < 10, "se para en {seen}"); a.run(); if page(&a).title == last { continue; } last = page(&a).title.clone(); let mut px = vec![]; a.paint_view(&mut |c, y, h| if (y..y + h).contains(&100) { px = c.px[((100 - y) * c.w) as usize..][..390].to_vec(); }); assert!(px.iter().all(|p| p & 0xFF_FFFF == 0xFF00), "imagen {last}: {:06x}", px[0] & 0xFF_FFFF); seen += 1; }
}
/// Deja andar a la aplicación (red, relojes y scripts) hasta que se cumpla algo.
pub fn until(a: &mut App, what: &str, f: impl Fn(&App) -> bool) {
    let t = Instant::now(); while a.tabs[a.cur].page.is_none() || !f(a) { if let Ok(r) = a.net.rx.recv_timeout(std::time::Duration::from_millis(2)) { a.net.inflight -= 1; a.test_response(r); } a.run(); assert!(t.elapsed().as_secs() < 10, "{what}: dirección {}, {:?}", a.tabs[a.cur].url, a.tabs[a.cur].page.as_ref().map(|p| (&p.title, p.js.as_ref().map(|v| &v.log)))); } a.ensure();
}
fn at(a: &App, i: &str) -> (i32, i32) { let p = page(a); let [x, y, ..] = p.lay.pos(by_id(&p.dom, i)).unwrap_or_else(|| panic!("#{i} no se ve")); (x as i32 + 3, (y - a.tabs[a.cur].sy) as i32 + 5) }
/// Las pestañas de detrás sueltan su página pasado un rato y vuelven como estaban, salvo las que perderían algo.
#[test]
fn pestanas_dormidas() {
    let d = dir("dormir"); std::fs::write(d.join("larga.html"), "<title>Larga</title><style>body{margin:0}</style><p id=p></p><input id=t><input id=c type=checkbox><div style='height:5000px'></div><script>const n = +(sessionStorage.n || 0) + 1; sessionStorage.n = n; p.textContent = 'vez ' + n; setInterval(() => {}, 5); document.title += n</script>").unwrap(); std::fs::write(d.join("otra.html"), "<title>Otra</title>").unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.nap = std::time::Duration::from_millis(40); let wait = |a: &mut App, ms: u64| { let t = Instant::now(); while t.elapsed().as_millis() < ms as u128 { a.run(); std::thread::sleep(std::time::Duration::from_millis(3)); } }; let title = |t: &'static str| move |a: &App| page(a).title == t;
    a.open(&url_of(&d.join("larga.html")), true); until(&mut a, "carga", title("Larga1")); a.scroll_to(1500.); wait(&mut a, 80); assert!(!a.tabs[0].nap, "la de delante no se duerme");
    // Se duerme sin perder su nombre, y vuelve al mismo sitio y con lo que guardó.
    a.open(&url_of(&d.join("otra.html")), true); until(&mut a, "otra", title("Otra")); assert!(a.tabs[0].page.is_some(), "todavía no"); assert!(a.run().is_some_and(|d| d.as_millis() <= 40)); wait(&mut a, 80); assert!(a.tabs[0].nap && a.tabs[0].page.is_none()); assert!(a.paint_chrome().is_some() || cfg!(not(windows)));
    a.select(0); until(&mut a, "despierta", |a| page(a).title.starts_with("Larga")); assert_eq!((page(&a).title.as_str(), a.tabs[0].sy, a.tabs[0].nap), ("Larga1", 1500., false));
    // Con algo escrito o marcado a mano, no; si se deja como estaba, sí.
    a.scroll_to(0.); let (x, y) = at(&a, "t"); a.click(x, y, 0, Mods::default()); a.edit_text("hola".into()); a.select(1); wait(&mut a, 90); assert!(!a.tabs[0].nap, "se perdería lo escrito"); a.select(0); let (x, y) = at(&a, "t"); a.click(x, y, 0, Mods::default()); a.edit_text(String::new()); let (x, y) = at(&a, "c"); a.click(x, y, 0, Mods::default()); a.select(1); wait(&mut a, 90); assert!(!a.tabs[0].nap, "se perdería la casilla");
    a.select(0); let (x, y) = at(&a, "c"); a.click(x, y, 0, Mods::default()); a.select(1); wait(&mut a, 90); assert!(a.tabs[0].nap);
    // Cerrar la de delante despierta a la que queda.
    a.close(1); until(&mut a, "vuelve", |a| page(a).title.starts_with("Larga")); assert!(!a.tabs[0].nap);
}
/// Lo que guarda un sitio sigue ahí al volver a cargarlo o despertarlo, y otro sitio no lo ve.
#[test]
fn guardado_por_sitio() {
    let page_ = |_: &str| answer("Content-Type: text/html\r\n", "<title></title><script>for (const s of [localStorage, sessionStorage]) { s.n = +(s.n || 0) + 1; document.title += s.n } document.cookie = 'k=' + localStorage.n; document.title += document.cookie</script>"); let ((p1, _), (p2, _)) = (server(page_), server(page_));
    let d = dir("guardado"); let mut a = App::new(&d, true); a.nap = std::time::Duration::ZERO; let title = |t: &'static str| move |a: &App| page(a).title == t; a.open(&format!("http://localhost:{p1}/a"), true); until(&mut a, "primera", title("11k=1")); a.reload(); until(&mut a, "segunda", title("22k=2"));
    a.open(&format!("http://localhost:{p2}/a"), true); until(&mut a, "otro sitio", title("11k=1")); a.run(); assert!(a.tabs[0].nap); a.select(0); until(&mut a, "despierta", title("33k=3"));
}
#[test]
fn aplicacion_con_scripts() {
    let d = dir("appjs"); std::fs::write(d.join("dos.html"), "<title>Dos</title><script>document.title += history.length</script>").unwrap(); std::fs::write(d.join("fuera.js"), "var F = 'f';").unwrap();
    std::fs::write(d.join("uno.html"), r#"<title>Uno</title><style>body{margin:0}a,input,button,p{display:block;height:20px;margin:0}</style><a id=no href=dos.html>x</a><button id=b>x</button><form id=f action=dos.html><input id=t name=t></form><a id=h href='#p'>x</a><a id=si href=dos.html>x</a><p id=p>x</p><div style='height:3000px'></div><script src=fuera.js></script>
        <script>var L = []; const say = x => { L.push(x); document.title = L.join() }; no.onclick = e => { e.preventDefault(); say('clic' + F) }; b.addEventListener('click', () => { b.style.height = '40px'; setTimeout(() => say(b.offsetHeight), 20) }); t.oninput = () => say('i' + t.value); t.onchange = () => say('c' + t.value); f.onsubmit = e => { e.preventDefault(); say('envio') };
        onhashchange = () => say(location.hash); onpopstate = e => say('pop' + JSON.stringify(e.state)); document.onvisibilitychange = () => say(document.visibilityState); console.log('%cmarca', 'x')</script>"#).unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.open(&url_of(&d.join("uno.html")), true); until(&mut a, "carga", |a| page(a).title == "Uno" && page(a).js.as_ref().is_some_and(|v| v.log.iter().any(|l| l == "marca")));
    let click = |a: &mut App, i: &str| { let (x, y) = at(a, i); a.click(x, y, 0, Mods::default()); }; let title = |t: &'static str| move |a: &App| page(a).title == t; let js = |a: &mut App, s: &str| { let i = a.cur; let r = Page::js(&mut a.tabs[i].page, |v| crate::js::tests::ev(v, s)).unwrap(); a.run(); r };
    click(&mut a, "no"); until(&mut a, "preventDefault", title("clicf")); click(&mut a, "b"); until(&mut a, "estilo y reloj", title("clicf,40")); js(&mut a, "L = []; 0");
    // pulsar avisa antes de soltar, y el desplazamiento no se pierde aunque haya otra tarea en cola
    js(&mut a, "L = []; b.onmousedown = e => say('baja' + Math.round(e.offsetX) + e.buttons); b.onmouseup = e => say('sube' + e.buttons); 0"); let (x, y) = at(&a, "b"); a.press(x, y, 0, Mods::default()); until(&mut a, "pulsar", title("baja31")); a.click(x, y, 0, Mods::default()); until(&mut a, "soltar", title("baja31,sube0,40"));
    js(&mut a, "L = []; onscroll = () => say(scrollY); 0"); a.scroll_to(50.); a.scroll_to(90.); until(&mut a, "scroll", title("90")); a.scroll_to(0.); js(&mut a, "onscroll = null; L = []; 0"); until(&mut a, "arriba", |a| a.tabs[0].sy == 0.);
    click(&mut a, "t"); a.edit_text("hola".into()); until(&mut a, "input", title("ihola")); a.end_edit(); until(&mut a, "change", title("ihola,chola")); js(&mut a, "L = []; f.requestSubmit(); 0"); until(&mut a, "submit", title("envio")); js(&mut a, "L = []; 0");
    // historial: ancla, pushState, atrás y adelante sin volver a cargar
    click(&mut a, "h"); until(&mut a, "hashchange", title("popnull,#p")); assert!(a.tabs[0].url.ends_with("uno.html#p")); js(&mut a, "L = []; setTimeout(() => history.pushState({ n: 1 }, '', '?x')); 0"); until(&mut a, "pushState", |a| a.tabs[0].url.ends_with("uno.html?x"));
    a.hist_go(true); until(&mut a, "atrás", title("popnull")); assert!(a.tabs[0].url.ends_with("uno.html#p")); a.hist_go(false); until(&mut a, "adelante", title(r#"popnull,pop{"n":1}"#)); a.hist_go(true); a.hist_go(true); until(&mut a, "dos atrás", |a| a.tabs[0].url.ends_with("uno.html")); js(&mut a, "L = []; 0");
    // otra pestaña: la de fondo lo sabe y sus relojes siguen; al volver, también
    js(&mut a, "var k = 0; setInterval(() => k++, 30); 0"); a.open("about:inicio", true); let t = Instant::now(); while t.elapsed().as_millis() < 200 { a.run(); std::thread::sleep(std::time::Duration::from_millis(2)); } a.select(0); until(&mut a, "visibilidad", title("hidden,visible")); assert_eq!(js(&mut a, "k > 0"), "true");
    // un script que no acaba no bloquea la ventana, y se puede salir de la página
    js(&mut a, "setTimeout(() => { for (;;); }, 0); 0"); std::thread::sleep(std::time::Duration::from_millis(5)); let t = Instant::now(); a.run(); assert!(t.elapsed().as_millis() < 100, "{:?}", t.elapsed()); let t = Instant::now(); while t.elapsed().as_millis() < 1300 { a.run(); } click(&mut a, "si"); until(&mut a, "salir", |a| page(a).title.starts_with("Dos"));
}
/// Servidor de prueba: contesta lo que diga la función (primera línea y cabeceras de la petición) y apunta lo pedido.
pub fn server(f: impl Fn(&str) -> String + Send + 'static) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write}; let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let port = l.local_addr().unwrap().port(); let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![])); let log = seen.clone();
    std::thread::spawn(move || for s in l.incoming() { let Ok(mut s) = s else { continue }; let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(500))); let mut b = vec![]; let mut t = [0; 4096]; while !b.windows(4).any(|w| w == b"\r\n\r\n") { match s.read(&mut t) { Ok(n) if n > 0 => b.extend(&t[..n]), _ => break } } if b.is_empty() { continue; }
        let h = String::from_utf8_lossy(&b).into_owned(); let end = h.find("\r\n\r\n").map_or(0, |i| i + 4); let want = h[..end].to_ascii_lowercase().split("content-length: ").nth(1).and_then(|n| n.lines().next()?.parse::<usize>().ok()).unwrap_or(0); while b.len() < end + want { match s.read(&mut t) { Ok(n) if n > 0 => b.extend(&t[..n]), _ => break } } let h = String::from_utf8_lossy(&b).into_owned(); log.lock().unwrap().push(h.split(" HTTP").next().unwrap().to_string()); let _ = s.write_all(f(&h).as_bytes()); }); (port, seen)
}
pub fn answer(heads: &str, body: &str) -> String { format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n{heads}\r\n{body}", body.len()) }
#[test]
fn red_y_permisos() {
    // El otro sitio (otro puerto = otro origen): cada dirección da un permiso distinto.
    let (other, asked) = server(|h| { let path = h.split(' ').nth(1).unwrap(); let org = h.lines().find_map(|l| l.strip_prefix("Origin: ")).unwrap_or("").to_string(); let pre = h.starts_with("OPTIONS");
        match path { "/si" => answer("Access-Control-Allow-Origin: *\r\nX-Oculta: 1\r\n", "ok"), "/mio" => answer(&format!("Access-Control-Allow-Origin: {org}\r\nAccess-Control-Allow-Credentials: true\r\nAccess-Control-Expose-Headers: X-Ver\r\nX-Ver: 2\r\n"), "ok"),
            "/previa" if pre => answer(&format!("Access-Control-Allow-Origin: {org}\r\nAccess-Control-Allow-Methods: PUT\r\nAccess-Control-Allow-Headers: x-a\r\n"), ""), "/previa" => answer("Access-Control-Allow-Origin: *\r\n", "ok"), "/lib.js" => answer("Content-Type: text/javascript\r\n", "O.push('lib')"), _ => answer("", "secreto") } });
    let (port, mine) = server(move |h| match h.split(' ').nth(1).unwrap() {
        "/" => answer("Content-Type: text/html\r\n", &r#"<title>x</title><script>var O = []; const U = 'http://127.0.0.1:OTRO', t = (n, p) => p.then(r => O.push(n + ':' + r), e => O.push(n + ':' + e.name));</script><script src=http://127.0.0.1:OTRO/lib.js></script><script src=/anuncio.js onerror="O.push('bloqueado')"></script>
            <script type=module>import { v } from './m.js'; O.push('mod' + v); await Promise.all([t('propio', fetch('/datos').then(r => r.text())), t('sin', fetch(U + '/no').then(r => r.text())), t('si', fetch(U + '/si').then(async r => await r.text() + r.type + r.headers.get('x-oculta'))), t('credmal', fetch(U + '/si', { credentials: 'include' }).then(r => r.text())), t('cred', fetch(U + '/mio', { credentials: 'include' }).then(async r => await r.text() + r.headers.get('x-ver'))),
                t('opaca', fetch(U + '/no', { mode: 'no-cors' }).then(async r => r.type + r.status + '[' + await r.text() + ']')), t('mismo', fetch(U + '/si', { mode: 'same-origin' })), t('previa', fetch(U + '/previa', { method: 'PUT', headers: { 'X-A': '1' } }).then(r => r.text())), t('previamal', fetch(U + '/previa', { method: 'DELETE' })), t('espia', fetch('/espia').then(r => r.text())),
                t('xhr', new Promise((s, n) => { const x = new XMLHttpRequest; x.open('GET', U + '/no'); x.onload = () => s('leído'); x.onerror = () => s('error' + x.status + x.responseText); x.send() }))]); document.title = O.sort().join(' ')</script>"#.replace("OTRO", &other.to_string())),
        "/m.js" => answer("Content-Type: text/javascript\r\n", "export * from './n.js'"), "/n.js" => answer("Content-Type: text/javascript\r\n", "export const v = 3"), "/datos" => answer("", "datos"), _ => answer("", "no debería pedirse") });
    let d = dir("red"); std::fs::write(d.join("listas/easylist.txt"), "[Adblock Plus 2.0]\n/anuncio.js$script\n/espia$xmlhttprequest\n").unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.open(&format!("http://127.0.0.1:{port}/"), true); until(&mut a, "red", |a| page(a).title.contains("xhr"));
    assert_eq!(page(&a).title, "bloqueado cred:ok2 credmal:TypeError espia:TypeError lib mismo:TypeError mod3 opaca:opaque0[] previa:ok previamal:TypeError propio:datos si:okcorsnull sin:TypeError xhr:error0");
    let asked = asked.lock().unwrap(); assert!(asked.iter().any(|x| x == "OPTIONS /previa") && asked.iter().any(|x| x == "PUT /previa") && !asked.iter().any(|x| x.starts_with("DELETE")), "{asked:?}"); let mine = mine.lock().unwrap(); assert!(!mine.iter().any(|x| x.contains("anuncio") || x.contains("espia")), "{mine:?}");
}
#[test] fn nombres() { assert_eq!(a!("DIV"), atom(b"div")); assert_ne!(exact(b"A"), exact(b"a")); assert_eq!(num(b" -1.5em"), Some(-1.5)); assert_eq!(num(b"x"), None); }
/// Las cookies van y vienen aunque haya una redirección en medio; las que pone un script llegan al servidor, y las que son solo del servidor no las ve ningún script.
#[test]
fn cookies_de_verdad() {
    let (port, _) = server(|h| match h.split(' ').nth(1).unwrap() { "/entrar" => "HTTP/1.1 302 Found\r\nConnection: close\r\nContent-Length: 0\r\nSet-Cookie: sesion=s1; HttpOnly; Path=/\r\nSet-Cookie: tema=claro; Path=/\r\nLocation: /casa#abajo\r\n\r\n".into(), "/casa" => answer("Content-Type: text/html\r\n", "<title></title><script>document.title = document.cookie; document.cookie = 'nueva=1; path=/'; fetch('/dato').then(r => r.text()).then(t => document.title += '|' + t)</script>"), "/dato" => { let c = h.lines().find_map(|l| l.strip_prefix("Cookie: ")).unwrap_or("nada").to_string(); answer("Set-Cookie: sesion=; Max-Age=0; Path=/\r\n", &c) } _ => answer("", "") });
    let mut a = App::new(&dir("cookies"), true); a.open(&format!("http://127.0.0.1:{port}/entrar"), true); until(&mut a, "ida y vuelta", |a| page(a).title == "tema=claro|sesion=s1; tema=claro; nueva=1"); assert!(a.tabs[0].url.ends_with("/casa#abajo"), "{}", a.tabs[0].url);
    assert_eq!(a.net.jar.lock().unwrap().l.iter().map(|c| &c.name[..]).collect::<Vec<_>>(), ["tema", "nueva"]);
    // desde otro sitio, las `Strict` no van con un enlace, y con un formulario no va casi ninguna
    let (p1, _) = server(|h| { let c = h.lines().find_map(|l| l.strip_prefix("Cookie: ")).unwrap_or("nada").to_string(); answer("Content-Type: text/html\r\nSet-Cookie: s=1; SameSite=Strict\r\nSet-Cookie: x=1\r\n", &format!("<title>{c}</title><a id=a href='/otra'>x</a>")) }); let (p2, _) = server(move |_| answer("Content-Type: text/html\r\n", &format!("<title>Otro</title><a id=a href='http://localhost:{p1}/'>x</a><br><form method=post action='http://localhost:{p1}/'><button id=b>y</button></form>")));
    let mut a = App::new(&dir("cookies2"), true); a.set_size(800, 600); let go = |a: &mut App, u: String, t: &'static str| { a.navigate(0, &u, vec![], true); until(a, t, move |a| page(a).title == t); }; a.open("about:inicio", true); go(&mut a, format!("http://localhost:{p1}/"), "nada"); go(&mut a, format!("http://localhost:{p1}/"), "s=1; x=1"); let tap = |a: &mut App, i: &str, t: &'static str| { let (x, y) = at(a, i); a.click(x, y, 0, Mods::default()); until(a, t, move |a| page(a).title == t); };
    go(&mut a, format!("http://127.0.0.1:{p2}/"), "Otro"); tap(&mut a, "a", "x=1"); tap(&mut a, "a", "s=1; x=1"); go(&mut a, format!("http://127.0.0.1:{p2}/"), "Otro"); tap(&mut a, "b", "nada");
}

/// Las letras: cada escritura se une y se ordena como debe, lo que se mide es lo que se pinta, y un archivo roto no tira nada.
#[test] fn letras() {
    let f = paint::font_at(paint::font_family(b"arial, sans-serif"), 20, 400, false); assert!(f.asc >= 16 && f.desc >= 3, "{} {}", f.asc, f.desc);
    let ink = |s: &str, c: u32| { let mut v = Canvas::new(600, 40).unwrap(); v.fill(0., 0., 600., 40., 0xFFFF_FFFF); v.text(&f, 10., 5., s, c, 0.); let col = |x: usize| (0..40).any(|y| v.px[y * 600 + x] & 0xFF_FFFF != 0xFF_FFFF); ((0..600).position(col), (0..600).rposition(col), v.px) };
    let (a, z, _) = ink("Hola, qué tal", 0xFF00_0000); let w = f.width("Hola, qué tal"); assert!(a.unwrap() >= 9 && a.unwrap() <= 13 && (z.unwrap() as f32 - 10. - w).abs() < 4., "{a:?} {z:?} {w}"); assert!((f.width("Hola") + f.width(", qué tal") - w).abs() < 1e-3);
    assert_eq!(ink("Hola", 0x0000_0000).0, None); assert_eq!((f.width(""), f.width("\u{200B}\u{AD}")), (0., 0.)); assert!(paint::font_at(f.spec.0, 20, 700, false).width("Hola mundo") >= f.width("Hola mundo"));
    // de derecha a izquierda: el texto y su espejo no pintan lo mismo, y los números de dentro no se dan la vuelta
    let see = |s: &str| ink(s, 0xFF00_0000).2; assert_eq!(see("אב 12"), { let mut v = Canvas::new(600, 40).unwrap(); v.fill(0., 0., 600., 40., 0xFFFF_FFFF); let mut x = 10.; for t in ["12", " ", "ב", "א"] { v.text(&f, x, 5., t, 0xFF00_0000, 0.); x += f.width(t); } v.px });
    // lo que solo se puede ver con las letras que trae cada sistema
    let all: Vec<_> = paint::index().lines().filter_map(|l| { let mut p = l.split('\t'); Some((p.next()?.to_string(), p.next()?.to_string(), p.next()?.parse::<usize>().ok()?)) }).collect(); if all.is_empty() { eprintln!("sin letras en este equipo"); return; }
    let face = |n: &str| all.iter().find(|x| x.0.eq_ignore_ascii_case(n)).and_then(|x| ttf::Face::new(ttf::Blob::Here(plat::map(Path::new(&x.1))?), x.2, 0)); let gs = |n: &str, s: &str| face(n).map(|f| { let v = shape::shape(&f, s); (v.iter().map(|g| g.g).collect::<Vec<_>>(), f) });
    if let Some((v, f)) = gs("Arial", "بيت").filter(|x| x.1.gid('ب') != 0) { assert_eq!(v.len(), 3); assert!(v[2] != f.gid('ب') && v[1] != f.gid('ي') && v[0] == f.gid('ت'), "{v:?}"); }   // la primera y la de en medio cambian de forma (la última, en esta fuente, no), y salen al revés de como se escriben
    if let Some((v, f)) = gs("Nirmala UI", "कि") { assert_eq!(v.len(), 2); assert_eq!(v[1], f.gid('क'), "la vocal va delante"); } if let Some((v, _)) = gs("Nirmala UI", "क्ष") { assert_eq!(v.len(), 1); }
    if plat::EMOJI == "Apple Color Emoji" { for s in ["👨\u{200D}👩\u{200D}👧\u{200D}👦", "👍🏽", "1\u{FE0F}\u{20E3}", "❤\u{FE0F}", "🇪🇸"] { assert_eq!(gs(plat::EMOJI, s).unwrap().0.len(), 1, "{s}"); } }
    if plat::EMOJI == "Segoe UI Emoji" { for s in ["👨\u{200D}👩\u{200D}👧\u{200D}👦", "👍🏽", "1\u{FE0F}\u{20E3}", "❤\u{FE0F}"] { let (v, f) = gs(plat::EMOJI, s).unwrap(); let d: Vec<_> = v.iter().filter_map(|&g| f.draw(g, &ttf::Cut { px: 32., sub: 0., bold: false, slant: false, lcd: true })).collect(); assert!(!d.is_empty() && d.iter().all(|d| d.color) && v.len() <= 3, "{s} {v:?}"); } }
    // archivos rotos o cortados: ni cuelgues ni memoria ajena
    let mut seed = std::env::var("NAV_AZAR").ok().and_then(|v| v.parse().ok()).unwrap_or(77u32); let mut vis = 0usize; let mut rnd = |n: usize| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as usize % n.max(1) }; let mut small: Vec<_> = ["Nirmala UI", "Arial", "Segoe UI Emoji", "Leelawadee UI", "Liberation Sans", "DejaVu Sans"].iter().filter_map(|n| all.iter().find(|x| x.0 == *n)).collect(); small.truncate(3); let t0 = Instant::now();
    for (n, x) in small.iter().enumerate() { let good = plat::map(Path::new(&x.1)).unwrap(); let tab = good.len().min(400_000); for k in 0..9 {
        let mut b = good.to_vec(); if k % 3 == 2 { b.truncate(rnd(good.len())); } else { for _ in 0..[4000, 40][k % 3] { let i = if rnd(4) == 0 { rnd(300) } else if rnd(2) == 0 { rnd(tab) } else { rnd(b.len()) }; b[i] = rnd(256) as u8; } } let b: &'static [u8] = b.leak(); let _ = ttf::about(b);
        let Some(f) = ttf::Face::new(ttf::Blob::Here(b), x.2, 0) else { continue }; vis += 1; f.heights(20); for s in ["Hola fi é", "بيت محمد", "क्षत्रिय र्कि", "น้ำ ក្រុង", "👨\u{200D}👩\u{200D}👧 1\u{FE0F}\u{20E3}"] { for g in shape::shape(&f, s) { f.draw(g.g, &ttf::Cut { px: 20., sub: 0.25, bold: k & 1 == 1, slant: k & 2 == 2, lcd: n & 1 == 0 }); } } for _ in 0..200 { f.draw(rnd(65536) as u16, &ttf::Cut { px: 16., sub: 0., bold: false, slant: false, lcd: true }); }
    } } eprintln!("abiertos {vis}"); assert!(t0.elapsed().as_secs() < 30, "{:?}", t0.elapsed());
}
/// Fotos, letras y programas estropeados de mil maneras, a mano: `NAV_SEMILLAS`, carpeta con archivos buenos; `NAV_AZAR`, semilla, segundos, dónde dejar los que den guerra y qué terminaciones.
#[test] #[ignore] fn azar() {
    let how = std::env::var("NAV_AZAR").unwrap(); let how: Vec<&str> = how.split('|').collect(); let l: Vec<(String, Vec<u8>)> = std::fs::read_dir(std::env::var("NAV_SEMILLAS").unwrap()).unwrap().flatten().map(|f| f.path()).filter(|f| how[3].split(',').any(|e| f.extension().is_some_and(|x| x == e))).map(|f| (f.extension().unwrap().to_string_lossy().into_owned(), std::fs::read(&f).unwrap())).collect();
    let mut r = how[0].parse::<u64>().unwrap() * 2 + 1; let mut next = move |n: usize| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (r >> 33) as usize % n.max(1) }; let (t, long) = (Instant::now(), how[1].parse::<u64>().unwrap()); let (mut n, mut good, mut bad, mut worst) = (0, 0, 0, 0u128);
    let photo = |x: Vec<u8>| { let mut m = crate::page::Image::default(); m.clean = true; m.open(x); if m.failed() { return 0; } let (w, h) = (m.w, m.h); for (w, h) in [(w, h), (7, 90), (200, 3)] { if w as i64 * h as i64 <= 4_000_000 { m.at(w, h); } } m.bare(); for k in 0..6 { m.step(k as f64 * 60.); m.at(20, 20); } !m.failed() as usize };
    let letter = |x: Vec<u8>| { let b = if x.starts_with(b"wOF") { match crate::woff::open(&x) { Some(b) => b, None => return 0 } } else { x }; let Some(f) = ttf::Face::new(ttf::Blob::Web(std::rc::Rc::new(b)), 0, 0) else { return 0 }; f.heights(20); for s in ["Hola fi é AVA", "بيت", "क्षत्रिय", "1\u{FE0F}\u{20E3}"] { for (k, g) in shape::shape(&f, s).into_iter().enumerate() { f.draw(g.g, &ttf::Cut { px: 20., sub: 0.25, bold: k & 1 == 1, slant: k & 2 == 2, lcd: k & 4 == 0 }); } } for g in 0..40 { f.draw(g * 7, &ttf::Cut { px: 31., sub: 0., bold: false, slant: false, lcd: false }); } 1 };
    let mut page = crate::js::tests_web::load("<p>"); let mut code = |x: Vec<u8>| { let l: Vec<String> = x.iter().map(u8::to_string).collect(); let s = crate::js::tests_web::pev(&mut page, &format!("(() => {{ const m = new WebAssembly.Module(new Uint8Array([{}])); const im = {{}}; for (const i of WebAssembly.Module.imports(m)) {{ (im[i.module] ??= {{}})[i.name] = i.kind == 'function' ? () => 3 : i.kind == 'memory' ? new WebAssembly.Memory({{ initial: 2, maximum: 90 }}) : i.kind == 'table' ? new WebAssembly.Table({{ initial: 20, element: 'anyfunc' }}) : 1; }} let e; try {{ e = new WebAssembly.Instance(m, im).exports }} catch (x) {{ return 'solo se lee: ' + x }} for (const k in e) if (typeof e[k] == 'function') for (const a of [[], [7, 9, 3], [-1, 65535, 1e9]]) try {{ e[k](...a) }} catch {{}} return 'se ejecuta' }})()", l.join(","))); if s.contains("tardado") { page = crate::js::tests_web::load("<p>"); } let ok = s.starts_with("s"); if t.elapsed().as_millis() < 900 && ok { println!("{} B: {s}", l.len()); } ok as usize };
    for (kind, b) in &l { assert_eq!(match &kind[..] { "wasm" => code(b.clone()), "ttf" | "woff" | "woff2" => letter(b.clone()), _ => photo(b.clone()) }, 1, "ni la buena se abre: {kind}, {} B", b.len()); }
    while t.elapsed().as_secs() < long {
        let (kind, b) = &l[next(l.len())]; let mut x = b.clone(); for _ in 0..1 + next(9) { if x.is_empty() { break; } let head = if next(2) == 0 { x.len().min(120) } else { x.len() }; let i = next(head); let e = (i + 1 + next(24)).min(x.len()); match next(8) { 0 => x[i] = next(256) as u8, 1 => x[i] = [0, 1, 0x7F, 0x80, 0xFF][next(5)], 2 => x[i] ^= 1 << next(8), 3 => { x.drain(i..e); } 4 => { let c = x[i..e].to_vec(); let j = next(x.len()); x.splice(j..j, c); } 5 => for (q, v) in x[i..].iter_mut().zip([&[0xFF; 4][..], &[0; 4], &[0x7F, 0xFF, 0xFF, 0xFF], &[0xFF, 0xFF, 0xFF, 0x7F], &[0x80, 0, 0, 0]][next(5)]) { *q = *v; }, 6 => if next(6) == 0 { x.truncate(i); }, _ => for q in &mut x[i..e] { *q = 0xFF; } } }
        let keep = x.clone(); let s = Instant::now(); let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &kind[..] { "wasm" => code(x), "ttf" | "woff" | "woff2" => letter(x), _ => photo(x) })); n += 1; let ms = s.elapsed().as_millis(); worst = worst.max(ms); good += r.as_ref().map_or(0, |g| *g); if r.is_err() || ms > 6000 { bad += 1; let f = format!("{}/azar_{}_{n}.{kind}", how[2], how[0]); std::fs::write(&f, &keep).unwrap(); println!("MALO {f} {ms} ms {}", r.is_err()); }
    } println!("AZAR {} {n} probados, {good} abiertos, {bad} malos, el más lento {worst} ms", how[3]);
}
/// El mismo vídeo estropeado al azar, de una pieza y a trozos, puesto a reproducir: el hilo que descifra no se rompe nunca y nadie se queda esperando.
#[test]
fn video_roto() {
    use crate::media::{BROKE, Player}; let f = include_bytes!("datos/prueba.mp4"); let mut seed = 99u32; let mut rnd = |n: usize| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as usize % n }; let t = Instant::now(); let mut l = vec![];
    for i in 0..400 { let mut d = f.to_vec(); for _ in 0..1 + rnd(8) { let at = rnd(d.len()); d[at] = [0, 0xFF, rnd(256) as u8][rnd(3)]; } if i % 9 == 0 { d.truncate(1 + rnd(d.len())); } let mut p = Player::new(); p.muted = true; p.load("x", 1); p.play(); let n = d.len(); if i % 2 == 0 { p.got(200, "", d); } else { p.got(206, &format!("bytes 0-{}/{n}", n - 1), d); } p.tick(); if i % 5 == 0 { p.seek(rnd(9) as f64 / 10.); } l.push(p); if l.len() > 20 { std::thread::sleep(std::time::Duration::from_millis(20)); for p in &mut l { p.tick(); } l.clear(); } }
    assert_eq!(BROKE.load(std::sync::atomic::Ordering::Relaxed), 0); assert!(t.elapsed().as_secs() < 30);
}
/// Un vídeo diminuto con sonido: la imagen sale igual, punto por punto, que con el descifrador de referencia; el sonido, un la de 440; y el reproductor lo abre y lo cierra bien.
#[test]
fn video() {
    use crate::{aac, h264, media, mp4}; let f = include_bytes!("datos/prueba.mp4"); let (mut at, mut found) = (0, None); while let Some((t, h, n)) = mp4::head(&f[at..]) { if &t == b"moov" { found = Some(mp4::open(&f[at + h..at + n as usize]).unwrap()); } at += n as usize; if at >= f.len() { break; } } let (tracks, dur) = found.unwrap(); assert!((dur - 0.5).abs() < 0.03, "{dur}"); assert_eq!(tracks.len(), 2);
    let v = tracks.iter().find(|t| t.video).unwrap(); let mp4::Code::Avc(n, sets) = &*v.code else { panic!() }; let mut d = h264::Dec::default(); let mut l = vec![]; for s in sets { d.nal(s).unwrap(); }
    let mut take = |d: &mut h264::Dec| for p in d.out.drain(..) { let mut o = vec![]; for k in 0..3 { let c = (k > 0) as usize; let st = p.stride >> c; for y in 0..p.h >> c { o.extend_from_slice(&p.px[k][((p.at.1 >> c) + y) * st + (p.at.0 >> c)..][..p.w >> c]); } } l.push((p.poc, o)); };
    for s in &v.list { let b = &f[s.at as usize..][..s.len as usize]; let mut p = 0; while p + n < b.len() { let l = b[p..p + n].iter().fold(0, |a, &x| a << 8 | x as usize); d.nal(&b[p + n..][..l]).unwrap(); p += n + l; } take(&mut d); } d.finish(); take(&mut d); l.sort(); assert_eq!((v.size, l.len()), ((64, 48), 12)); let o: Vec<u8> = l.into_iter().flat_map(|x| x.1).collect(); assert_eq!(crate::pics::crc(&o), 0x9e757eb1);   // salen según se descifran; se enseñan por su número
    let a = tracks.iter().find(|t| !t.video).unwrap(); let mp4::Code::Aac(cfg) = &*a.code else { panic!() }; let mut d = aac::Dec::new(cfg).unwrap(); let pcm: Vec<f32> = a.list.iter().flat_map(|s| d.frame(&f[s.at as usize..][..s.len as usize]).unwrap()).map(|x| x[0]).collect(); let mid = &pcm[4096..16384]; let ups = mid.windows(2).filter(|w| w[0] < 0. && w[1] >= 0.).count() as f64 * 44100. / mid.len() as f64; let loud = (mid.iter().map(|x| x * x).sum::<f32>() / mid.len() as f32).sqrt(); assert!((ups - 440.).abs() < 5. && (0.05..0.12).contains(&loud), "{ups} {loud}");
    let mut p = media::Player::new(); p.muted = true; p.load("x", 1); p.got(200, "", f.to_vec()); let t = Instant::now(); while p.ready < 4 && t.elapsed().as_secs() < 5 { p.tick(); std::thread::sleep(std::time::Duration::from_millis(5)); } assert_eq!((p.size, p.err, p.ready), ((64, 48), 0, 4)); let mut bad = f.to_vec(); bad[4..8].fill(0); let mut p = media::Player::new(); p.load("x", 1); p.got(200, "", bad); p.tick(); assert_ne!(p.err, 0);
    assert_eq!(["audio/mpeg", "audio/mpeg; codecs=\"mp3\"", "audio/ogg; codecs=vorbis", "audio/ogg", "audio/ogg; codecs=\"opus\"", "audio/wav; codecs=\"1\"", "audio/x-wav", "audio/webm"].map(|m| media::can(m, false)), [2, 2, 2, 1, 0, 2, 1, 0]);
    assert_eq!((media::can("video/mp4; codecs=\"avc1.4D401E, mp4a.40.2\"", false), media::can("video/webm; codecs=\"vp9\"", false), media::can("video/mp4; codecs=\"av01.0.05M.08\"", false)), (2, 0, 0));
    for k in ["gzip", "deflate", "deflate-raw"] { let z = crate::pics::zip(f, k); assert_eq!(crate::pics::unzip(&z, k, 1 << 20).as_deref(), Some(&f[..])); assert!(crate::pics::unzip(&z[..z.len() / 2], k, 1 << 20).is_none()); assert!(crate::pics::unzip(&z, k, 100).is_none()); }
}

/// La ventana se pinta a franjas: por donde se corte, tiene que salir lo mismo que de una vez.
#[test] fn a_franjas() {
    let mut k = tw(&format!("<style>*{{margin:0}}p{{font:16px/20.5px sans-serif;text-decoration:underline line-through}}div{{height:7.5px;border-radius:3px;background:#0a0;border:1px solid #00f}}</style>{}", "<p>«Gáto» Pg</p><div></div>".repeat(6)), 120.);
    let one = |p: &mut Page, top: i32, h: i32| { let mut c = Canvas::new(120, h).unwrap(); paint_page(p, &mut c, 0., 0., top as f32); c.px }; let all = one(&mut k.0, 0, 160);
    for cut in 1..159 { let mut l = one(&mut k.0, 0, cut); l.extend(one(&mut k.0, cut, 160 - cut)); if let Some(i) = (0..l.len()).find(|&i| l[i] != all[i]) { panic!("cortando en {cut}, cambia {},{}", i % 120, i / 120); } }
}

/// Los deslizadores: dónde se ven, cómo se cogen con el ratón (también si están girados, fijos o son más finos que su tirador), con las teclas, y lo que oye la página.
#[test]
fn deslizadores() {
    let d = dir("desliza"); let css = "<style>body{margin:0}input{display:block;width:216px;margin:0}#b{-webkit-appearance:none;height:4px;background:#ccc;margin:40px 0}#b::-webkit-slider-thumb{-webkit-appearance:none;width:20px;height:30px;background:#123456}#g{transform:rotate(90deg);margin:120px 0}#f{position:fixed;left:300px;top:20px}#v{appearance:slider-vertical;height:216px;position:absolute;left:500px;top:0;width:16px}</style>";
    let body = "<input id=a type=range name=a><input id=b type=range name=b min=0 max=10><input id=g type=range name=g><input id=f type=range name=f><input id=v type=range name=v><input id=o type=range name=o disabled><p style='height:3000px'>";
    std::fs::write(d.join("sin.html"), format!("<title>Sin</title>{css}<form>{body}</form>")).unwrap(); std::fs::write(d.join("con.html"), format!("<title>Con</title>{css}<form>{body}</form><script>l=[];for(const t of ['mousedown','input','change','mouseup','click','keydown','keyup'])document.addEventListener(t,e=>{{if(!l.length)setTimeout(()=>{{document.title=l.join(' ');l=[]}},60);l.push(t+':'+(e.target.id??'')+(t=='input'||t=='change'?e.target.value:''))}})</script>")).unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.open(&url_of(&d.join("sin.html")), true); wait(&mut a); let id = |a: &App, i: &str| by_id(&page(a).dom, i); let val = |a: &App, i: &str| page(a).ctls[&id(a, i)].value.clone(); let mo = Mods::default();
    assert_eq!(["a", "b", "o"].map(|i| val(&a, i)), ["50", "5", "50"]); let at = |a: &App, i: &str| page(a).lay.pos(id(a, i)).unwrap(); assert_eq!(at(&a, "a"), [0., 0., 216., 16.]);
    // a lo ancho: el tirador mide 16, así que su centro va de 8 a 208
    a.press(158, 8, 0, mo); assert_eq!(val(&a, "a"), "75"); a.mouse_move(48, 300); a.ensure(); assert_eq!(val(&a, "a"), "20"); a.mouse_move(-500, -80); a.ensure(); assert_eq!(val(&a, "a"), "0"); a.mouse_move(2000, 9000); a.ensure(); assert_eq!(val(&a, "a"), "100"); a.click(2000, 9000, 0, mo); a.mouse_move(10, 8); assert_eq!(val(&a, "a"), "100");
    a.press(204, 8, 0, mo); assert_eq!(val(&a, "a"), "100"); a.mouse_move(104, 8); a.ensure(); assert_eq!(val(&a, "a"), "50"); a.click(104, 8, 0, mo);   // cogido por un lado del tirador no da un salto
    for (k, v) in [(Key::Right, "51"), (Key::Down, "50"), (Key::PageUp, "60"), (Key::Home, "0"), (Key::Left, "0"), (Key::End, "100")] { a.key(k, mo); a.ensure(); assert_eq!(val(&a, "a"), v); } assert_eq!(a.tabs[a.cur].sy, 0.);
    // más fino que su tirador: se coge también por donde sobresale
    let [_, y, _, h] = at(&a, "b"); assert_eq!(h, 4.); let y = y as i32; for dy in [-12, 14] { assert_eq!(page(&a).lay.hit(&page(&a).sty.v, 108., (y + dy) as f32, [0., 0.], 600.), id(&a, "b")); } assert_ne!(page(&a).lay.hit(&page(&a).sty.v, 108., (y - 15) as f32, [0., 0.], 600.), id(&a, "b"));
    a.press(108, y - 12, 0, mo); a.mouse_move(108 + 40, y - 12); a.ensure(); a.click(148, y - 12, 0, mo); assert_eq!(val(&a, "b"), "7");
    // girado: abajo es más
    let [x, y, w, h] = at(&a, "g"); assert!(h > 200. && w < 20.); let (x, y) = ((x + 8.) as i32, y as i32); a.press(x, y + 158, 0, mo); a.click(x, y + 158, 0, mo); assert_eq!(val(&a, "g"), "75");
    // de abajo arriba, desactivado, y fijo con la página desplazada
    a.press(508, 58, 0, mo); a.click(508, 58, 0, mo); assert_eq!(val(&a, "v"), "75"); let [_, y, ..] = at(&a, "o"); a.press(158, y as i32 + 8, 0, mo); a.click(158, y as i32 + 8, 0, mo); assert_eq!(val(&a, "o"), "50");
    a.scroll_to(900.); a.ensure(); a.press(458, 28, 0, mo); a.click(458, 28, 0, mo); assert_eq!(val(&a, "f"), "75"); let f = page(&a).dom.n[id(&a, "a")].form; let l = a.tabs[a.cur].page.as_mut().unwrap().form_data(f, NONE); assert_eq!(l.iter().map(|(k, v, _)| format!("{k}{v}")).collect::<String>(), "a100b7g75f75v75"); a.key(Key::Home, mo); a.ensure(); assert_eq!((val(&a, "f"), a.tabs[a.cur].sy), ("0".into(), 900.));
    // se ve: el tirador de la página, y lo lleno del corriente
    a.scroll_to(0.); a.ensure(); let mut c = Canvas::new(800, 600).unwrap(); let i = a.cur; paint_page(a.tabs[i].page.as_mut().unwrap(), &mut c, 0., 0., 0.); let px = |x: i32, y: i32| c.px[(y * 800 + x) as usize] & 0xFF_FFFF; let [_, y, ..] = at(&a, "b"); let y = y as i32; assert_eq!((px(148, y - 11), px(148, y + 14), px(20, y + 2), px(20, y - 6)), (0x12_3456, 0x12_3456, 0xCC_CCCC, 0xFF_FFFF)); assert_eq!((px(100, 8), px(207, 8)), (0x0B_57D0, 0x0B_57D0));
    let mut k = tw("<style>input{-webkit-appearance:none;margin:20px;height:4px;opacity:.99}input::-webkit-slider-thumb{-webkit-appearance:none;width:20px;height:30px;background:#123456}</style><input id=a type=range>", 400.); let mut c = Canvas::new(400, 100).unwrap(); let [x, y, w, _] = k.0.lay.pos(by_id(&k.0.dom, "a")).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., 0.); assert_ne!(c.px[(y as usize - 11) * 400 + (x + w / 2.) as usize] & 0xFF_FFFF, 0xFF_FFFF, "lo que sobresale también se ve si es algo transparente");
    // una fila que se apoya en el texto: lo que no tiene texto, en su borde de abajo
    let k = tw("<div id=r style='display:flex;align-items:baseline;font-size:10px;line-height:12px'><div style='width:9px;height:14px'></div><span id=s>x</span></div>", 400.); let at = |i: &str| k.0.lay.pos(by_id(&k.0.dom, i)).unwrap(); let (r, s) = (at("r"), at("s")); assert!(s[1] - r[1] > 3. && s[1] - r[1] < 7. && (r[1] + r[3] - s[1] - 12.).abs() < 0.1, "{r:?} {s:?}");
    let k = tw("<style>body{margin:0}input,img{display:block;margin:0 0 30px;height:10px;padding:0;border:0}</style><input><img src=x><p id=p style='margin:20px 0 0'>x", 400.); assert_eq!(k.0.lay.pos(by_id(&k.0.dom, "p")).unwrap()[1], 80., "el margen de abajo de un campo o una foto en bloque");
    // lo que oye la página, y en qué orden
    a.open(&url_of(&d.join("con.html")), true); until(&mut a, "con", |a| page(a).title == "Con"); let mut go = |f: &mut dyn FnMut(&mut App), want: &'static str| { f(&mut a); until(&mut a, want, move |a| page(a).title == want); };
    go(&mut |a| { a.press(158, 8, 0, mo); a.mouse_move(48, 300); a.ensure(); a.mouse_move(48, 310); a.click(48, 310, 0, mo); }, "mousedown:a input:a75 input:a20 mouseup:a change:a20 click:a"); go(&mut |a| a.key(Key::Right, mo), "keydown:a input:a21 change:a21"); go(&mut |a| a.stroke(Key::Right, mo, 1), "keydown:a input:a22 change:a22"); go(&mut |a| a.stroke(Key::Right, mo, 2), "keyup:a");
    go(&mut |a| { a.press(128, 8, 0, mo); a.click(128, 8, 0, mo); }, "mousedown:a input:a60 mouseup:a change:a60 click:a"); go(&mut |a| { a.press(125, 8, 0, mo); a.click(125, 8, 0, mo); }, "mousedown:a mouseup:a click:a");
    go(&mut |a| { a.press(400, 300, 0, mo); a.mouse_move(-5, 300); a.click(-5, 300, 0, mo); }, "mousedown: mouseup:");   // se suelta fuera de la ventana: lo oye, pero no es un clic
}
/// Las sombras en una página: a trozos sale lo mismo que de una vez, aunque la caja quede fuera del trozo; no quitan sitio ni clics, y cambian poco a poco.
#[test]
fn sombras() {
    let h = "<style>body{margin:0;background:#eee}div{position:absolute}#a{left:40px;top:60px;width:200px;height:90px;background:#fff;border-radius:9px;box-shadow:0 0 0 2px #06c,0 30px 40px -5px #000a}#b{left:300px;top:40px;width:80px;height:80px;transform:rotate(20deg);background:#fc0;box-shadow:8px 8px 12px #f00}#c{left:300px;top:200px;opacity:.5;width:60px;height:60px;box-shadow:inset 0 0 20px #00f}#d{left:30px;top:230px;font-size:30px;text-shadow:0 40px 6px #090}span{box-shadow:0 0 9px #f0f}</style><div id=a></div><div id=b></div><div id=c></div><div id=d>Hola <span>eso</span></div>";
    let mut k = tw(h, 400.); let mut all = Canvas::new(400, 400).unwrap(); paint_page(&mut k.0, &mut all, 0., 0., 0.); let mut px = vec![]; for y in (0..400).step_by(16) { let mut c = Canvas::new(400, 16).unwrap(); paint_page(&mut k.0, &mut c, 0., 0., y as f32); px.extend(c.px); } let bad: Vec<_> = (0..160_000).filter(|&i| [0, 8, 16].iter().any(|s| (all.px[i] >> s & 255).abs_diff(px[i] >> s & 255) > 1)).map(|i| (i % 400, i / 400, format!("{:x} {:x}", all.px[i], px[i]))).collect(); assert_eq!(bad, [], "a trozos sale distinto");
    let at = |x: usize, y: usize| all.px[y * 400 + x] & 0xFF_FFFF; let grey = |c: u32| c & 255; assert_eq!((at(100, 100), at(39, 100), at(38, 100)), (0xFF_FFFF, 0x0066CC, 0x0066CC)); assert!(grey(at(140, 165)) < 150 && grey(at(140, 165)) < grey(at(140, 190)) && at(140, 215) != 0 && at(200, 20) == 0xEE_EEEE); let g = (0..400).flat_map(|x| (285..310).map(move |y| (x, y))).filter(|&(x, y)| { let c = at(x, y); (c >> 8 & 255) > (c >> 16) + 60 }).count(); assert!(g > 8, "la sombra de las letras {g}");
    let l = &k.0.lay; assert_ne!(l.hit(&k.0.sty.v, 140., 165., [0.; 2], 400.), by_id(&k.0.dom, "a"), "la sombra no recibe clics"); assert!(l.h <= 600.);
    // con un guion: lo que contesta el navegador, y a medio camino
    let d = dir("sombras"); std::fs::write(d.join("a.html"), "<title>a</title><style>#a{box-shadow:0 0 0 #0000;transition:box-shadow 10s linear}#a.x{box-shadow:0 20px 40px 0 rgb(0 0 0 / 80%)}</style><div id=a style='text-shadow:1px 2px red'>x</div><script>const g=()=>getComputedStyle(a);let l=[g().boxShadow,g().textShadow,CSS.supports('box-shadow','0 0 red')];a.className='x';g().boxShadow;setTimeout(()=>{const v=g().boxShadow.match(/[\\d.]+px/g).map(parseFloat);l.push(v[1]>0&&v[1]<5&&Math.abs(v[2]-2*v[1])<.01);document.title=l.join('|')},400)</script>").unwrap();
    let mut a = App::new(&d, false); a.set_size(400, 300); a.open(&url_of(&d.join("a.html")), true); until(&mut a, "sombras", |a| page(a).title.len() > 1); assert_eq!(page(&a).title, "none|rgb(255, 0, 0) 1px 2px 0px|true|true");
}
/// Seleccionar con el ratón y copiar: letra a letra, palabras, líneas, de abajo arriba, lo que no se deja, y sin que cuente como un clic.
#[test]
fn seleccionar() {
    let d = dir("selec"); let css = "<style>body{margin:0;font:20px/30px sans-serif}p,h1,table,ul,pre{margin:0;font:inherit}td{padding:0 10px}#no{user-select:none}#caja{height:60px;width:300px;overflow:auto}#gira{transform:translate(200px,40px)}</style>";
    let body = "<h1 id=t>Uno  dos\n tres</h1><p id=p>Hola, <b id=b>mundo</b> gran<i>dísimo</i>.<br>Otra línea</p><p id=no>Esto no</p><table><tr><td id=c1>a1<td>a2<tr><td>b1<td id=c4>b2</table><ul><li id=l1>pan<li id=l2>vino</ul><pre id=e>x  y\n  z</pre><a id=a href='#x'>un enlace largo</a><button id=bt>Botón</button><p id=fl style='cursor:default'>flecha</p><div id=caja>arriba<br><br><br>dentro</div><p id=gira>girado</p><p style='height:3000px'><p id=fin>Fin del todo</p>";
    std::fs::write(d.join("sin.html"), format!("<title>Sin</title>{css}{body}")).unwrap(); std::fs::write(d.join("con.html"), format!("<title>Con</title>{css}<p id=q>quieto</p><textarea id=ta>del campo</textarea>{body}<script>l=[];const say=s=>{{l.push(s);document.title=l.join(' ')}};q.onmousedown=e=>e.preventDefault();document.onclick=e=>{{const s=String(getSelection());say('clic:'+(e.target.id||'')+(s&&'='+s))}};document.addEventListener('mouseup',()=>{{const s=getSelection();if(!s.isCollapsed)say(s.type+s.rangeCount+s.anchorNode.data.length+':'+s)}});document.onkeydown=e=>{{if(e.key=='k'){{navigator.clipboard.writeText('de la web').then(()=>say('ya'),()=>say('no'))}}if(e.key=='j'){{ta.select();say(document.execCommand('copy'))}}if(e.key=='c'&&e.ctrlKey&&window.mio)e.preventDefault()}}</script>")).unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.open(&url_of(&d.join("sin.html")), true); wait(&mut a); let mo = Mods::default(); let sh = Mods { shift: true, ..mo }; let ct = Mods { ctrl: true, ..mo };
    // por dónde cae una letra: `k`, cuántas hay antes en su elemento
    let at = |a: &App, i: &str, k: usize| { let p = page(a); let n = by_id(&p.dom, i); let b = p.lay.b.0.iter().find(|b| b.ty == crate::layout::Ty::Text && p.dom.up(b.node).any(|m| m == n)).unwrap(); let s = p.lay.txt(b.off, b.len); let o = b.off + s.char_indices().nth(k).map_or(s.len() as u32 - 1, |c| c.0 as u32); let [x, y, h] = p.spot(o).unwrap_or_else(|| panic!("{i} {k}: {s:?}")); let t = &a.tabs[a.cur]; ((x + if k >= s.chars().count() { 300. } else { 1. } - t.sx) as i32, (y + h / 2. - t.sy) as i32) };
    let pull = |a: &mut App, f: (i32, i32), t: (i32, i32), m: Mods| { a.press(f.0, f.1, 0, m); a.mouse_move((f.0 + t.0) / 2, (f.1 + t.1) / 2); a.mouse_move(t.0, t.1); a.click(t.0, t.1, 0, m); }; let got = |a: &App| page(a).chosen(); let copied = |a: &mut App| { a.cmds.clear(); a.key(Key::Char('C'), Mods { ctrl: true, ..Mods::default() }); a.cmds.iter().find_map(|c| if let Cmd::Copy(s) = c { Some(s.clone()) } else { None }) };
    let (f, t) = (at(&a, "t", 4), at(&a, "p", 4)); pull(&mut a, f, t, mo); assert_eq!(got(&a), "dos tres\n\nHola"); assert_eq!(copied(&mut a).as_deref(), Some("dos tres\n\nHola"));
    let (f, t) = (at(&a, "p", 4), at(&a, "t", 4)); pull(&mut a, f, t, mo); assert_eq!(got(&a), "dos tres\n\nHola", "al revés, lo mismo"); let e = at(&a, "l1", 2); a.press(e.0, e.1, 0, sh); a.click(e.0, e.1, 0, sh); assert_eq!(got(&a), ",\u{20}mundo grandísimo.\nOtra línea\n\na1\ta2\nb1\tb2\npa".replace("\n\na1", "\n\na1"), "con mayúsculas se alarga, y lo que no se deja no sale");
    let e = at(&a, "e", 0); let t = at(&a, "e", 99); pull(&mut a, e, (t.0, t.1), mo); assert_eq!(got(&a), "x  y\n  z", "tal cual está escrito"); let e = at(&a, "p", 4); a.press(e.0, e.1, 0, mo); a.click(e.0, e.1, 0, mo); assert_eq!((got(&a).as_str(), copied(&mut a)), ("", None), "un clic la quita");
    let cur = |a: &mut App, i: &str| { let q = at(a, i, 1); a.mouse_move(q.0, q.1) }; assert!(["p", "a", "no", "fl"].map(|i| cur(&mut a, i)) == [Cursor::Text, Cursor::Hand, Cursor::Arrow, Cursor::Arrow]);
    let twice = |a: &mut App, q: (i32, i32), n: usize| for _ in 0..n { a.press(q.0, q.1, 0, Mods::default()); a.click(q.0, q.1, 0, Mods::default()); }; let q = at(&a, "p", 1); twice(&mut a, q, 2); assert_eq!(got(&a), "Hola"); twice(&mut a, q, 1); assert_eq!(got(&a), "Hola, mundo grandísimo.", "tres veces, la línea entera");
    let q = at(&a, "no", 2); twice(&mut a, q, 2); let q = at(&a, "bt", 1); pull(&mut a, q, (q.0 + 60, q.1), mo); assert_eq!(got(&a), "Hola, mundo grandísimo.", "ni un botón ni lo que no se deja cambian la selección");
    // un enlace: arrastrar sobre él no lo abre, y un clic sí
    let (f, t) = (at(&a, "a", 3), at(&a, "a", 9)); pull(&mut a, f, t, mo); assert_eq!((got(&a).as_str(), a.tabs[0].url.ends_with("#x")), ("enlace", false)); a.press(f.0, f.1, 0, mo); a.mouse_move(f.0 + 2, f.1); a.click(f.0 + 2, f.1, 0, mo); assert!(a.tabs[0].url.ends_with("#x"), "un poco de temblor sigue siendo un clic");
    // lo movido de sitio, y lo de dentro de una caja con barra
    a.scroll_to(0.); a.ensure(); let (f, t) = (at(&a, "gira", 1), at(&a, "gira", 99)); assert!(f.0 > 200); pull(&mut a, f, t, mo); assert_eq!(got(&a), "irado"); let n = by_id(&page(&a).dom, "caja"); a.tabs[0].page.as_mut().unwrap().roll(n, [0., 60.]); let f = at(&a, "caja", 0); let y = at(&a, "caja", 0).1 + 90; pull(&mut a, (f.0, y), (f.0 + 200, y), mo); assert_eq!(got(&a), "dentro");
    // se vuelve a colocar la página: sigue siendo lo mismo; y lo que ya no está, se olvida
    let q = at(&a, "b", 1); twice(&mut a, q, 2); assert_eq!(got(&a), "mundo"); a.set_size(300, 600); a.ensure(); assert_eq!(got(&a), "mundo"); a.set_size(800, 600); a.ensure(); a.key(Key::Char('A'), ct); let all = got(&a); assert!(all.starts_with("Uno dos tres\n\nHola, mundo") && all.ends_with("\n\nFin del todo") && !all.contains("Esto no"), "{all:?}");
    // con el ratón por debajo de la página, la página va bajando
    let f = at(&a, "p", 0); a.press(f.0, f.1, 0, mo); a.mouse_move(700, 760); let t = Instant::now(); while a.tabs[0].sy < 200. && t.elapsed().as_secs() < 5 { a.run(); a.ensure(); std::thread::sleep(std::time::Duration::from_millis(5)); } assert!(a.tabs[0].sy >= 200.); a.click(700, 760, 0, mo); let sy = a.tabs[0].sy; std::thread::sleep(std::time::Duration::from_millis(80)); a.run(); assert_eq!(a.tabs[0].sy, sy); assert!(got(&a).starts_with("Hola, mundo"));
    // se ve, y buscar también
    let p = a.tabs[0].page.as_mut().unwrap(); p.unselect(); let mut c = Canvas::new(800, 600).unwrap(); let mut pic = |p: &mut Page| { c.fill(0., 0., 800., 600., 0xFFFF_FFFF); paint_page(p, &mut c, 0., 0., 0.); c.px.clone() }; let was = pic(p); assert!(p.select_all()); let sel = pic(p); assert!(sel != was); p.unselect(); assert!(pic(p) == was);
    p.seek("LINEA"); assert_eq!((p.seek.l.len(), p.seek.k), (1, 0), "sin mirar mayúsculas ni acentos"); assert!(pic(p) != was); p.seek("mundo gran"); assert_eq!(p.seek.l.len(), 1, "aunque cambie de letra a la mitad"); p.seek("a"); let n = p.seek.l.len(); assert!(n > 5 && p.seek.k > 0, "empieza por lo que se está viendo"); for _ in 0..=p.seek.k { p.seek_next(true); } assert_eq!(p.seek.k, n - 1); p.seek_next(false); assert_eq!(p.seek.k, 0); p.seek("tres Hola"); assert_eq!(p.seek.l.len(), 0, "dos párrafos no son una frase"); p.seek("esto no"); assert_eq!(p.seek.l.len(), 1); p.seek(""); assert!(pic(p) == was);
    // con guiones: la página se entera, puede impedirlo, y solo copia si la persona acaba de hacer algo
    a.open(&url_of(&d.join("con.html")), true); until(&mut a, "con", |a| page(a).title == "Con"); let (f, t) = (at(&a, "p", 0), at(&a, "p", 4)); pull(&mut a, f, t, mo); until(&mut a, "seleccionado", |a| page(a).title == "Range16:Hola clic:p=Hola"); let i = a.cur; let js = |a: &mut App, s: &str| { let r = Page::js(&mut a.tabs[i].page, |v| v.eval(s).is_ok()); assert_eq!(r, Some(true)); };
    let q = at(&a, "p", 1); a.press(q.0, q.1, 0, mo); a.click(q.0, q.1, 0, mo); until(&mut a, "clic", |a| page(a).title.ends_with("clic:p")); assert_eq!(got(&a), ""); let (f, t) = (at(&a, "a", 3), at(&a, "a", 9)); pull(&mut a, f, t, mo); until(&mut a, "en el enlace", |a| page(a).title.ends_with("clic:a=enlace")); assert!(!a.tabs[i].url.ends_with("#x")); let q = at(&a, "q", 1); pull(&mut a, q, (q.0 + 40, q.1), mo); until(&mut a, "impedido", |a| page(a).title.ends_with("clic:q=enlace")); assert_eq!(got(&a), "enlace", "la página lo ha impedido");
    let copies = |a: &App| a.cmds.iter().filter_map(|c| if let Cmd::Copy(s) = c { Some(s.clone()) } else { None }).collect::<Vec<_>>(); a.cmds.clear(); a.key(Key::Char('K'), mo); until(&mut a, "copia", |a| page(a).title.ends_with("ya")); a.key(Key::Char('J'), mo); until(&mut a, "a la antigua", |a| page(a).title.ends_with("true")); a.run(); assert_eq!(copies(&a), ["de la web", "del campo"]);
    let q = at(&a, "b", 1); twice(&mut a, q, 2); until(&mut a, "palabra", |a| page(a).title.ends_with("mundo")); a.cmds.clear(); a.key(Key::Char('C'), ct); until(&mut a, "copiar", |a| !copies(a).is_empty()); assert_eq!(copies(&a), ["mundo"]); a.cmds.clear(); js(&mut a, "window.mio=1"); a.key(Key::Char('C'), ct); for _ in 0..20 { a.run(); std::thread::sleep(std::time::Duration::from_millis(5)); } assert!(copies(&a).is_empty(), "la página se queda la tecla");
}
/// El título de una tabla, encima o debajo.
#[test]
fn titulo_de_tabla() { let p = t("<style>*{margin:0;padding:0}td,caption{height:40px}</style><table id=t style='border-spacing:0'><caption id=a>a<caption id=b style='caption-side:bottom'>b<tr><td id=c>c</table><p id=f>f"); assert_eq!(["a", "c", "b", "f"].map(|i| p.bx(i)[1]), [0., 40., 80., 120.]); }
/// Buscar en la página: la barra, ir de una a otra, que se vea lo encontrado (también dentro de una caja con barra) y que al cerrar quede seleccionado.
#[test]
fn buscar() {
    let d = dir("buscar"); std::fs::write(d.join("a.html"), "<title>A</title><style>body{margin:0;font:20px/30px sans-serif}#c{height:60px;overflow:auto}</style><p>Una casa<p style='height:3000px'><p>la CASA grande<div id=c><p style='height:900px'>arriba<p>casá honda</div><p style='height:3000px'>").unwrap(); std::fs::write(d.join("b.html"), "<title>B</title>casa").unwrap();
    let mut a = App::new(&d, false); a.set_size(800, 600); a.open(&url_of(&d.join("a.html")), true); wait(&mut a); let mo = Mods::default(); let ct = Mods { ctrl: true, ..mo }; let sees = |a: &App| { let p = page(a); let [_, y, _] = p.spot(p.seek.l[p.seek.k].0).unwrap(); y >= a.tabs[0].sy && y < a.tabs[0].sy + 600. };
    a.cmds.clear(); assert!(a.shortcut(Key::Char('F'), ct)); assert!(a.cmds.iter().any(|c| matches!(c, Cmd::Edit(Some(_))))); a.edit_text("casa".into()); a.run(); assert_eq!((a.found, a.tabs[0].sy), ((3, 1), 0.)); a.shortcut(Key::Enter, mo); a.run(); assert!(a.found == (3, 2) && a.tabs[0].sy > 2000. && sees(&a), "{:?} {} {:?}", a.found, a.tabs[0].sy, page(&a).seek.l.iter().map(|h| page(&a).spot(h.0)).collect::<Vec<_>>());
    a.shortcut(Key::F3, mo); a.run(); let c = page(&a).lay.pos(by_id(&page(&a).dom, "c")).unwrap(); let p = page(&a); let y = p.spot(p.seek.l[2].0).unwrap()[1]; assert!(a.found == (3, 3) && sees(&a) && y > c[1] && y < c[1] + c[3], "{y} {c:?}"); a.shortcut(Key::F3, Mods { shift: true, ..mo }); a.run(); assert_eq!(a.found, (3, 2));
    a.edit_text("cas".into()); a.run(); assert_eq!(a.found, (3, 1), "desde donde se empezó a buscar"); a.edit_text("casa gr".into()); a.run(); assert_eq!(a.found, (1, 1)); let n = |a: &mut App| { let mut n = 0u64; a.paint_rows([0, 60], &mut |c, _, h| n += c.px[..(c.w * h) as usize].iter().filter(|p| **p & 0xFF_FFFF == 0x2C_2E33).count() as u64); n }; assert!(n(&mut a) > 9000, "la barra se ve"); a.shortcut(Key::Esc, mo); a.run(); assert!(n(&mut a) == 0 && page(&a).chosen() == "CASA gr" && page(&a).seek.l.is_empty()); assert!(!a.shortcut(Key::Esc, mo));
    a.shortcut(Key::Char('F'), ct); a.run(); assert_eq!(a.found, (1, 1), "se acuerda de lo último"); a.navigate(0, &url_of(&d.join("b.html")), vec![], true); wait(&mut a); a.run(); assert!(n(&mut a) == 0 && page(&a).seek.l.is_empty());
}
/// El botón de extensiones, el historial y las descargas no se repiten: si ya están en una pestaña, se va a ella.
#[test] fn paginas_propias_una_vez() {
    let mut a = App::new(&dir("una_vez"), false); a.set_size(1000, 700); a.open("about:inicio", true); let at = |a: &App| (a.tabs.len(), a.cur, a.tabs[a.cur].url.clone()); let (x, y) = (a.bar_w() - 10, a.chrome_h() - 10); let is = |n, c, u: &str| (n, c, u.to_string());
    for _ in 0..3 { a.chrome_click(x, y, false); assert_eq!(at(&a), is(2, 1, "about:extensiones")); } a.select(0); a.chrome_click(x, y, false); assert_eq!(at(&a), is(2, 1, "about:extensiones"));
    let ctrl = Mods { ctrl: true, ..Default::default() }; for (k, u) in [('H', "about:historial"), ('J', "about:descargas")] { let n = a.tabs.len(); for _ in 0..2 { a.shortcut(Key::Char(k), ctrl); assert_eq!((a.tabs.len(), a.tabs[a.cur].url.as_str()), (n + 1, u)); a.select(0); } }
    // cerrada, vuelve a abrirse; y una pestaña nueva sigue siendo nueva
    a.chrome_click(x, y, false); let i = a.cur; a.close(i); a.chrome_click(x, y, false); assert_eq!((a.tabs.len(), a.tabs[a.cur].url.as_str()), (4, "about:extensiones")); a.shortcut(Key::Char('T'), ctrl); assert_eq!(a.tabs.len(), 5);
}
#[test]
fn contenedores() {
    let css = "body{margin:0}.c{container:caja/inline-size;padding:0 10px}.b{height:1px}@container (min-width:300px){.b{height:20px}}@container caja (width >= 500px){.b{height:30px}}@container otra (width > 1px){.b{height:99px}}@container (min-width:300px) and (max-width:400px){@media (min-width:1px){.b{width:50cqw}}}@container style(--tono: vivo){.b{opacity:.5}}";
    let x = t(&format!("<style>{css}</style><div class=c style=width:200px><p class=b id=a></div><div class=c style='width:320px;--tono:vivo'><p class=b id=b></div><div class=c id=g><p class=b id=c><div style=width:350px><div class=c><p class=b id=d></div></div></div>"));
    assert_eq!(["a", "b", "c", "d"].map(|i| x.bx(i)[3]), [1., 20., 30., 20.]); assert_eq!(x.bx("b")[2], 160.); assert_eq!((x.st("b").op, x.st("a").op), (0.5, 1.));
    let v = t("<style>@property --a{syntax:'*';inherits:false;initial-value:3px}@property --b{syntax:'*';inherits:true;initial-value:4px}#p{--a:8px;--b:9px}p{width:var(--a);height:var(--b)}#z{--b:initial}</style><div id=p><p id=x><p id=y style=--a:5px><p id=z></div><p id=w>"); assert_eq!(["x", "y", "z", "w"].map(|i| (v.bx(i)[2], v.bx(i)[3])), [(3., 9.), (5., 9.), (3., 4.), (3., 4.)]);
}
#[test] fn valores_pegados() {
    let f = |s: &str| String::from_utf8(crate::css::apart(s.as_bytes()).into_owned()).unwrap();
    assert_eq!(f("var(--a)minmax(0,1fr)"), "var(--a) minmax(0,1fr)"); assert_eq!(f("url(a(b)no-repeat"), "url(a(b) no-repeat"); assert_eq!(f("\"a)b\" attr(x)\"c\""), "\"a)b\" attr(x)\"c\""); assert_eq!(f("url()red"), "url() red"); assert_eq!(f("calc(1px)"), "calc(1px)");
}

/// Una letra con los contornos en `CFF `, hecha a mano: un cuadrado de 500 a partir de (100, 0).
#[test] fn letra_cff() {
    let ix = |l: &[&[u8]]| { let mut o = (l.len() as u16).to_be_bytes().to_vec(); if l.is_empty() { return o; } o.push(1); let mut a = 1u8; o.push(a); for x in l { a += x.len() as u8; o.push(a); } for x in l { o.extend_from_slice(x); } o };
    let n = |v: i16| { let b = v.to_be_bytes(); [28, b[0], b[1]] }; let sq = [&n(100)[..], &n(0), &[21], &n(500), &[6], &n(500), &[7], &n(-500), &[6, 14]].concat();
    let top = |at: i16| ix(&[&[&n(at)[..], &[17]].concat()]); let head = [&[1, 0, 4, 1][..], &ix(&[b"A"])].concat(); let tail = [ix(&[]), ix(&[])].concat(); let at = head.len() + top(0).len() + tail.len(); let cff = [head, top(at as i16), tail, ix(&[&[14], &sq])].concat();
    let mut hd = vec![0; 54]; hd[18..20].copy_from_slice(&1000u16.to_be_bytes()); let mut hh = vec![0; 36]; hh[35] = 1; let cmap = [&[0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12][..], &[0, 6, 0, 12, 0, 0, 0, 65, 0, 1, 0, 1]].concat();
    let l: [(&[u8; 4], &[u8]); 6] = [(b"CFF ", &cff), (b"cmap", &cmap), (b"head", &hd), (b"hhea", &hh), (b"hmtx", &[2, 88, 0, 0]), (b"maxp", &[0, 0, 80, 0, 0, 2])];
    let mut b = b"OTTO".to_vec(); b.extend([0, 6, 0, 0, 0, 0, 0, 0]); let mut at = 12 + 6 * 16; for (t, d) in &l { b.extend_from_slice(*t); b.extend([0; 4]); b.extend((at as u32).to_be_bytes()); b.extend((d.len() as u32).to_be_bytes()); at += d.len(); } for (_, d) in &l { b.extend_from_slice(d); }
    let face = |b: &[u8]| ttf::Face::new(ttf::Blob::Web(std::rc::Rc::new(crate::woff::open(b).unwrap())), 0, 0); let f = face(&b).unwrap(); let mut o = vec![]; f.outline(1, 1000., 0., 0., &mut o); assert_eq!(o.len(), 1); let (x, y): (Vec<f32>, Vec<f32>) = o[0].iter().copied().unzip(); let far = |v: &[f32]| (v.iter().fold(9e9f32, |a, &b| a.min(b)).round(), v.iter().fold(-9e9f32, |a, &b| a.max(b)).round()); assert_eq!((far(&x), far(&y)), ((100., 600.), (-500., 0.)));
    let d = f.draw(1, &ttf::Cut { px: 20., sub: 0., bold: false, slant: false, lcd: false }).unwrap(); assert!((10..=11).contains(&d.w) && (10..=11).contains(&d.h) && d.a.iter().filter(|&&v| v == 255).count() > 200, "{} {}", d.w, d.h);
    // cada byte cambiado y cada corte: puede salir una letra rara, nunca un fallo ni una espera
    let t0 = Instant::now(); let try_it = |b: &[u8]| if let Some(w) = crate::woff::open(b) { if let Some(f) = ttf::Face::new(ttf::Blob::Web(std::rc::Rc::new(w)), 0, 0) { for g in [0, 1, 2, 65535] { let mut o = vec![]; f.outline(g, 1000., 0., 0., &mut o); f.draw(g, &ttf::Cut { px: 20., sub: 0.5, bold: true, slant: true, lcd: true }); } } };
    for i in 0..b.len() { try_it(&b[..i]); for v in [0, 1, 0x7f, 0x80, 0xff, 10, 29, 14] { let mut r = b.clone(); r[i] = v; try_it(&r); } } assert!(t0.elapsed().as_secs() < 20, "{:?}", t0.elapsed());
    let cut = [b"CFF ".as_slice(), b"CFF2"]; let bad = b.windows(4).position(|w| w == cut[0]).unwrap(); b[bad..bad + 4].copy_from_slice(cut[1]); assert!(face(&b).is_none());   // sin contornos que se sepan leer, sale la de repuesto
}
/// Una caja de cristal emborrona lo que tiene debajo, solo dentro de sus esquinas, y da igual por dónde caigan las tiras.
#[test]
fn cristal() {
    let page = |g: &str| format!("<style>*{{margin:0}}body{{height:900px;background:linear-gradient(90deg,#f00 200px,#00f 200px)}}#g{{position:fixed;left:100px;top:150px;width:200px;height:300px;border-radius:40px;{g}}}</style><div id=g></div>");
    let shot = |g: &str| { let mut a = App::new(&dir("cristal"), true); a.resize(400, 400, 600); a.open("about:inicio", true); a.tabs[0].page = Some(Box::new(Page::new("https://a.com/", page(g).into_bytes(), Env { vh: 600., ..env(400., 1.) }))); let mut o = vec![0u32; 400 * 600]; a.paint_rows([0, 600], &mut |c, y, n| o[y as usize * 400..][..n as usize * 400].copy_from_slice(&c.px[..n as usize * 400])); o.iter_mut().for_each(|p| *p &= 0xFF_FFFF); o };
    let (a, b) = (shot(""), shot("-webkit-backdrop-filter:blur(10px)")); let at = |v: &[u32], x: usize, y: usize| v[y * 400 + x]; assert_eq!((at(&a, 199, 300), at(&a, 200, 300)), (0xFF_0000, 0x0000_00FF));
    for y in [152, 191, 192, 300, 383, 384, 448] { let p = at(&b, 200, y); let (r, l) = (p >> 16, p & 255); assert!(r.abs_diff(127) < 14 && l.abs_diff(127) < 14, "{y}: {p:x}"); assert_eq!((at(&b, 195, y), at(&b, 205, y)), (at(&b, 195, 300), at(&b, 205, 300)), "{y}"); }
    for (x, y) in [(199, 140), (199, 460), (101, 151), (298, 448), (90, 300)] { assert_eq!(at(&a, x, y), at(&b, x, y), "{x} {y}"); } assert_eq!(at(&shot("backdrop-filter:invert(1)"), 150, 300), 0x00_FFFF);
}
