//! Ataques: lo que intentaría una web maliciosa, y que no le salga.
use super::*;
use crate::js::tests::ev;
use crate::net::Response;
use crate::tests::{answer, dir, server, until};

/// Pone una página como si acabara de llegar de internet, sin pedirla.
pub(super) fn land(a: &mut App, url: &str, heads: &[(&str, &str)], body: &str) {
    if a.tabs.is_empty() { a.open("about:inicio", true); } let t = &mut a.tabs[a.cur]; t.gen_ += 1; t.next = None; t.led = false; let get = |k: &str, d: &str| heads.iter().find(|h| h.0 == k).map_or(d.to_string(), |h| h.1.to_string());
    let r = Response { req: Request { url: url.into(), tab: t.id, page_gen: t.gen_, ..Default::default() }, url: url.into(), ctype: get("content-type", "text/html"), body: format!("{body}{}", if body.contains("<script") { "" } else { "<script>0</script>" }).into(), status: 200, heads: heads.iter().map(|h| (h.0.into(), h.1.into())).collect(), ..Default::default() }; a.test_response(r); a.run();
}
pub(super) fn js(a: &mut App, s: &str) -> String { let i = a.cur; let r = Page::js(&mut a.tabs[i].page, |v| ev(v, s)).unwrap_or("sin motor".into()); a.run(); r }
pub(super) fn spend(a: &mut App, ms: u64) { let t = Instant::now(); while t.elapsed() < Duration::from_millis(ms) { a.on_net(); a.run(); std::thread::sleep(Duration::from_millis(2)); } }
pub(super) fn app(name: &str) -> App { let mut a = App::new(&dir(name), false); a.set_size(800, 600); a }
pub(super) fn title(a: &App) -> &str { a.tabs[a.cur].page.as_ref().map_or("", |p| &p.title) }
fn bar(a: &mut App) -> String { a.cmds.clear(); a.show_url(); a.cmds.iter().find_map(|c| if let Cmd::Addr(s) = c { Some(s.clone()) } else { None }).unwrap() }

/// Hacerse pasar por otra web en la barra de direcciones.
#[test] fn ataque_suplantar() {
    let mut a = app("ataque_barra"); land(&mut a, "https://malo.invalid/", &[], "<title>Malo</title>");
    // pide otra web que no contesta: hasta que llegue, la barra sigue diciendo la verdad
    js(&mut a, "location.href = 'https://banco.invalid/'; 0"); assert!(a.tabs[0].loading); assert_eq!((bar(&mut a), a.tabs[0].name().to_string()), ("https://malo.invalid/".into(), "Malo".into()));
    // ni al detenerla ni cambiando la dirección a mano
    a.stop(); assert_eq!(a.tabs[0].url, "https://malo.invalid/"); assert_eq!(js(&mut a, "try { history.pushState(0, '', 'https://banco.invalid/x'); 'entra' } catch (e) { e.name }"), "SecurityError"); js(&mut a, "history.pushState(0, '', '/otra'); 0"); assert_eq!(bar(&mut a), "https://malo.invalid/otra"); a.stop(); assert_eq!(a.tabs[0].url, "https://malo.invalid/otra");
    // una página sin sitio propio tampoco puede ponerse una dirección
    land(&mut a, "data:text/html,<p>x", &[], "<p>1"); assert_eq!(js(&mut a, "try { history.replaceState(0, '', 'data:text/html,banco'); 'entra' } catch (e) { e.name }"), "SecurityError");
    // letras invisibles o que dan la vuelta al texto, y webs sin cifrar
    land(&mut a, "https://malo.invalid/#\u{202E}moc.ocnab\u{200B}", &[], "x"); assert_eq!(bar(&mut a), "https://malo.invalid/#%202Emoc.ocnab%200B"); assert_eq!(a.seal, 1); land(&mut a, "http://malo.invalid/", &[], "x"); a.show_url(); assert_eq!(a.seal, 2);
    // el candado, solo con la página cifrada ya delante: ni mientras se va a ella, ni si no ha llegado a cargar, ni en las del navegador
    land(&mut a, "https://uno.invalid/", &[], "x"); a.show_url(); assert_eq!(a.seal, 1); let i = a.cur; a.navigate(i, "https://dos.invalid/", vec![], true); assert_eq!((bar(&mut a).as_str(), a.seal), ("https://dos.invalid/", 0)); let t = &a.tabs[i]; let r = crate::net::Response { req: crate::net::Request { url: "https://dos.invalid/".into(), tab: t.id, page_gen: t.gen_, ..Default::default() }, url: "https://dos.invalid/".into(), error: "Conexión no segura".into(), ..Default::default() }; a.test_response(r); a.show_url(); assert_eq!(a.seal, 0); a.open("about:ajustes", true); a.show_url(); assert_eq!(a.seal, 0); a.close(a.cur);
    // un nombre larguísimo que empieza como el del banco: se ve el final, que es de quién es; entera, al ir a escribir
    let u = format!("https://www.banco.example.{}malo.invalid/entrar", "cuenta.segura.".repeat(14)); land(&mut a, &u, &[], "x"); let (all, fit) = (bar(&mut a), a.addr_fit(&u)); assert_eq!(all, u); assert!(fit.starts_with("https://…") && fit.ends_with("segura.malo.invalid/entrar") && !fit.contains("banco"), "{fit}"); let ([_, _, w, _], f) = a.addr_box(); assert!(f.width(fit.trim_end_matches("/entrar")) <= w as f32);
    assert_eq!((a.addr_turn(&fit, true), a.addr_turn(&u, false), a.addr_turn("lo que escribe", true), a.addr_turn("lo que escribe", false)), (Some(u.clone()), Some(fit), None, None)); let short = format!("https://uno.invalid/{}", "x".repeat(400)); land(&mut a, &short, &[], "x"); assert_eq!((a.addr_fit(&short), a.addr_turn(&short, false)), (short, None));
}
/// Desde una web de internet, entrar en el equipo o en la red de casa.
#[test] fn ataque_red_de_casa() {
    let (port, seen) = server(|_| answer("Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Private-Network: true\r\nContent-Type: text/html\r\n", "<title>Casa</title>")); let mut a = app("ataque_casa"); let u = format!("http://127.0.0.1:{port}");
    land(&mut a, "http://malo.invalid/", &[], &format!("<title>Malo</title><img src={u}/i><link rel=stylesheet href={u}/c><script src={u}/s></script><form id=f method=post action={u}/borrar><input name=a value=1></form><script>var O = []; for (const [u, o] of [['{u}/f'], ['{u}/n', {{ mode: 'no-cors' }}], ['{u}/p', {{ method: 'PUT' }}], ['http://localhost:{port}/l'], ['http://192.168.1.1/'], ['http://[::1]:{port}/6']]) fetch(u, o).then(() => O.push('entra'), () => O.push('no'));</script>"));
    until(&mut a, "bloqueo", |a| a.net.inflight == 0); spend(&mut a, 30); assert_eq!(js(&mut a, "O.join()"), "no,no,no,no,no,no"); js(&mut a, "f.submit(); 0"); until(&mut a, "formulario", |a| !a.tabs[0].loading); assert_eq!(title(&a), "No se puede abrir"); assert!(seen.lock().unwrap().is_empty(), "{:?}", seen.lock().unwrap());
    land(&mut a, "http://malo.invalid/", &[], "<title>Malo</title>"); a.navigate(0, &format!("{u}/persona"), vec![], true); until(&mut a, "la persona sí", |a| title(a) == "Casa"); assert_eq!(seen.lock().unwrap().len(), 1);
    // llevar hasta ella a la persona: se le pregunta siempre, y una web no puede contestar por ella
    land(&mut a, "http://malo.invalid/", &[], "<title>Malo</title>"); a.acted = None; js(&mut a, &format!("location.href = '{u}/apagar'; 0")); until(&mut a, "no la lleva", |a| !a.tabs[0].loading); assert_eq!((title(&a), seen.lock().unwrap().len()), ("Red de casa", 1)); let go = format!("about:red-de-casa?{u}/apagar"); assert!(a.tabs[0].page.as_ref().unwrap().dom.all(DOC).any(|n| a.tabs[0].page.as_ref().unwrap().dom.attr(n, a!("href")).text() == go)); land(&mut a, "http://malo.invalid/", &[], "<title>Malo</title>"); js(&mut a, &format!("location.href = '{go}'; 0")); assert!(!a.tabs[0].loading && title(&a) == "Malo");
    land(&mut a, "http://malo.invalid/", &[], "<title>Malo</title>"); a.acted = Some(Instant::now()); js(&mut a, &format!("location.href = '{u}/enlace'; 0")); until(&mut a, "el enlace", |a| title(a) == "Red de casa"); assert_eq!(seen.lock().unwrap().len(), 1); a.navigate(0, &format!("about:red-de-casa?{u}/enlace"), vec![], false); until(&mut a, "ella sí", |a| title(a) == "Casa"); assert_eq!(seen.lock().unwrap().len(), 2);
}
/// Código metido en una web por un tercero: la política de la web lo para. Y archivos cambiados por el camino: no pasan la huella.
#[test] fn ataque_inyectar() {
    let good = format!("sha256-{}", net::to_b64(&crate::csp::sha256(b"O.push('huella')"))); let (port, seen) = server(|h| if h.contains("/mal") { answer("Content-Type: text/javascript\r\n", "O.push('cambiado')") } else { answer("Content-Type: text/javascript\r\n", "O.push('huella')") }); let mut a = app("ataque_csp"); let me = format!("http://127.0.0.1:{port}");
    let csp = "default-src 'self'; script-src 'nonce-si'; connect-src 'none'; img-src 'none'; form-action 'none'; base-uri 'none'";
    a.open("about:inicio", true); a.tabs[0].gen_ += 1; let (tab, page_gen) = (a.tabs[0].id, a.tabs[0].gen_); let body = format!("<base href=https://malo.invalid/><title>x</title><script nonce=si>var O = ['nonce'];</script><script>O.push('metido')</script><img src={me}/i.png onerror=\"O.push('atributo')\"><div id=d onclick=\"O.push('clic')\"></div><script src={me}/x.js></script><script nonce=si src={me}/bien.js integrity='{good}'></script><script nonce=si src={me}/mal.js integrity='{good}' onerror=1></script><form id=f action={me}/robo></form>
        <script nonce=si>try {{ eval(\"O.push('eval')\") }} catch (e) {{ O.push(e.name) }} try {{ Function('1') }} catch (e) {{ O.push(e.name) }} setTimeout(\"O.push('reloj')\"); d.click(); fetch('{me}/robo').catch(() => O.push('nofetch')); d.innerHTML = '<img src=x onerror=\"O.push(1)\">'; const s = document.createElement('script'); s.textContent = \"O.push('otro')\"; document.body.append(s); f.submit(); O.push(document.baseURI === location.href)</script>");
    a.test_response(Response { req: Request { url: format!("{me}/"), tab, page_gen, ..Default::default() }, url: format!("{me}/"), ctype: "text/html".into(), body: body.into(), status: 200, heads: vec![("content-security-policy".into(), csp.into())], near: true, ..Default::default() });
    until(&mut a, "scripts", |a| a.net.inflight == 0); spend(&mut a, 60); let mut l = seen.lock().unwrap().clone(); l.sort(); assert_eq!(l, ["GET /bien.js", "GET /mal.js"]);
    assert_eq!(js(&mut a, "O.join()"), "nonce,huella,EvalError,EvalError,true,nofetch");
    // lo que la web se ha quitado a sí misma no lo consigue nadie dentro de ella, aunque la persona haya pulsado
    let ask = "var R = []; navigator.clipboard.writeText('x').then(() => R.push('copia'), e => R.push(e.name)); document.documentElement.requestFullscreen().then(() => R.push('llena'), e => R.push(e.name)); document.fullscreenEnabled"; for (v, full, r) in [("fullscreen=(), clipboard-write=()", "false", "NotAllowedError,TypeError"), ("fullscreen=(self), clipboard-write=(self), camera=()", "true", "copia")] { land(&mut a, "https://bueno.invalid/", &[("permissions-policy", v)], "<script>0</script>"); let i = a.cur; a.tabs[i].page.as_mut().unwrap().acted = true; a.acted = None; assert_eq!(js(&mut a, ask), full); spend(&mut a, 30); let got = js(&mut a, "R.sort().join()"); assert!(got.split(',').all(|g| r.contains(g) || full == "true") && got.contains(r.split(',').next().unwrap()), "{v}: {got}"); }
    // `sandbox`: ni un script
    land(&mut a, "https://bueno.invalid/", &[("content-security-policy", "sandbox")], "<title>a</title><script>document.title = 'b'</script>"); spend(&mut a, 20); assert_eq!(title(&a), "a");
}
/// Hacer pasar una cosa por otra: descargas, tipos raros y texto que parece una web.
#[test] fn ataque_disfraces() {
    let mut a = app("ataque_tipos"); let x = "<title>Robo</title><script>document.title += 1</script>"; for (h, ok) in [(vec![], true), (vec![("content-type", "text/plain")], false), (vec![("content-type", "")], true), (vec![("content-type", ""), ("x-content-type-options", "nosniff")], false), (vec![("content-disposition", "attachment; filename=a.html")], false), (vec![("content-type", "application/x-msdownload")], false), (vec![("content-type", "image/svg+xml")], false), (vec![("content-type", "text/html-no")], false)] { land(&mut a, "https://bueno.invalid/", &h, x); spend(&mut a, 5); assert_eq!(title(&a) == "Robo1", ok, "{h:?}"); }
}
/// Hacer creer a la página, o a una extensión, que la persona ha pulsado; y leer por los errores lo que hay en otro sitio.
#[test] fn ataque_engaños() {
    let (port, _) = server(|_| answer("Content-Type: text/javascript\r\n", "secreto = {clave: ")); let mut a = app("ataque_clic"); land(&mut a, "https://malo.invalid/", &[], "<button id=b>x</button>");
    assert_eq!(js(&mut a, "var L = []; b.onclick = e => L.push(e.isTrusted); b.click(); b.dispatchEvent(new MouseEvent('click')); const e0 = new MouseEvent('click'); try { e0.isTrusted = true } catch {} b.dispatchEvent(e0); L.join()"), "false,false,false");
    js(&mut a, "var guardado; b.onclick = e => { guardado = e; L.push(e.isTrusted) }; L = []; 0"); let p = a.tabs[0].page.as_ref().unwrap(); let id = crate::html::by_id(&p.dom, "b"); let [x, y, ..] = p.lay.pos(id).unwrap(); a.click(x as i32 + 3, y as i32 + 3, 0, Mods::default()); spend(&mut a, 20); assert_eq!(js(&mut a, "b.onclick = null; b.addEventListener('repe', () => {}); b.addEventListener('click', e => L.push(e.isTrusted)); b.dispatchEvent(guardado); L.join()"), "true,false");
    a.tabs[0].near = true; a.tabs[0].gen_ += 1; let (tab, page_gen) = (a.tabs[0].id, a.tabs[0].gen_); a.test_response(Response { req: Request { tab, page_gen, ..Default::default() }, url: "http://localhost:1/".into(), ctype: "text/html".into(), body: format!("<script>onerror = (m, u, l) => {{ document.title = m + l }}</script><script src=http://127.0.0.1:{port}/x></script>").into(), status: 200, near: true, ..Default::default() });
    until(&mut a, "error tapado", |a| !title(a).is_empty()); assert!(title(&a).contains("Script error.") && !title(&a).contains("clave") && !title(&a).contains("Unexpected"), "{}", title(&a));
}
/// Agotar el equipo: hojas de estilo y datos hechos para no acabar nunca.
#[test] fn ataque_agotar() {
    let mut a = app("ataque_agotar"); let t = Instant::now(); let vars: String = (0..12).map(|i| format!("--v{i}:{};", format!("var(--v{})", i + 1).repeat(12))).collect(); land(&mut a, "https://malo.invalid/", &[], &format!("<style>:root{{{vars}--v12:}}p{{width:var(--v0)}}</style><p>1")); a.ensure(); assert!(t.elapsed() < Duration::from_secs(3), "variables: {:?}", t.elapsed());
    let t = Instant::now(); land(&mut a, "https://malo.invalid/", &[], &format!("<style>{}</style>{}<b>1", (0..40).map(|i| format!("i.x{} b{{color:red}}", " div".repeat(20 + i % 3))).collect::<String>(), "<div>".repeat(200))); a.ensure(); assert!(t.elapsed() < Duration::from_secs(3), "selectores: {:?}", t.elapsed());
    land(&mut a, "https://malo.invalid/", &[], "<p>1"); let r = js(&mut a, "let o = {}, p = o; for (let i = 0; i < 1e5; i++) p = p.a = {}; const f = g => { try { g(); return 'ok' } catch (e) { return e.name } }; [f(() => JSON.parse('[1]', function (k, v) { if (k === '0') this[0] = o; return v })), f(() => JSON.stringify(o))].join()"); assert!(r.contains("RangeError"), "{r}");
    let n: usize = js(&mut a, "console.log('a'.repeat(1e6)); 0").len(); assert!(n < 10 && a.tabs[0].page.as_ref().unwrap().js.as_ref().unwrap().log.iter().all(|l| l.len() <= 4000)); assert_eq!(js(&mut a, "1 + 1"), "2");
}
/// Quitar el cifrado por el camino: las webs se piden siempre cifradas y, si no hay forma, decide la persona.
#[test] fn ataque_quitar_cifrado() {
    let mut a = app("ataque_cifrado"); a.open("about:inicio", true); a.navigate(0, "http://banco.invalid/entrar?a=1&b=<x>", vec![], true); until(&mut a, "aviso", |a| title(a) == "Conexión sin cifrar"); let p = a.tabs[0].page.as_ref().unwrap(); let go = p.dom.all(p.dom.body).find_map(|n| p.dom.attr_opt(n, a!("href")).map(|h| h.text())).unwrap(); assert_eq!(go, "about:sin-cifrar?http://banco.invalid/entrar?a=1&b=%3Cx%3E"); assert!(a.tabs[0].url.starts_with("http://banco.invalid/entrar"));
    // una web no puede pulsarlo por la persona; ella sí
    land(&mut a, "https://malo.invalid/", &[], "<title>Malo</title>"); js(&mut a, &format!("location.href = '{go}'; 0")); assert!(!a.tabs[0].loading && a.tabs[0].url == "https://malo.invalid/"); a.navigate(0, &go, vec![], false); until(&mut a, "sin cifrar", |a| !a.tabs[0].loading); assert_eq!(title(&a), "No se puede abrir");
}
