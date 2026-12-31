//! La impresora. El lanzador abre otro proceso que solo hace esto: enseña el cuadro de Windows y pasa a la impresora las hojas que le manda la web, ya dibujadas.
//! Los programas de la impresora son de otros: aquí ni se quedan en memoria ni pueden tumbar el navegador. Y de la web solo llegan puntos, tantos como dice la hoja.
use super::*;
use crate::paper;
use std::io::{BufRead, PipeWriter, Read};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;

#[link(name = "user32")] unsafe extern "system" { fn SetForegroundWindow(w: H) -> i32; fn GetWindowRect(w: H, r: *mut Rect) -> i32; }
#[link(name = "gdi32")] unsafe extern "system" {
    fn DeleteDC(dc: H) -> i32; fn GetDeviceCaps(dc: H, k: i32) -> i32; fn CreateDCW(drv: *const u16, dev: *const u16, port: *const u16, mode: *const u8) -> H; fn StartDocW(dc: H, d: *const Doc) -> i32; fn StartPage(dc: H) -> i32; fn EndPage(dc: H) -> i32; fn EndDoc(dc: H) -> i32; fn AbortDoc(dc: H) -> i32;
    fn SetStretchBltMode(dc: H, m: i32) -> i32; fn StretchDIBits(dc: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, px: *const u8, info: *const u32, how: u32, rop: u32) -> i32;
}
#[repr(C)] struct Doc { n: i32, name: *const u16, out: *const u16, ty: *const u16, fl: u32 }

/// La persona está eligiendo impresora. Por ese tubo irán las hojas.
#[derive(Default)] pub struct Asking(Option<(Child, PipeWriter)>);
impl Asking {
    /// `text`: qué se imprime y de qué web, uno por línea. Lo que haya elegido llega luego, detrás de `then`. Falso: ya hay un cuadro abierto.
    pub fn ask(&mut self, owner: H, text: &str, tx: Sender<([u64; 4], String)>, then: [u64; 4]) -> bool {
        if owner.is_null() || self.0.is_some() { return false; } let mut l = text.splitn(2, '\n'); let mut arg = || l.next().unwrap_or("").chars().filter(|&c| !crate::save::sly(c)).take(120).collect::<String>(); let (what, who) = (arg(), arg()); let Ok((r, w)) = std::io::pipe() else { return false };
        let Ok(mut c) = std::env::current_exe().and_then(|e| Command::new(e).args(["--imprimir", &(owner as usize).to_string(), &what, &who]).stdin(r).stderr(Stdio::null()).stdout(Stdio::piped()).creation_flags(0x0800_0000).spawn()) else { return false };
        let o = c.stdout.take(); self.0 = Some((c, w)); std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut s = String::new(); if let Some(o) = o { let _ = std::io::BufReader::new(o.take(1 << 16)).read_line(&mut s); } let _ = tx.send((then, s)); }).is_ok()
    }
    /// Ya ha elegido: por dónde mandar las hojas y cómo son. Desde ahora el proceso va por su cuenta, y se cierra al acabar o si la web se corta.
    pub fn done(&mut self, text: &str) -> Option<(PipeWriter, Vec<u32>)> { let (_, w) = self.0.take()?; let l: Vec<u32> = text.split_whitespace().map_while(|n| n.parse().ok()).collect(); paper::Job::of(&l).map(|_| (w, l)) }
}
/// Si el navegador se cierra con el cuadro abierto, el cuadro se va con él.
impl Drop for Asking { fn drop(&mut self) { if let Some((c, _)) = &mut self.0 { let _ = c.kill(); } } }

/// Pasa las hojas a la impresora. Falso: se han cortado, o la impresora no puede.
fn feed(dc: H, j: &paper::Job, mut r: impl Read) -> bool {
    let (tw, th) = unsafe { SetStretchBltMode(dc, 3); (GetDeviceCaps(dc, 8), GetDeviceCaps(dc, 10)) }; let (mut line, mut px, step) = (vec![], vec![], (j.w * 3).next_multiple_of(4)); let byte = |r: &mut dyn Read| { let mut b = [0]; r.read_exact(&mut b).is_ok().then_some(b[0]) };
    for _ in 0..=paper::LEAVES {
        match byte(&mut r) { Some(0) => return true, Some(1) => {} _ => return false } if unsafe { StartPage(dc) } <= 0 { return false; }
        // la hoja, entera y de una vez: a trozos, quien la guarda en un archivo deja una costura entre uno y otro. De abajo arriba, que hay impresoras que no la entienden al revés
        px.clear(); let (mut any, mut color) = (false, false);
        for y in (0..j.h).step_by(paper::BAND) {
            let n = paper::BAND.min(j.h - y); let by = match byte(&mut r) { Some(0) => continue, Some(1) => 1, Some(2) => 3, _ => return false }; line.resize(j.w * by * n, 0); if r.read_exact(&mut line).is_err() { return false; } if !any { px.resize(step * j.h, 255); } (any, color) = (true, color || by == 3);
            for (k, from) in line.chunks(j.w * by).enumerate() { let to = &mut px[(j.h - 1 - y - k) * step..][..j.w * 3]; if by == 3 { to.copy_from_slice(from); } else { for (c, &v) in to.chunks_mut(3).zip(from) { c.fill(v); } } }
        }
        if any {
            let mut info = [0u32; 10 + 256]; info[..4].copy_from_slice(&[40, j.w as u32, j.h as u32, 1 | 24 << 16]);
            if !color { let row = j.w.next_multiple_of(4); info[3] = 1 | 8 << 16; for k in 0..256 { info[10 + k] = k as u32 * 0x10101; } for y in 0..j.h { for x in 0..j.w { px[y * row + x] = px[y * step + x * 3]; } } }   // en grises, un tercio
            if unsafe { StretchDIBits(dc, 0, 0, tw, th, 0, 0, j.w as i32, j.h as i32, px.as_ptr(), info.as_ptr(), 0, 0x00CC_0020) } <= 0 { return false; }
        }
        if unsafe { EndPage(dc) } <= 0 { return false; }
    } false
}
/// La hoja de esa impresora.
fn sheet(dc: H) -> Vec<u32> { let cap = |k| unsafe { GetDeviceCaps(dc, k) }.max(0) as u32; paper::plan([cap(8), cap(10)], [cap(88), cap(90)], [cap(112), cap(113)]) }
fn start(dc: H, name: &str, out: Option<&str>) -> bool { let (name, out) = (wide(name), out.map(wide)); unsafe { StartDocW(dc, &Doc { n: size_of::<Doc>() as i32, name: name.as_ptr(), out: out.as_ref().map_or(null(), |o| o.as_ptr()), ty: null(), fl: 0 }) > 0 } }

/// `--imprimir`: el cuadro de Windows, delante de la ventana del navegador, y después las hojas. Cómo son se escribe por la salida.
pub fn print(args: &[String]) {
    #[repr(C)] struct Dlg { n: u32, own: H, mode: H, names: H, dc: H, fl: u32, from: u16, to: u16, min: u16, max: u16, copies: u16, inst: H, data: *const u16, hook: *const c_void, hook2: H, tpl: H, tpl2: H, h1: H, h2: H }
    unsafe extern "system" fn hook(w: H, m: u32, _: usize, l: isize) -> usize { if m == 0x110 { unsafe { SetWindowTextW(w, (*(l as *const Dlg)).data); } } 0 }   // con él sale el cuadro de siempre, que dice qué web es; el nuevo de Windows no deja
    let arg = |i: usize| args.get(i).map_or("", |s| s); let name = if arg(3).is_empty() { &crate::say::say("Página web") } else { arg(3) }; unsafe { SetProcessDpiAwarenessContext(-4); }
    let (dc, want, out) = if let Some(f) = shelf::lab("NAV_IMPRESORA") { (unsafe { CreateDCW(null(), wide("Microsoft Print to PDF").as_ptr(), null(), null()) }, None, Some(f.to_string_lossy().into_owned())) } else {   // las pruebas: sin cuadro ni papel
        let f = unsafe { GetProcAddress(LoadLibraryExW(wide("comdlg32.dll").as_ptr(), null_mut(), 0x800), c"PrintDlgW".as_ptr() as *const u8) }; if f.is_null() { return; } let ask: unsafe extern "system" fn(*mut Dlg) -> i32 = unsafe { transmute(f) }; let cap = wide(&if arg(4).is_empty() { crate::say::say("Imprimir").into_owned() } else { format!("{} {}", crate::say::say("Imprimir"), arg(4)) });
        let mut d: Dlg = unsafe { zeroed() }; (d.n, d.own, d.fl, d.from, d.to, d.min, d.max, d.copies, d.data, d.hook) = (size_of::<Dlg>() as u32, arg(2).parse::<usize>().unwrap_or(0) as H, 0x0014_1104, 1, 1, 1, 9999, 1, cap.as_ptr(), hook as *const c_void);
        if unsafe { ask(&mut d) } == 0 { return; } (d.dc, (d.fl & 2 != 0).then_some((d.from.min(d.to), d.from.max(d.to))), None)
    };
    let mut l = if dc.is_null() { return } else { sheet(dc) }; if let Some((a, b)) = want { l.extend([a as u32, b as u32]); } let Some(j) = paper::Job::of(&l) else { return }; 
    // La que guarda un archivo pregunta aquí dónde, en un cuadro que cuelga de la ventana que haya delante en este proceso: una sin tamaño, encima de la del navegador, que mientras tanto espera.
    let own = arg(2).parse::<usize>().unwrap_or(0) as H; let asks = out.is_none(); let top = if !asks { null_mut() } else { unsafe { let mut r = zeroed(); GetWindowRect(own, &mut r); EnableWindow(own, 0); let w = CreateWindowExW(0x80, wide("STATIC").as_ptr(), null(), 0x9000_0000, r.l + 60, r.t + 60, 0, 0, own, null_mut(), null_mut(), null_mut()); SetForegroundWindow(w); w } };
    let ok = start(dc, name, out.as_deref()); if asks { unsafe { EnableWindow(own, 1); DestroyWindow(top); } } if !ok { return; }
    let mut o = std::io::stdout(); let _ = writeln!(o, "{}", l.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")); let _ = o.flush();
    unsafe { if feed(dc, &j, std::io::stdin().lock()) { EndDoc(dc); } else { AbortDoc(dc); } DeleteDC(dc); }
}

/// Dos hojas de verdad, por la impresora de Windows que las guarda en un archivo; y una cortada a medias, que no deja nada.
#[cfg(test)] #[test] fn impresora() {
    let d = crate::tests::dir("impresora"); let f = d.join("a.pdf"); let go = |b: &[u8], f: &std::path::Path| unsafe { let dc = CreateDCW(null(), wide("Microsoft Print to PDF").as_ptr(), null(), null()); if dc.is_null() { return None; } let l = sheet(dc); let j = paper::Job::of(&l).unwrap(); assert!(start(dc, "prueba", Some(&f.to_string_lossy()))); let ok = feed(dc, &j, b); if ok { EndDoc(dc); } else { AbortDoc(dc); } DeleteDC(dc); Some(ok) };
    let j = unsafe { let dc = CreateDCW(null(), wide("Microsoft Print to PDF").as_ptr(), null(), null()); if dc.is_null() { return; } let l = sheet(dc); DeleteDC(dc); paper::Job::of(&l).unwrap() }; let mut b = vec![]; let mut o = paper::Press::new(&mut b, j.w);
    let mut p = crate::page::Page::new("https://a.com/x", b"<title>Hola</title><p>una<p style='break-before:page;color:#c00'>dos".to_vec(), crate::css::Env { s: 1., vw: 800., vh: 600., rem: 0., paper: false, cq: [0.; 2] }); p.update(); paper::web(&mut p, &j, &mut o).unwrap(); assert_eq!(o.sheets, 2); o.end().unwrap();
    assert_eq!(go(&b, &f), Some(true)); let mut n = 0; while std::fs::metadata(&f).map_or(0, |m| m.len()) < 1000 && n < 100 { std::thread::sleep(std::time::Duration::from_millis(100)); n += 1; } let s = std::fs::read(&f).unwrap(); assert!(s.starts_with(b"%PDF") && s.len() > 1000); assert_eq!(go(&b[..b.len() / 2], &d.join("b.pdf")), Some(false));
}
