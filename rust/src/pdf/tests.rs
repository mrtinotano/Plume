//! Pruebas del lector de PDF: archivos fabricados aquí, sanos, rotos y con mala idea.
use super::*;
use std::sync::atomic::AtomicBool;

/// Para comparar con otros lectores: `NAV_PDF` es una lista de `archivo|página|ancho|alto|imagen|texto`.
#[test] #[ignore] fn muestras() {
    let l = std::fs::read_to_string(std::env::var("NAV_PDF").unwrap()).unwrap(); let mut last = (String::new(), None); let shelf = draw::Shelf::default(); let mut shelf = shelf;
    for l in l.lines() {
        let f: Vec<&str> = l.split('|').collect(); let t = std::time::Instant::now(); if last.0 != f[0] { shelf = draw::Shelf::default(); last = (f[0].into(), Doc::open(std::fs::read(f[0]).unwrap(), b"").map_err(|e| println!("{l}: {:?}", e.0)).ok()); } let Some(d) = &last.1 else { continue }; let open = t.elapsed(); let n = |i: usize| f[i].parse::<usize>().unwrap();
        let t = std::time::Instant::now(); let o = draw::page(d, &shelf, n(1), n(2), n(3), true, &AtomicBool::new(false)); println!("{} p{} de {}: abrir {open:?}, pintar {:?}, {} letras, {} enlaces", f[0], f[1], d.pages.len(), t.elapsed(), o.marks.len(), o.links.len());
        if let Some(p) = o.pic { let b: Vec<u8> = p.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect(); std::fs::write(f[4], b).unwrap(); } if let Some(t) = f.get(5) { std::fs::write(t, o.marks.iter().map(|m| format!("{:?} {:.1},{:.1} {:.1},{:.1} {:.1}\n", m.text, m.a.0, m.a.1, m.z.0, m.z.1, m.size)).collect::<String>()).unwrap(); }
    }
}

/// Un archivo con esos objetos (el 1 es el catálogo) y su índice de siempre.
fn made(l: &[&str]) -> Vec<u8> {
    let mut o = b"%PDF-1.7\n".to_vec(); let mut at = vec![]; for (i, s) in l.iter().enumerate() { at.push(o.len()); o.extend(format!("{} 0 obj\n{s}\nendobj\n", i + 1).bytes()); }
    let x = o.len(); o.extend(format!("xref\n0 {}\n0000000000 65535 f \n", l.len() + 1).bytes()); for a in at { o.extend(format!("{a:010} 00000 n \n").bytes()); } o.extend(format!("trailer\n<</Size {}/Root 1 0 R/Info<</Title(Hoja \\(1\\))>>>>\nstartxref\n{x}\n%%EOF\n", l.len() + 1).bytes()); o
}
fn stream(d: &str, s: &str) -> String { format!("<<{d}/Length {}>>stream\n{s}\nendstream", s.len()) }
/// Dos páginas: un cuadro rojo y «Hola mundo» en la primera, con un enlace a la segunda, que está girada y dice «Adiós».
fn two() -> Vec<String> {
    vec!["<</Type/Catalog/Pages 2 0 R>>".into(), "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2/MediaBox[0 0 200 100]/Resources<</Font<</F 7 0 R>>>>>>".into(),
        "<</Type/Page/Parent 2 0 R/Contents 5 0 R/Annots[<</Subtype/Link/Rect[10 10 50 30]/Dest[4 0 R/XYZ 0 60 0]>><</Subtype/Link/Rect[60 10 90 30]/A<</S/URI/URI(https://uno.example/x)>>>><</Subtype/Link/Rect[0 0 9 9]/A<</S/URI/URI(javascript:alert\\(1\\))>>>>]>>".into(), "<</Type/Page/Parent 2 0 R/Rotate 90/Contents 6 0 R>>".into(),
        stream("", "1 0 0 rg 150 50 40 40 re f 0 g BT /F 20 Tf 10 60 Td (Hola mundo) Tj ET"), stream("", "BT /F 20 Tf 10 60 Td (Adi\\363s) Tj ET"), "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".into()]
}
fn pdf(l: &[String]) -> Vec<u8> { made(&l.iter().map(|s| &s[..]).collect::<Vec<_>>()) }
fn seen(d: &Doc, n: usize, w: usize, h: usize) -> (Vec<u32>, String, Vec<draw::Link>) { let o = draw::page(d, &Default::default(), n, w, h, true, &AtomicBool::new(false)); (o.pic.map_or(vec![], |p| p.px.clone()), view::texts(o.marks), o.links) }
fn open(b: Vec<u8>) -> Doc { Doc::open(b, b"").map_err(|e| e.0).unwrap() }

#[test] fn dibuja_y_lee_una_pagina() {
    let d = open(pdf(&two())); assert_eq!(d.pages.len(), 2); let (px, t, l) = seen(&d, 0, 400, 200); assert_eq!(t, "Hola mundo"); assert_eq!((px[50 * 400 + 340], px[50 * 400 + 290], px[190 * 400 + 390]), (0xFFFF_0000, 0xFFFF_FFFF, 0xFFFF_FFFF)); assert!((0..100).any(|x| px[70 * 400 + 20 + x] & 0xFF < 80));
    assert_eq!((l[0].r, &l[0].to, &l[1].to), ([20., 140., 100., 180.], &draw::Go::Page(1, Some(60.)), &draw::Go::Web("https://uno.example/x".into()))); assert_eq!(seen(&d, 1, 100, 200).1, "Adiós"); assert_eq!(d.words(d.top.get("Info").dict().unwrap().get("Title")), "Hoja (1)");
}
/// El índice puede faltar, estar mal, ir en un flujo con los objetos dentro de otro, o haber basura delante: la página es la misma.
#[test] fn se_apana_con_archivos_estropeados() {
    let b = pdf(&two()); let want = seen(&open(b.clone()), 0, 200, 100).0; let same = |b: Vec<u8>, what: &str| { let d = open(b); assert_eq!(d.pages.len(), 2, "{what}"); assert!(seen(&d, 0, 200, 100).0 == want, "{what}"); }; let at = |s: &[u8]| b.windows(s.len()).rposition(|w| w == s).unwrap();
    same(b[..at(b"xref\n0")].to_vec(), "sin índice"); same([b"HTTP basura\r\n\r\n", &b[..]].concat(), "basura delante"); let mut x = b.clone(); let k = at(b"startxref\n") + 10; x[k] = b'9'; same(x, "índice en otro sitio"); let mut x = b.clone(); for i in at(b"xref\n0") + 30..at(b"trailer") { if x[i].is_ascii_digit() { x[i] = b'7'; } } same(x, "índice mal");
    let l = two(); let (mut head, mut all) = (String::new(), String::new()); for i in [0, 1, 2, 3, 6] { head += &format!("{} {} ", i + 1, all.len()); all += &l[i]; all.push('\n'); } let pack = stream(&format!("/Type/ObjStm/N 5/First {}", head.len()), &(head + &all));
    let mut o = b"%PDF-1.7\n".to_vec(); let mut put = |n: u32, s: &str| { let a = o.len(); o.extend(format!("{n} 0 obj\n{s}\nendobj\n").bytes()); a }; let (c5, c6, c8) = (put(5, &l[4]), put(6, &l[5]), put(8, &pack)); let c9 = o.len();
    let mut rows = String::new(); for (t, a, g) in [(0, 0, 0), (2, 8, 0), (2, 8, 1), (2, 8, 2), (2, 8, 3), (1, c5, 0), (1, c6, 0), (2, 8, 4), (1, c8, 0), (1, c9, 0)] { rows += &format!("{t:02x}{a:04x}{g:02x}"); }
    o.extend(format!("9 0 obj\n{}\nendobj\nstartxref\n{c9}\n%%EOF", stream("/Type/XRef/Size 10/W[1 2 1]/Root 1 0 R/Filter/ASCIIHexDecode", &(rows + ">"))).bytes()); same(o, "índice en un flujo");
}
/// Archivos hechos para colgar o tirar el lector: contesta algo, y pronto.
#[test] fn con_mala_idea() {
    let t = std::time::Instant::now(); let page = |res: &str, c: &str, more: &[&str]| { let c = stream("", c); let p = format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 99 99]/Contents 4 0 R/Resources<<{res}>>>>"); let mut l = vec!["<</Pages 2 0 R>>", "<</Kids[3 0 R]/Count 1>>", &p, &c]; l.extend(more); made(&l) }; let run = |b: Vec<u8>| if let Ok(d) = Doc::open(b, b"") { for n in 0..d.pages.len().min(3) { seen(&d, n, 99, 99); } };
    run(made(&["<</Pages 2 0 R>>", "<</Kids[2 0 R 2 0 R 1 0 R]/Count 999999999>>"])); run(made(&["1 0 R", "2 0 R"])); run(made(&["<</Pages 3 0 R>>", "[3 0 R]", "<</Kids 2 0 R>>"]));   // vueltas
    run(page("/XObject<</X 5 0 R>>", "/X Do /X Do", &[&stream("/Subtype/Form/BBox[0 0 9 9]/Resources<</XObject<</X 5 0 R>>>>", "/X Do /X Do /X Do")])); run(page("/Pattern<</P 5 0 R>>", "/Pattern cs /P scn 0 0 99 99 re f", &[&stream("/PatternType 1/PaintType 1/BBox[0 0 1 1]/XStep 0.0001/YStep 1e-9/Resources<</Pattern<</P 5 0 R>>>>", "/Pattern cs /P scn 0 0 9 9 re f")]));
    run(page("/Font<</F 5 0 R>>", "BT /F 9 Tf (aaaa) Tj ET", &["<</Subtype/Type3/FontBBox[0 0 1 1]/FontMatrix[1 0 0 1 0 0]/FirstChar 97/LastChar 97/Widths[1]/Encoding<</Differences[97/a]>>/CharProcs<</a 6 0 R>>/Resources<</Font<</F 5 0 R>>>>>>", &stream("", "BT /F 9 Tf (aaaa) Tj ET")]));
    for (w, h, f) in [("99999999", "99999999", ""), ("-5", "4", ""), ("60000", "60000", "/Filter/CCITTFaxDecode"), ("60000", "60000", "/Filter/JBIG2Decode"), ("1", "4000000000", "/Filter/DCTDecode"), ("40000", "40000", "/Filter/JPXDecode"), ("9", "9", "/Filter[/FlateDecode/FlateDecode/LZWDecode/ASCII85Decode]")] { run(page("/XObject<</X 5 0 R>>", "9 0 0 9 0 0 cm /X Do", &[&stream(&format!("/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8/ColorSpace/DeviceRGB{f}"), "abc")])); }
    run(page("", &"[".repeat(200_000), &[])); run(page("", &"q ".repeat(300_000), &[])); run(page("", &"<<".repeat(200_000), &[])); run(page("", "0 0 m 1e38 1e38 l 1e-38 w S 1e30 0 0 1e30 0 0 cm 0 0 9 9 re B NaN inf - . -- re f [0 0 0] 0 d 0 0 m 9e9 0 l S [1e-9] 0 d 0 0 m 9 9 l S", &[])); run(made(&[&"[".repeat(300_000)])); run(b"%PDF-1.4\nstartxref\n0\n%%EOF".to_vec()); run(vec![]);
    run(page("/Shading<</S<</ShadingType 1/ColorSpace/DeviceRGB/Function 5 0 R>>>>", "/S sh", &[&stream("/FunctionType 4/Domain[0 1 0 1]/Range[0 1 0 1 0 1]", &"{".repeat(100_000))])); run(page("/ColorSpace<</C 5 0 R>>", "/C cs 1 sc 0 0 9 9 re f", &["[/Indexed 5 0 R 255 5 0 R]"])); run(page("/ColorSpace<</C 5 0 R>>", "/C cs 1 sc 0 0 9 9 re f", &["[/Separation/a 5 0 R<</FunctionType 3/Functions[6 0 R]/Bounds[]/Encode[0 1]/Domain[0 1]>>]", "<</FunctionType 3/Functions[6 0 R]/Bounds[]/Encode[0 1]/Domain[0 1]>>"]));
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}
/// Con cualquier byte cambiado, cortado o repetido, ni se cae ni se cuelga.
#[test] fn estropeado_al_azar() {
    let b = pdf(&two()); let mut r = 1u64; let mut next = move |n: usize| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (r >> 33) as usize % n }; let mut good = 0;
    for _ in 0..400 { let mut x = b.clone(); for _ in 0..1 + next(12) { let (i, k) = (next(x.len()), next(30)); match next(5) { 0 => x[i] = next(256) as u8, 1 => x[i] = b"0123456789<>[]()/ R"[next(19)], 2 => { let e = (i + k).min(x.len()); x.drain(i..e); } 3 => { let c = x[i..(i + k).min(x.len())].to_vec(); let j = next(x.len()); x.splice(j..j, c); } _ => x[i] ^= 1 << next(8) } if x.is_empty() { x.push(0); } } if let Ok(d) = Doc::open(x, b"") { good += 1; for n in 0..d.pages.len().min(3) { seen(&d, n, 60, 30); } } } assert!(good > 200, "{good}");
}
/// Lo mismo a lo grande, a mano: `NAV_PDF`, lista de archivos; `NAV_AZAR`, semilla, segundos y dónde dejar los que den guerra.
#[test] #[ignore] fn azar() {
    let l: Vec<(String, Vec<u8>)> = std::fs::read_to_string(std::env::var("NAV_PDF").unwrap()).unwrap().lines().map(|f| (f.to_string(), std::fs::read(f).unwrap())).collect(); let how = std::env::var("NAV_AZAR").unwrap(); let how: Vec<&str> = how.split('|').collect(); let mut r = how[0].parse::<u64>().unwrap() * 2 + 1; let mut next = move |n: usize| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (r >> 33) as usize % n.max(1) };
    let (t, long) = (std::time::Instant::now(), how[1].parse::<u64>().unwrap()); let (mut n, mut good, mut bad, mut worst) = (0, 0, 0, 0u128); while t.elapsed().as_secs() < long {
        let (name, b) = &l[next(l.len())]; let mut x = b.clone(); for _ in 0..1 + next(15) { if x.len() < 40 { break; } let (i, k) = (next(x.len()), next(40)); let e = (i + k).min(x.len()); match next(7) { 0 | 1 => x[i] = next(256) as u8, 2 => x[i] = b"0123456789<>[]()/ R-."[next(21)], 3 => { x.drain(i..e); } 4 => { let c = x[i..e].to_vec(); let j = next(x.len()); x.splice(j..j, c); } 5 => for q in &mut x[i..(i + 4).min(b.len().min(e.max(i + 1)))] { *q = 255; }, _ => x[i] ^= 1 << next(8) } }
        let f = format!("{}/azar_{}_{n}.pdf", how[2], how[0]); std::fs::write(&f, &x).unwrap(); let s = std::time::Instant::now(); let r = std::panic::catch_unwind(|| { let Ok(d) = Doc::open(x, b"") else { return 0 }; for _ in 0..2 { let p = (s.elapsed().subsec_nanos() as usize) % d.pages.len().max(1); if d.pages.len() > p { seen(&d, p, 300, 400); } } 1 }); n += 1; let ms = s.elapsed().as_millis(); worst = worst.max(ms); good += r.as_ref().map_or(0, |g| *g); if r.is_err() || ms > 8000 { bad += 1; println!("MALO {f} {ms} ms {name} {}", r.is_err()); } else { let _ = std::fs::remove_file(&f); }
    } println!("AZAR {n} probados, {good} abiertos, {bad} malos, el más lento {worst} ms");
}
/// El archivo que presta el lanzador se lee las veces que haga falta, con el nombre que tenga; ningún otro.
#[test] fn prestado() {
    use crate::net; let f = std::env::temp_dir().join(format!("nav {} 100%25 de C#.pdf", std::process::id())); std::fs::write(&f, b"%PDF-hola").unwrap(); let p = f.to_string_lossy().into_owned(); *net::LENT.lock().unwrap() = Some((p.clone(), std::fs::File::open(&f).unwrap()));
    let u = if cfg!(windows) { format!("file:///{}", p.replace('%', "%25").replace('#', "%23")) } else { format!("file://{}", p.replace('%', "%25").replace('#', "%23")) }; let u = net::parse(u.as_bytes()).unwrap(); let at = String::from_utf8(net::unpct(u.path.as_bytes()).to_vec()).unwrap();
    for _ in 0..2 { assert_eq!(net::lent(&at).as_deref(), Some(&b"%PDF-hola"[..])); } assert_eq!(net::lent("C:/Windows/win.ini"), None); *net::LENT.lock().unwrap() = None; assert_eq!(net::lent(&at), None); let _ = std::fs::remove_file(&f);
}
/// Los que van metidos en una página, con cualquiera de las tres etiquetas, y lo que no es un PDF, no.
#[test] fn incrustados() {
    let d = crate::html::parse(b"<embed src=a.PDF?x=1 width=9>uno<object data=b type='application/pdf'><p>dos<iframe src=c></iframe></object>tres<object data=d.swf><b>cuatro</b></object><embed src=e.swf>cinco".to_vec(), "https://uno.example/").dom;
    assert_eq!(d.all(crate::html::DOC).filter(|&n| crate::is!(d.n[n].tag, "iframe")).map(|n| d.attr(n, crate::a!("src")).to_vec()).collect::<Vec<_>>(), [b"a.PDF?x=1".to_vec(), b"b".to_vec()]); assert_eq!(d.kids(d.body).filter(|&n| d.n[n].tag == 0).map(|n| String::from_utf8(d.text_of(n)).unwrap()).collect::<Vec<_>>(), ["uno", "tres", "cinco"]);
}
/// Las letras sueltas se juntan en líneas: con los huecos que no lleva el archivo, y sin mezclar renglones.
#[test] fn letras_en_lineas() {
    let m = |s: &str, x: f32, y: f32| draw::Mark { text: s.into(), a: (x, y), z: (x + 5., y), size: 10. }; let l = view::texts(vec![m("a", 0., 0.), m("b", 5., 0.), m("c", 13., 0.), m(" ", 18., 0.), m("\u{FB01}", 23., 1.), m("d", 0., 12.), m(" ", 5., 12.), m("e", 90., 40.)]); assert_eq!(l, "ab c fi\nd\ne");
}
/// En una pestaña: la primera página, las letras encima, los enlaces, buscar en las dos, copiar todo y el zoom.
#[test] fn en_una_pestana() {
    use crate::app::App; let dir = std::env::temp_dir().join(format!("nav_pdf_{}", std::process::id())); let _ = std::fs::create_dir_all(&dir); let mut a = App::new(&dir, false); a.set_size(800, 600); let url = "https://uno.example/hoja.pdf"; a.test_page(url, "application/pdf", pdf(&two()));
    let until = |a: &mut App, what: &str, f: &dyn Fn(&mut App) -> bool| { let t = std::time::Instant::now(); while !f(a) { a.run(); assert!(t.elapsed().as_secs() < 20, "{what}"); std::thread::sleep(std::time::Duration::from_millis(2)); } }; let text = |a: &mut App| { a.ensure(); a.test_text() };
    until(&mut a, "las dos páginas", &|a| { let t = text(a); t.contains("Hola mundo") && t.contains("Adiós") }); assert!(a.test_title().starts_with("Hoja (1)"));
    assert_eq!(a.test_links(), ["#page=2&top=0.0000", "https://uno.example/x"]); a.test_find("ADIOS"); until(&mut a, "la encuentra", &|a| a.test_found() == (1, 1)); a.test_find("o"); until(&mut a, "las tres", &|a| a.test_found().0 == 3); assert_eq!(a.test_copy(), "Hola mundo\n\nAdiós"); let [x, w, vw] = a.test_big(); assert!(w > vw && x == ((w - vw) / 2.).round(), "{x} {w} {vw}"); let _ = std::fs::remove_dir_all(&dir);
}
