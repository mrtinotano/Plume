//! El examen oficial de JavaScript (Test262). Solo corre cuando se le pide, con la carpeta en `T262`: ver `tools/exam.py`.
use super::tests_web::load_at;
use super::web::{self, Req};
use super::{A, Vm, heap::*};
use crate::net::{Request, Response};
use crate::page::Page;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const HOST: &str = "https://t262.test/";
const PRE: &str = "var $262 = { global: globalThis, evalScript: $evalScript, gc() {}, detachArrayBuffer(b) { b.transfer(); }, createRealm() { throw new Error('sin createRealm'); }, agent: { start() { throw new Error('sin agentes'); } } };";

#[derive(Default)] struct Front { includes: Vec<String>, flags: Vec<String>, /** en qué momento tiene que fallar y con qué error */ neg: Option<(String, String)> }
fn front(src: &str) -> Front {
    let mut f = Front::default(); let Some(y) = src.split_once("/*---").and_then(|x| x.1.split_once("---*/")).map(|x| x.0) else { return f }; let (mut key, mut neg) = (String::new(), (String::new(), String::new()));
    for l in y.lines() {
        let t = l.trim(); if !l.starts_with([' ', '-', '\t']) && let Some((k, v)) = t.split_once(':') { key = k.trim().into(); let v = v.trim(); if let Some(v) = v.strip_prefix('[') { let l = v.trim_end_matches(']').split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()); match &key[..] { "includes" => f.includes.extend(l), "flags" => f.flags.extend(l), _ => {} } } continue; }
        if let Some(v) = t.strip_prefix("- ") { match &key[..] { "includes" => f.includes.push(v.trim().into()), "flags" => f.flags.push(v.trim().into()), _ => {} } } else if key == "negative" && let Some((k, v)) = t.split_once(':') { match k { "phase" => neg.0 = v.trim().into(), "type" => neg.1 = v.trim().into(), _ => {} } }
    } if !neg.1.is_empty() { f.neg = Some(neg); } f
}
fn name(vm: &mut Vm, e: V) -> (String, String) {
    if e == V::Empty { return ("parado".into(), std::mem::take(&mut vm.fatal).into()); }
    vm.native_top(|vm| { let V::Obj(o) = e else { return ("?".into(), vm.show(e)) }; let n = vm.geto(o, k::constructor).and_then(|c| vm.get(c, k::name)).and_then(|n| vm.text(n)).unwrap_or_default(); let m = vm.geto(o, k::message).and_then(|m| vm.text(m)).unwrap_or_default(); (n, m) })
}
fn eval_script(vm: &mut Vm, _: V, a: A) -> R { let s = vm.a(a, 0); let s = vm.text(s)?; vm.typed(&s) }
fn print(vm: &mut Vm, _: V, a: A) -> R { let s = vm.a(a, 0); let s = vm.text(s)?; vm.say(format!("\u{1}{s}")); Ok(V::Undef) }
fn host(vm: &mut Vm) { for (n, f) in [("print", print as Nf), ("$evalScript", eval_script as Nf)] { let o = vm.func(n, 1, f, false, NOK); vm.global(n, V::Obj(o)); } }
fn fresh(vm: &mut Vm, ms: u64) { vm.stop_at = Instant::now() + Duration::from_millis(ms); vm.ticks = 3000; }
fn told(vm: &Vm) -> Option<Result<(), String>> { vm.log.iter().find_map(|l| l.strip_prefix('\u{1}')).map(|l| if l == "Test262:AsyncTestComplete" { Ok(()) } else { Err(l.trim_start_matches("Test262:AsyncTestFailure:").to_string()) }) }
fn verdict(neg: &Option<(String, String)>, at: &str, r: Result<(), (String, String)>) -> Result<(), String> {
    match (neg, r) { (None, Ok(())) => Ok(()), (None, Err((n, m))) => Err(format!("{n}: {m}")), (Some((p, t)), Ok(())) => Err(format!("no da {t} ({p})")), (Some((_, t)), Err((n, _))) if *t == n && !at.is_empty() => Ok(()), (Some((p, t)), Err((n, m))) => Err(format!("debería dar {t} ({p}) y da {n}: {m}")) }
}
/// Un guion normal. `strict`: con 'use strict' delante.
fn script(dir: &Path, f: &Front, src: &str, strict: bool) -> Result<(), String> {
    let mut vm = Vm::new(HOST); vm.lim = super::parse::here() - (12 << 20); host(&mut vm); let asy = f.flags.iter().any(|x| x == "async"); let raw = f.flags.iter().any(|x| x == "raw"); fresh(&mut vm, 20000);
    if !raw { let mut l = vec!["assert.js".to_string(), "sta.js".into()]; if asy { l.push("doneprintHandle.js".into()); } l.extend(f.includes.iter().cloned()); if vm.typed(PRE).is_err() { return Err("la preparación falla".into()); } for i in l { let s = std::fs::read_to_string(dir.join("harness").join(&i)).unwrap_or_default(); if let Err(e) = vm.typed(&s) { let (n, m) = name(&mut vm, e); return Err(format!("harness/{i}: {n}: {m}")); } } }
    let src = if strict { format!("\"use strict\";\n{src}") } else { src.into() }; let c = match vm.compile_script(src.into_bytes(), "prueba", 1, false) { Ok(c) => c, Err(e) => { let e = name(&mut vm, e); let early = f.neg.as_ref().is_some_and(|n| n.0 == "parse" || n.0 == "early"); return if f.neg.is_some() && !early { Err(format!("falla al leerlo: {}: {}", e.0, e.1)) } else { verdict(&f.neg, "parse", Err(e)) }; } };
    if f.neg.as_ref().is_some_and(|n| n.0 == "parse" || n.0 == "early") { return Err(format!("no da {} ({})", f.neg.as_ref().unwrap().1, f.neg.as_ref().unwrap().0)); }
    vm.root(c); let g = V::Obj(vm.gl); let r = vm.call(c, g, &[]); vm.st.clear(); vm.fr.clear(); vm.depth = 0; if let Err(e) = r { let e = name(&mut vm, e); return verdict(&f.neg, "run", Err(e)); } if !asy { return verdict(&f.neg, "run", Ok(())); }
    let t = Instant::now(); while told(&vm).is_none() && t.elapsed() < Duration::from_secs(10) { if !vm.pump(Duration::from_millis(50)) && told(&vm).is_none() { match web::wake(&vm) { Some(d) => std::thread::sleep(d.min(Duration::from_millis(20))), None => break } } }
    told(&vm).unwrap_or_else(|| Err(format!("no avisa de que ha terminado. {}", vm.log.join(" | "))))
}
/// Un módulo, o un guion que pide módulos: hace falta una página, y lo que pida sale de la carpeta.
fn page(dir: &Path, path: &str, f: &Front, src: &str, module: bool, strict: bool) -> Result<(), String> {
    let asy = f.flags.iter().any(|x| x == "async"); let mut p = load_at(&format!("{HOST}{path}"), "<!doctype html>"); let mut pre = vec!["assert.js".to_string(), "sta.js".into()]; if asy { pre.push("doneprintHandle.js".into()); } pre.extend(f.includes.iter().cloned());
    let r = Page::js(&mut p, |vm| -> Result<(), String> {
        host(vm); fresh(vm, 20000); if vm.typed(PRE).is_err() { return Err("la preparación falla".into()); } if !f.flags.iter().any(|x| x == "raw") { for i in pre { let s = std::fs::read_to_string(dir.join("harness").join(&i)).unwrap_or_default(); if let Err(e) = vm.typed(&s) { let (n, m) = name(vm, e); return Err(format!("harness/{i}: {n}: {m}")); } } } vm.log.clear();
        if module { let ok = vm.data(|vm, _, _| { vm.say("\u{1}fin".into()); Ok(V::Undef) }, vec![]); let no = vm.data(|vm, _, a| { let e = vm.a(a, 0); let (n, m) = name(vm, e); vm.say(format!("\u{2}{n}\u{2}{m}")); Ok(V::Undef) }, vec![]); web::examine(vm, &format!("{HOST}{path}"), src.as_bytes().to_vec(), ok, no); return Ok(()); }
        let src = if strict { format!("\"use strict\";\n{src}") } else { src.into() }; let c = match vm.compile_script(src.into_bytes(), &format!("{HOST}{path}"), 1, false) { Ok(c) => c, Err(e) => { let e = name(vm, e); return Err(format!("\u{3}{}\u{2}{}", e.0, e.1)); } }; vm.root(c); let g = V::Obj(vm.gl); let r = vm.call(c, g, &[]); vm.st.clear(); vm.fr.clear(); vm.depth = 0; if let Err(e) = r { let e = name(vm, e); return Err(format!("\u{2}{}\u{2}{}", e.0, e.1)); } Ok(())
    }).unwrap_or(Err("sin página".into()));
    if let Err(e) = r { let Some((n, m)) = e.trim_start_matches(['\u{2}', '\u{3}']).split_once('\u{2}') else { return Err(e) }; return verdict(&f.neg, "run", Err((n.into(), m.into()))); } if !module && !asy { return verdict(&f.neg, "run", Ok(())); }
    let t = Instant::now(); let mut end = false; while t.elapsed() < Duration::from_secs(10) {
        let Some((more, reqs, log, wake)) = Page::js(&mut p, |v| { let m = v.pump(Duration::from_millis(50)); (m, std::mem::take(&mut v.d.req), v.log.clone(), web::wake(v)) }) else { return Err("la página se ha parado".into()) };
        if let Some(e) = log.iter().find_map(|l| l.strip_prefix('\u{2}')) { let (n, m) = e.split_once('\u{2}').unwrap_or((e, "")); return verdict(&f.neg, "run", Err((n.into(), m.into()))); }
        for l in &log { if l == "\u{1}fin" { end = true; if !asy { return verdict(&f.neg, "run", Ok(())); } } else if let Some(l) = l.strip_prefix('\u{1}') { return if l == "Test262:AsyncTestComplete" { Ok(()) } else { Err(l.trim_start_matches("Test262:AsyncTestFailure:").into()) }; } }
        let idle = reqs.is_empty(); for r in reqs { if let Req::Get(g) = r { let b = g.url.strip_prefix(HOST).and_then(|u| std::fs::read(dir.join(u.split(['?', '#']).next().unwrap())).ok()); let r = Response { url: g.url.clone(), status: if b.is_some() { 200 } else { 404 }, body: b.unwrap_or_default(), ctype: if g.url.ends_with(".json") { "application/json" } else if g.url.ends_with(".txt") { "text/plain" } else { "text/javascript" }.into(), req: Request { url: g.url.clone(), ..Default::default() }, ..Default::default() }; Page::js(&mut p, |v| v.native_top(|v| web::arrived(v, g.id, r))); } }
        if idle && !more { match wake { Some(d) => std::thread::sleep(d.min(Duration::from_millis(20))), None => { let l: Vec<_> = log.iter().take(3).cloned().collect(); return Err(format!("no avisa de que ha terminado{}. {}", if end { " (pero acaba)" } else { "" }, l.join(" | "))); } } }
    } Err("tarda demasiado".into())
}
fn all(d: &Path, out: &mut Vec<PathBuf>) { let Ok(l) = std::fs::read_dir(d) else { return }; let mut l: Vec<_> = l.flatten().map(|e| e.path()).collect(); l.sort(); for p in l { if p.is_dir() { all(&p, out); } else if p.extension().is_some_and(|e| e == "js") && !p.to_string_lossy().contains("_FIXTURE") { out.push(p); } } }
/// `T262`: la carpeta. `T262_ONLY`: un trozo del nombre. `T262_PART`: «parte/de cuántas». `T262_SKIP`: cuántos saltarse. Cada línea: bien o mal, modo, archivo y por qué.
#[test] #[ignore] fn examen() {
    let Ok(dir) = std::env::var("T262") else { panic!("falta la carpeta en T262") }; let dir = PathBuf::from(dir); let only = std::env::var("T262_ONLY").unwrap_or_default(); let (part, of) = std::env::var("T262_PART").ok().and_then(|p| p.split_once('/').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((0usize, 1usize)); let skip: usize = std::env::var("T262_SKIP").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut l = vec![]; all(&dir.join("test"), &mut l); let l: Vec<PathBuf> = l.into_iter().filter(|p| p.to_string_lossy().contains(&only)).enumerate().filter(|(i, _)| i % of == part).map(|x| x.1).skip(skip).collect(); std::panic::set_hook(Box::new(|_| {}));
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let mut out = std::io::stdout().lock();
        for p in l {
            let path = p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"); if path.contains("/staging/") { let _ = writeln!(out, "- {path}"); continue; } let Ok(src) = std::fs::read(&p) else { continue }; let src = String::from_utf8_lossy(&src).into_owned(); let f = front(&src); let has = |x: &str| f.flags.iter().any(|y| y == x); let module = has("module"); let pg = module || src.contains("import(") || src.contains("import.");
            let _ = writeln!(out, "> {path}"); let _ = out.flush();
            for mode in if module { &["module"][..] } else if has("raw") || has("noStrict") { &["sloppy"][..] } else if has("onlyStrict") { &["strict"][..] } else { &["sloppy", "strict"][..] } {
                let t = Instant::now(); let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if pg { page(&dir, &path, &f, &src, module, *mode == "strict") } else { script(&dir, &f, &src, *mode == "strict") })).unwrap_or_else(|e| Err(format!("PÁNICO {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
                let ms = t.elapsed().as_millis(); let _ = match r { Ok(()) => writeln!(out, "+ {mode} {path} {ms}"), Err(e) => writeln!(out, "! {mode} {path} {ms}\t{}", e.replace(['\n', '\r', '\t'], " ").chars().take(300).collect::<String>()) };
            }
        } let _ = writeln!(out, "= fin");
    }).unwrap().join().unwrap();
}
