//! El examen oficial de las webs (Web Platform Tests), con el navegador entero y sin ventana. Solo corre cuando se le pide: ver `tools/webs.py`.
use super::split_tests::{Good, step};
use super::*;
use crate::js::HEARD;
use crate::tests::dir;
use std::io::Write;

/// `WEBS`: archivo con una prueba por línea: dirección, segundos que se le dan y, si se compara con otra página, `==` o `!=` y cuál. `WEBS_SKIP`: cuántas saltarse.
/// De cada una dice `> dirección` al empezar y `+ dirección ms lo que ha contado` al acabar.
#[test] #[ignore] fn examen() {
    let l = std::fs::read_to_string(std::env::var("WEBS").expect("falta la lista en WEBS")).unwrap(); let skip = std::env::var("WEBS_SKIP").ok().and_then(|s| s.parse().ok()).unwrap_or(0); let d = dir(&format!("webs{}", std::process::id())); std::panic::set_hook(Box::new(|_| {}));
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let mut out = std::io::stdout().lock(); let _ = writeln!(out); for l in l.lines().skip(skip) {
            let mut w = l.split('\t'); let (Some(u), Some(s)) = (w.next(), w.next().and_then(|s| s.parse().ok())) else { continue }; let _ = writeln!(out, "> {u}"); let _ = out.flush(); let t = Instant::now();
            let r = match (w.next(), w.next()) { (Some(how), Some(to)) => catch_unwind(AssertUnwindSafe(|| { let (a, b) = (photo(&d, u, s)?, photo(&d, to, s)?); let n = a.iter().zip(&b).filter(|(a, b)| a != b).count(); Some(if (n == 0) == (how == "==") { "P".into() } else { format!("F {n}") }) })), _ => catch_unwind(AssertUnwindSafe(|| told(&d, u, s))) };
            let _ = writeln!(out, "+ {u}\t{}\t{}", t.elapsed().as_millis(), match r { Ok(Some(s)) => s, Ok(None) => format!("T {}", WHY.lock().unwrap()), Err(_) => "X".into() }); let _ = out.flush();
        }
        let _ = writeln!(out, "= fin"); let _ = out.flush(); std::process::exit(0);
    }).unwrap().join().unwrap();
}
fn open(d: &Path, u: &str) -> App { let mut a = App::new(d, false); a.set_size(800, 600); a.split_by(Box::new(Good::default())); a.net.allow_clear(&net::host(u)); a.sync(); HEARD.lock().unwrap().clear(); a.open(u, true); a }
/// Cómo estaba la última que no ha acabado a tiempo.
static WHY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
fn stuck<T>(a: &App) -> Option<T> { let t = &a.tabs[a.cur]; *WHY.lock().unwrap() = format!("{:?} {} loading {} inflight {} picture {} heard {:?}", t.title, t.url, t.loading, a.net.inflight, a.split.pic.is_some(), HEARD.lock().unwrap().iter().map(|s| s.chars().take(160).collect::<String>()).collect::<Vec<_>>()).replace(['\n', '\r', '\t'], " "); None }
/// Lo que cuenta la página cuando acaban sus pruebas (`testharnessreport.js`).
fn told(d: &Path, u: &str, s: f32) -> Option<String> { let at = format!("[{}", crate::ext::quote(&u.splitn(4, '/').nth(3).map_or("/".into(), |p| format!("/{p}")))); let mut a = open(d, u); let t = Instant::now(); while t.elapsed().as_secs_f32() < s { step(&mut a); let mut l = HEARD.lock().unwrap(); if let Some(i) = l.iter().position(|s| s[1..].starts_with(&at)) { return Some(l.swap_remove(i)[1..].replace(['\n', '\r'], " ")); } drop(l); } stuck(&a) }
/// Cómo se ve, cuando ya ha cargado y ha quitado `reftest-wait`.
fn photo(d: &Path, u: &str, s: f32) -> Option<Vec<u32>> {
    let mut a = open(d, u); let t = Instant::now(); let mut calm = Instant::now(); let mut was = vec![]; while t.elapsed().as_secs_f32() < s {
        step(&mut a); let t = &a.tabs[a.cur]; let Some(p) = a.split.pic.as_ref().filter(|p| !t.loading && (p.0, p.1) == (t.id, t.page_gen)) else { calm = Instant::now(); continue }; if t.title.starts_with("\u{1}") || a.net.inflight > 0 { calm = Instant::now(); continue; }
        if calm.elapsed() < Duration::from_millis(60) { continue; } let (w, h) = (a.vw, a.vh); let mut o = vec![0; (w * h) as usize]; for y in 0..h { p.2.row(0, y, &mut o[(y * w) as usize..][..w as usize]); } if o == was { return Some(o); } was = o; calm = Instant::now();
    } stuck(&a)
}
