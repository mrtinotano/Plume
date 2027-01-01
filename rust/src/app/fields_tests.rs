//! Escribir en los campos de una web y enviar formularios, como lo hace la persona.
use super::*;
use super::ataques::{app, js, land, spend};

fn by(a: &App, id: &str) -> Id { let d = &a.tabs[a.cur].page.as_ref().unwrap().dom; let k = crate::util::exact(id.as_bytes()); d.all(DOC).find(|&n| d.n[n].id == k).unwrap() }
fn tap(a: &mut App, id: &str) { a.ensure(); let n = by(a, id); let t = &a.tabs[a.cur]; let [x, y, w, h] = t.page.as_ref().unwrap().lay.pos(n).unwrap(); let (x, y) = ((x + w / 2.) as i32, (y - t.sy + h / 2.) as i32); a.press(x, y, 0, Mods::default()); a.click(x, y, 0, Mods::default()); a.ensure(); a.run(); }
/// Aprieta una tecla que deja el cuadro así, y la suelta.
fn hit(a: &mut App, k: Key, s: &str) { a.stroke(k, Mods::default(), 0); let n = s.encode_utf16().count() as u32; a.edit_put(s.into(), (n, n)); a.stroke(k, Mods::default(), 2); a.run(); }
fn retyped(a: &App) -> Option<(String, (u32, u32))> { a.cmds.iter().rev().find_map(|c| if let Cmd::Retype(s, at) = c { Some((s.clone(), *at)) } else { None }) }
fn said(a: &mut App) -> String { a.hint_said() }

#[test] fn escribir_en_campos() {
    let mut a = app("campos"); land(&mut a, "https://uno.invalid/", &[], r#"<input id=t><input id=d inputmode=numeric><input id=p><textarea id=c></textarea><input id=n type=number value=4 step=2><script>var L = [];
        for (const k of ['keydown', 'beforeinput', 'input', 'keyup', 'change']) t.addEventListener(k, e => L.push(k + ':' + (e.key ?? e.data ?? e.inputType ?? '') + ':' + t.value));
        d.onkeydown = e => { if (!/\d/.test(e.key) && e.key.length === 1) e.preventDefault(); }; p.oninput = () => { p.value = p.value.replace(/\D/g, '').replace(/(\d{4})(?=\d)/g, '$1 '); };
        p.onpaste = e => { e.preventDefault(); p.value = 'pegado ' + e.clipboardData.getData('text'); }; c.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); L.push('envía ' + c.value); c.value = ''; } };</script>"#);
    tap(&mut a, "t"); hit(&mut a, Key::Char('A'), "a"); hit(&mut a, Key::Char('B'), "ab"); hit(&mut a, Key::Back, "a"); assert_eq!(js(&mut a, "L.splice(0).join(' ')"), "keydown:a: beforeinput:a: input:a:a keyup:a:a keydown:b:a beforeinput:b:a input:b:ab keyup:b:ab keydown:Backspace:ab beforeinput:deleteContentBackward:ab input:deleteContentBackward:a keyup:Backspace:a");
    // una tecla que la página no quiere no llega a entrar, y la siguiente sí
    tap(&mut a, "d"); assert_eq!(js(&mut a, "L.splice(0).join(' ')"), "change::a"); a.cmds.clear(); hit(&mut a, Key::Char('X'), "x"); assert_eq!((js(&mut a, "d.value"), retyped(&a)), ("".into(), Some(("".into(), (0, 0))))); hit(&mut a, Key::Char('7'), "7"); assert_eq!(js(&mut a, "d.value"), "7");
    // una web que da forma a lo que se escribe: el cuadro la sigue, con el cursor al final
    tap(&mut a, "p"); a.cmds.clear(); hit(&mut a, Key::Char('5'), "12345"); assert_eq!((js(&mut a, "p.value + p.selectionStart"), retyped(&a)), ("1234 56".into(), Some(("1234 5".into(), (6, 6)))));
    a.typed("hola".into(), true); let v = "1234 5hola"; a.edit_put(v.into(), (10, 10)); assert_eq!(js(&mut a, "p.value"), "pegado hola");
    // Enter en un chat: envía y se vacía, sin dejar la línea de más
    tap(&mut a, "c"); hit(&mut a, Key::Char('Y'), "y"); a.cmds.clear(); hit(&mut a, Key::Enter, "y\n"); assert_eq!((js(&mut a, "L.splice(0).join() + '|' + c.value"), retyped(&a)), ("envía y|".into(), Some(("".into(), (0, 0)))));
    // lo seleccionado va en los dos sentidos
    hit(&mut a, Key::Char('Z'), "largo texto"); a.edit_sel((2, 5)); assert_eq!(js(&mut a, "[c.selectionStart, c.selectionEnd].join()"), "2,5"); a.cmds.clear(); js(&mut a, "c.setRangeText('XX'); c.setSelectionRange(1, 99); 0"); a.follow_edit(); assert_eq!((js(&mut a, "c.value + c.selectionEnd"), retyped(&a)), ("laXX texto10".into(), Some(("laXX texto".into(), (1, 10)))));
    tap(&mut a, "n"); a.stroke(Key::Up, Mods::default(), 0); a.run(); assert_eq!(js(&mut a, "n.value"), "6"); hit(&mut a, Key::Char('5'), "6,5"); assert_eq!(js(&mut a, "n.value + n.validity.stepMismatch"), "6.5true");
}
#[test] fn formularios_a_medias() {
    // sin JavaScript de la página: se le dice a la persona qué falta y no sale nada
    let mut a = app("a_medias"); let form = "<form action=https://uno.invalid/va><input id=t name=t required><input id=m name=m type=email><button id=b>Ir</button><button id=s formnovalidate>Ya</button></form>";
    for kind in ["<script type=x></script>", "<script>0</script>"] {
        land(&mut a, "https://uno.invalid/", &[], &format!("{form}{kind}")); if kind.contains('0') { js(&mut a, "document.forms[0].onsubmit = () => { document.title = 'va'; return false; }; 0"); } let at = a.tabs[a.cur].gen_; let went = |a: &App| a.tabs[a.cur].gen_ != at || super::ataques::title(a) == "va";
        tap(&mut a, "b"); spend(&mut a, 30); assert_eq!((said(&mut a), went(&a)), ("Rellena este campo.".into(), false)); assert_eq!(a.edit, Some(by(&a, "t"))); hit(&mut a, Key::Char('A'), "ana"); assert_eq!(said(&mut a), "");
        tap(&mut a, "m"); hit(&mut a, Key::Char('A'), "ana"); a.edit_enter(); spend(&mut a, 30); assert_eq!((said(&mut a), went(&a)), ("A «ana» le falta una arroba (@).".into(), false));
        if kind.contains('0') { hit(&mut a, Key::Char('A'), "ana@uno.es"); tap(&mut a, "b"); } else { tap(&mut a, "s"); } spend(&mut a, 30); assert!(went(&a));
    }
    // un `title` sale al dejar el ratón quieto, y se va al moverlo a otro sitio
    land(&mut a, "https://uno.invalid/", &[], "<p id=q title='Sirve para esto'><b id=k>aquí</b></p><p id=z>nada</p>"); a.ensure(); let mut over = |a: &mut App, id: &str| { let n = by(a, id); let [x, y, ..] = a.tabs[a.cur].page.as_ref().unwrap().lay.pos(n).unwrap(); a.mouse_move(x as i32 + 3, y as i32 + 5); }; over(&mut a, "k"); a.run(); assert_eq!(said(&mut a), ""); spend(&mut a, 650); assert_eq!(said(&mut a), "Sirve para esto"); a.paint_view(&mut |_, _, _| {}); over(&mut a, "z"); assert_eq!(said(&mut a), "");
}
/// Pulsa en el recuadro de elegir donde pone eso.
fn choose(a: &mut App, s: &str) { a.ensure(); let (x, y) = a.pick_spot(s).unwrap_or_else(|| panic!("no hay «{s}»")); a.press(x, y, 0, Mods::default()); a.click(x, y, 0, Mods::default()); a.run(); }
#[test] fn elegir_fecha_color_y_lista() {
    let mut a = app("elegir"); a.set_size(800, 900); land(&mut a, "https://uno.invalid/", &[], "<input id=d type=date value=2027-03-05 min=2027-03-03><input id=b type=datetime-local><input id=h type=time><input id=m type=month><input id=w type=week><input id=c type=color value=#FF0000><input id=l list=o><datalist id=o><option>Madrid<option value=Málaga label=Costa><option>Vigo</datalist><p id=z>nada</p><script>var L=[];for(const i of document.querySelectorAll('input'))for(const k of ['input','change'])i.addEventListener(k,()=>L.push(k[0]+i.id+i.value))</script>");
    tap(&mut a, "d"); assert!(a.cmds.iter().any(|c| matches!(c, Cmd::Edit(Some(e)) if e.text == "05/03/2027"))); a.paint_view(&mut |_, _, _| {}); assert!(a.pick_spot("marzo de 2027").is_some());
    choose(&mut a, "2"); assert_eq!(js(&mut a, "d.value"), "2027-03-05"); /* antes del mínimo */ choose(&mut a, "\u{E76C}"); choose(&mut a, "abril de 2027"); choose(&mut a, "2030"); choose(&mut a, "17"); assert_eq!((js(&mut a, "L.splice(0).join() + d.valueAsNumber"), a.pick_spot("17")), ("id2030-04-17,cd2030-04-171902614400000".into(), None)); assert_eq!(retyped(&a).unwrap().0, "17/04/2030");
    // también se puede escribir, y mientras no sea una fecha no hay nada
    hit(&mut a, Key::Back, "17/04/203"); assert_eq!(js(&mut a, "d.value + '|' + L.splice(0).join()"), "|id"); a.cmds.clear(); a.run(); assert_eq!(retyped(&a), None); hit(&mut a, Key::Char('1'), "17/04/2031"); assert_eq!(js(&mut a, "d.value"), "2031-04-17"); js(&mut a, "d.value = '2028-01-02'; 0"); a.follow_edit(); assert_eq!(retyped(&a).unwrap().0, "02/01/2028"); assert_eq!(js(&mut a, "d.value = 'x'; d.value"), "");
    tap(&mut a, "h"); choose(&mut a, "07"); choose(&mut a, ":35"); assert_eq!(js(&mut a, "h.value"), "07:35"); tap(&mut a, "m"); choose(&mut a, "agosto"); assert!(js(&mut a, "m.value").ends_with("-08")); tap(&mut a, "w"); choose(&mut a, "Esta semana"); assert!(js(&mut a, "w.value").contains("-W")); tap(&mut a, "b"); choose(&mut a, "Hoy"); assert_eq!(js(&mut a, "b.value.length"), "16");
    tap(&mut a, "c"); a.paint_view(&mut |_, _, _| {}); assert_eq!(js(&mut a, "c.value"), "#ff0000"); let (x, y) = a.pick_nth(5); a.press(x, y, 0, Mods::default()); a.click(x, y, 0, Mods::default()); a.run(); assert_ne!(js(&mut a, "c.value"), "#ff0000");
    tap(&mut a, "l"); assert!(a.pick_spot("Vigo").is_some()); hit(&mut a, Key::Char('M'), "m"); assert!(a.pick_spot("Vigo").is_none()); choose(&mut a, "Málaga  Costa"); assert_eq!(js(&mut a, "l.value"), "Málaga"); tap(&mut a, "d"); assert!(a.pick_spot("Hoy").is_some()); a.stroke(Key::Esc, Mods::default(), 0); assert!(a.pick_spot("Hoy").is_none());
}
/// Lo que una pestaña guarda o dice llega a las otras de su sitio, y a nadie más.
#[test] fn entre_pestanas() {
    let mut a = app("entre"); let page = "<script>var L = []; addEventListener('storage', e => L.push([e.key, e.oldValue, e.newValue, e.url, e.storageArea === localStorage].join())); var c = new BroadcastChannel('sala'); c.onmessage = e => L.push('dice ' + e.data.n + e.origin);</script>";
    land(&mut a, "https://uno.invalid/a", &[], page); a.open("about:inicio", true); land(&mut a, "https://uno.invalid/b", &[], page); a.open("about:inicio", true); land(&mut a, "https://dos.invalid/", &[], page);
    a.select(1); js(&mut a, "localStorage.x = 1; localStorage.x = 1; localStorage.setItem('x', 'dos'); delete localStorage.x; localStorage.removeItem('nada'); sessionStorage.y = 1; localStorage.z = 3; localStorage.clear(); localStorage.clear(); c.postMessage({ n: 7 }); 0"); spend(&mut a, 60);
    let u = "https://uno.invalid/b,true"; assert_eq!(js(&mut a, "L.join('|')"), ""); a.select(0); assert_eq!(js(&mut a, "L.join('|')"), format!("x,,1,{u}|x,1,dos,{u}|x,dos,,{u}|z,,3,{u}|,,,{u}|dice 7https://uno.invalid")); a.select(2); assert_eq!(js(&mut a, "L.join('|')"), "");
}
#[test] fn pegar_una_imagen() {
    let mut a = app("pegapic"); land(&mut a, "https://uno.invalid/", &[], "<div id=d contenteditable style='height:90px'></div><script>var r = ''; onpaste = async e => { const f = e.clipboardData.files[0]; r = [e.clipboardData.types, e.clipboardData.items[0].kind, f.name, f.type].join(); const b = await createImageBitmap(f), c = new OffscreenCanvas(2, 1).getContext('2d'); c.drawImage(b, 0, 0); r += [b.width, b.height, ...c.getImageData(0, 0, 2, 1).data].join(); };</script>");
    // como lo da Windows: rojo y azul, de 32 bits y con el alfa a cero
    let mut b = b"BM".to_vec(); b.extend(62u32.to_le_bytes()); b.extend([0; 4]); b.extend(54u32.to_le_bytes()); b.extend(40u32.to_le_bytes()); b.extend(2i32.to_le_bytes()); b.extend(1i32.to_le_bytes()); b.extend([1, 0, 32, 0]); b.extend([0; 24]); b.extend([0, 0, 255, 0, 255, 0, 0, 0]);
    a.pasted_pic(b.clone()); spend(&mut a, 120); assert_eq!(js(&mut a, "r"), "Files,file,image.png,image/png2,1,255,0,0,255,0,0,255,255"); assert_eq!(js(&mut a, "d.innerHTML"), "");
    tap(&mut a, "d"); a.pasted_pic(b); spend(&mut a, 60); assert_eq!(js(&mut a, "d.innerHTML.slice(0, 32)"), "<img src=\"data:image/png;base64,");
    for b in [vec![], b"BM".to_vec(), b"BM\0\0\0\0\0\0\0\0\xff\xff\xff\xff\x28\0\0\0\xff\xff\xff\x7f\xff\xff\xff\x7f\x01\0\x20\0".to_vec(), vec![0x89; 90]] { a.pasted_pic(b); }
}
#[test] fn listas_a_la_vista() {
    let mut a = app("listas"); land(&mut a, "https://uno.invalid/", &[], "<style>*{margin:0}</style><form id=f><select id=m name=m multiple><option value=a>A<option value=b selected>B<option value=c disabled>C<option value=d selected>D<optgroup label=G><option value=e id=e>E</optgroup></select><select id=z size=3><option id=z1>uno<option>dos</select><select id=s><option disabled>x<option>y<option>z</select></form><script>var L = []; for (const q of [m, z, s]) q.onchange = e => L.push(q.id + [...q.selectedOptions].map(o => o.value)); const V = () => [...m.selectedOptions].map(o => o.value).join('') + m.selectedIndex + m.value + '|' + z.selectedIndex + '|' + s.value; const Q = () => [...document.querySelectorAll('option:checked')].map(o => o.value).join();</script>");
    assert_eq!(js(&mut a, "V() + Q()"), "bd1b|-1|yb,d,y"); assert_eq!(js(&mut a, "[m.offsetHeight, z.offsetHeight, m.scrollHeight > m.clientHeight, s.offsetHeight < 30, getComputedStyle(m.options[1]).color].join()"), "76,58,true,true,rgb(255, 255, 255)");
    assert_eq!(js(&mut a, "m.options[1].selected = false; m.options[0].selected = true; V() + Q()"), "ad0a|-1|ya,d,y"); assert_eq!(js(&mut a, "getComputedStyle(m.options[1]).color"), "rgb(0, 0, 0)");
    // con el ratón: solo esa; con Ctrl, se añade o se quita; las apagadas no
    let tap = |a: &mut App, e: &str, ctrl: bool| { let r = js(a, &format!("{e}.scrollIntoView({{block:'nearest'}}); (r => [r.x + 5, r.y + 5].map(Math.round).join())({e}.getBoundingClientRect())")); a.ensure(); let (x, y) = r.split_once(',').unwrap(); let (x, y, m) = (x.parse().unwrap(), y.parse().unwrap(), Mods { ctrl, ..Mods::default() }); a.press(x, y, 0, m); a.click(x, y, 0, m); a.run(); spend(a, 10); };
    tap(&mut a, "e", false); tap(&mut a, "m.options[0]", true); tap(&mut a, "m.options[2]", false); tap(&mut a, "z1", false); assert_eq!(js(&mut a, "L.splice(0).join('|') + V()"), "me|ma,e|zunoae0a|0|y"); tap(&mut a, "m.options[0]", true); tap(&mut a, "e", true); assert_eq!(js(&mut a, "L.splice(0).join('|') + V() + Q()"), "me|m-1|0|yuno,y");
    assert_eq!(js(&mut a, "m.options[0].selected = m.options[3].selected = true; new URLSearchParams(new FormData(f)).toString()"), "m=a&m=d");
    // con las flechas, y al cambiar las opciones por otras
    js(&mut a, "s.focus(); 0"); a.stroke(Key::Down, Mods::default(), 0); a.run(); assert_eq!(js(&mut a, "L.splice(0) + s.value"), "szz"); a.stroke(Key::Down, Mods::default(), 0); a.stroke(Key::Up, Mods::default(), 0); a.stroke(Key::Up, Mods::default(), 0); a.run(); assert_eq!(js(&mut a, "s.value"), "y");
    assert_eq!(js(&mut a, "s.value = 'nada'; const p = s.selectedIndex; s.innerHTML = '<option>q<option selected>r'; const q = s.value; s.value = 'q'; const r = s.value; s.options[0].remove(); s.add(new Option('n', 'n')); [p, q, r, s.value, (f.reset(), V())].join()"), "-1,r,q,r,bd1b|-1|r");
}
/// La barra de una caja con más de lo que cabe se puede coger y arrastrar, sin que la página lo tome por un clic.
#[test] fn arrastrar_una_barra_de_dentro() {
    let mut a = app("barra"); land(&mut a, "https://uno.invalid/", &[], "<style>body{margin:0}#c{margin:50px 0 0 100px;width:200px;height:200px;border:5px solid;overflow-y:auto}#d{height:2000px}</style><div id=c><div id=d>x</div></div><script>var L = []; for (const k of ['mousedown', 'click']) c.addEventListener(k, e => L.push(k)); c.onscroll = () => L.push('scroll')</script>"); a.ensure();
    // la barra mide 24 de 200 y empieza arriba, pegada al borde de la derecha
    let x = 300; let m = Mods::default(); assert!(a.mouse_move(x, 60) == Cursor::Arrow); a.press(x, 60, 0, m); a.mouse_move(x + 80, 60 + 88); a.run(); let at: f32 = js(&mut a, "c.scrollTop").parse().unwrap(); assert!((at - 900.).abs() < 12., "{at}");
    a.mouse_move(x, 5000); a.click(x, 5000, 0, m); a.run(); assert_eq!(js(&mut a, "c.scrollTop + L.splice(0).filter((x, i, l) => x !== l[i - 1]).join()"), "1800scroll"); a.mouse_move(x, 60); a.run(); assert_eq!(js(&mut a, "c.scrollTop"), "1800");
    // fuera de la barra, un clic es un clic
    a.press(x, 60, 0, m); a.click(x, 60, 0, m); a.run(); assert_eq!(js(&mut a, "c.scrollTop + L.join()"), "1800mousedown,click");
}
/// El teclado de la pantalla encoge la página: se sigue escribiendo, y el campo queda a la vista. Si la página se mueve, va con ella.
#[test] fn campo_sobre_el_teclado() {
    let mut a = app("teclado"); a.handheld(); a.resize(400, 400, 800); land(&mut a, "https://uno.invalid/", &[], "<body style='margin:0;height:3000px'><div style='height:600px'></div><input id=t style='display:block;height:30px'>"); tap(&mut a, "t"); assert!(a.edit.is_some()); let at = |a: &App| a.edit_at.1; assert!((600..630).contains(&at(&a)));
    a.resize(400, 400, 450); a.run(); let y = at(&a); assert!(a.edit.is_some() && y > 300 && y < 440, "{y}"); let sy = a.tabs[a.cur].sy; a.scroll_to(sy + 100.); a.run(); assert!(a.edit.is_some() && (at(&a) - y + 100).abs() <= 1, "{} {y}", at(&a)); a.scroll_to(1500.); a.run(); hit(&mut a, Key::Char('A'), "a"); a.run(); assert!((0..440).contains(&at(&a)) && js(&mut a, "t.value") == "a"); a.resize(450, 800, 300); assert!(a.edit.is_none());
}
