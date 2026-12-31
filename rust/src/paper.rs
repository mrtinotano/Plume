//! Lo que se imprime. Una web se coloca otra vez, a lo ancho de la hoja y con sus reglas para papel, y se parte por donde no corte nada; un PDF ya viene en hojas.
//! Sale ya dibujado, solo puntos: quien habla con la impresora está fuera de la caja y no tiene que entender nada de la web.
use crate::css::{Env, Pos, Style};
use crate::layout::{Lay, Ty};
use crate::page::Page;
use crate::paint::{Canvas, font_at, font_family, paint_paper};
use crate::util::*;
use crate::{each, is};
use std::io::{self, Write};

/// Filas que van de una vez.
pub const BAND: usize = 256;
/// Las hojas que se mandan como mucho: una web que no parase llenaría el disco.
pub const LEAVES: usize = 9999;
/// La hoja: lo que mide en puntos la parte en la que se puede imprimir, cuántos hay por pulgada, y lo que falta por la izquierda y por arriba hasta el borde del papel; y las hojas que se quieren, de cuál a cuál (ninguna: todas).
#[derive(Clone, Debug, PartialEq)] pub struct Job { pub w: usize, pub h: usize, pub dpi: f32, pub off: [f32; 2], pub want: Vec<(u32, u32)> }
/// Los puntos que tiene como mucho una hoja: un A3 a 300 por pulgada, y algo más.
pub const MOST: usize = 24_000_000;
impl Job {
    pub fn of(l: &[u32]) -> Option<Job> { let &[w, h, dpi, x, y, ref r @ ..] = l else { return None }; let (a, b) = (w as usize, h as usize); (a > 50 && b > 50 && a < 40_000 && b < 40_000 && a * b <= MOST && (30..=2400).contains(&dpi)).then(|| Job { w: a, h: b, dpi: dpi as f32, off: [x.min(w) as f32, y.min(h) as f32], want: r.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect() }) }
    fn wants(&self, n: usize) -> bool { self.want.is_empty() || self.want.iter().any(|r| (r.0 as usize..=r.1 as usize).contains(&n)) }
}

/// Cómo dibujar la hoja de una impresora: lo que mide en sus puntos, cuántos tiene por pulgada a lo ancho y a lo alto, y lo que falta hasta el borde del papel. Nunca más de 400 por pulgada: con más no se ve mejor.
pub fn plan(px: [u32; 2], dpi: [u32; 2], off: [u32; 2]) -> Vec<u32> {
    let d = dpi.map(|d| d.max(1) as f64); let most = (MOST as f64 / (px[0] as f64 / d[0] * (px[1] as f64 / d[1])).max(1e-6)).sqrt(); let mut k = d[0] / (d[0] / 400.).ceil(); if k > most { k = most.floor() - 1.; } let at = |v: u32, i: usize| (v as f64 / d[i] * k).round() as u32; vec![at(px[0], 0), at(px[1], 1), k as u32, at(off[0], 0), at(off[1], 1)]
}

/// Por donde salen las hojas. Cada una empieza con un 1; luego, de `BAND` en `BAND` filas, un 0 si no hay nada, un 1 y sus grises, o un 2 y sus colores (azul, verde y rojo). Al acabar, un 0: si no llega, es que se ha cortado.
pub struct Press<W: Write> { o: W, w: usize, buf: Vec<u8>, pub sheets: usize }
impl<W: Write> Press<W> {
    pub fn new(o: W, w: usize) -> Self { Press { o, w, buf: vec![], sheets: 0 } }
    fn sheet(&mut self) -> io::Result<()> { self.sheets += 1; self.o.write_all(&[1]) }
    fn band(&mut self, px: &[u32]) -> io::Result<()> {
        debug_assert_eq!(px.len() % self.w, 0); let b = &mut self.buf; b.clear(); if px.iter().all(|&p| p & 0xFF_FFFF == 0xFF_FFFF) { return self.o.write_all(&[0]); }
        if px.iter().all(|&p| p >> 8 & 0xFFFF == p & 0xFFFF && p >> 16 & 255 == p & 255) { b.push(1); b.extend(px.iter().map(|&p| p as u8)); } else { b.push(2); b.extend(px.iter().flat_map(|&p| [p as u8, (p >> 8) as u8, (p >> 16) as u8])); } self.o.write_all(b)
    }
    pub fn end(mut self) -> io::Result<()> { self.o.write_all(&[0])?; self.o.flush() }
}

/// Algo que no se debe partir: de dónde a dónde. `line`: una línea de texto, que no se parte nunca; lo demás, sí, si ocupa casi una hoja.
struct Bit { top: f32, end: f32, line: bool }
/// Lo que hay que saber para partir una página: lo que va entero, dónde quiere ella cambiar de hoja, y hasta dónde llega.
#[derive(Default)] struct Cuts { l: Vec<Bit>, at: Vec<f32>, end: f32 }
impl Cuts {
    fn see(&mut self, p: &Page, b: Id, y: f32, see: [f32; 2], h: f32) {
        let (l, k): (&Lay, _) = (&p.lay, &p.lay.b[b]); let s: &Style = &p.sty.v[k.st as usize]; if s.pos == Pos::Fixed && !k.anon { return; } let own = !k.anon && !matches!(k.ty, Ty::Text | Ty::Inline); let y = y + k.y + l.fx.get(&b).and_then(|f| f.slide()).map_or(0., |s| s.1) + l.shift(b)[1];
        let mut add = |top: f32, end: f32, line: bool, whole: bool| if end > top && end > see[0] && top < see[1] && s.i.visible { let (top, end) = (top.max(see[0]), end.min(see[1])); self.end = self.end.max(end); if whole && (line || end - top < h * 0.85) { self.l.push(Bit { top, end, line }); } };
        for f in &k.frags { let f = &f; if !f.deco && l.b[f.b].ty == Ty::Text { add(y + f.y, y + f.y + f.h, true, true); } }
        if own {
            let tag = if k.node == NONE { 0 } else { p.dom.n[k.node].tag }; let head = is!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6"); let deck = s.bw.iter().any(|&w| w > 0.) || (s.i.exact && s.decorated());
            if matches!(k.ty, Ty::Img | Ty::Ctl | Ty::Row) || s.cut & 4 != 0 || (deck && k.h < h * 0.25) { add(y, y + k.h, false, true); } else if deck { add(y, y + k.h, false, false); }
            if head || s.cut & 8 != 0 { add(y, y + k.h + s.i.font_px * 2.5, false, true); }   // un título, con algo de lo que viene detrás
            if s.cut & 1 != 0 { self.at.push(y); } if s.cut & 2 != 0 { self.at.push(y + k.h); }
        }
        let see = if s.clip && own { [see[0].max(y), see[1].min(y + k.h)] } else { see }; each!(l.b, b, c, { if l.b[c].ty != Ty::Text { self.see(p, c, y, see, h); } });
    }
    /// De dónde a dónde va cada hoja, si caben `h` puntos en cada una. Cada corte se pone donde menos estropea: partir una línea es lo peor; luego, partir una foto o una fila; y luego, dejar media hoja en blanco.
    fn go(mut self, all: f32, h: f32) -> Vec<[f32; 2]> {
        let end = self.end.min(all); self.at.retain(|&a| a > 1. && a < end - 1.); self.at.sort_by(f32::total_cmp); let (mut o, mut y) = (vec![], 0.); let slack = h * 0.0012;
        // límite: mira todo en cada hoja; si alguna vez pesa en documentos enormes, guardar por dónde se va
        while y < end - 0.5 && o.len() < LEAVES {
            let (lo, hi) = (y + h * 0.15, (y + h).floor()); let mut c = end; if hi < end {
                let l: Vec<&Bit> = self.l.iter().filter(|b| b.end > lo && b.top < hi).collect(); let mut best = f32::MAX;
                for at in l.iter().flat_map(|b| [b.top.floor(), b.end.ceil()]).filter(|c| (lo..hi).contains(c)).chain([hi]) {
                    let (mut torn, mut lines) = (0f32, 0.); for b in &l { let in_ = (at - b.top).min(b.end - at); if b.line { lines += (in_ / (b.end - b.top) - 0.05).max(0.) * 10.; } else { torn = torn.max(if in_ > slack { 1. } else if in_ > slack * 0.2 { 0.05 } else { 0. }); } }
                    let cost = lines + torn + (hi - at) / h * 1.4; if cost < best { (best, c) = (cost, at); }
                }
            }
            if let Some(&a) = self.at.iter().find(|&&a| a > y + 1.) { c = c.min(a); } o.push([y, c]); y = c;
        }
        if o.is_empty() { o.push([0., end.max(1.)]); } o
    }
}

/// Lo de dentro de un marco de los que rellena la propia web (un tique, una factura), como página aparte. Se lleva las fotos de esta: hay que devolvérselas.
pub fn lone(p: &mut Page, n: Id) -> Option<Page> {
    let g = p.dom.guest(n)?; let mut q = Page::new(&p.url, [b"<!doctype html>", &p.dom.html_of(g, false)[..]].concat(), p.env); q.base.clone_from(&p.base); if q.title.is_empty() { q.title.clone_from(&p.title); }
    for s in &mut q.sheets { if let Some(o) = p.sheets.iter().find(|o| o.ready && !o.url.is_empty() && o.url == s.url) { s.text.clone_from(&o.text); } s.ready = true; } std::mem::swap(&mut p.im, &mut q.im); Some(q)
}

/// Imprime una web.
pub fn web<W: Write>(p: &mut Page, j: &Job, o: &mut Press<W>) -> io::Result<()> {
    let (mm, s) = (j.dpi / 25.4, j.dpi / 96.); let side = [0, 1].map(|i| (10. * mm - j.off[i]).max(0.).round()); let foot = (7. * mm).round(); let (w, h) = ((j.w as f32 - 2. * side[0]).max(50.), (j.h as f32 - 2. * side[1] - foot).max(50.)); let env = Env { s, vw: w, vh: h, rem: 0., paper: true, cq: [0.; 2] };
    p.on_paper(env, |p| {
        if p.lay.w > w * 1.01 { p.env.s = s * (w / p.lay.w).max(0.5); p.style_dirty = true; p.update(); }   // no cabe a lo ancho: más pequeño
        let mut c = Cuts::default(); if !p.lay.b.0.is_empty() { c.see(p, 0, 0., [0., p.lay.h], h); } let l = c.go(p.lay.h, h); let n = l.len();
        let f = font_at(font_family(b"system-ui"), round(j.dpi * 7.5 / 72.), 400, false); let place = if p.url.starts_with("data:") { String::new() } else { p.url.clone() }; let mut note = if p.title.is_empty() || place.is_empty() { format!("{}{place}", p.title) } else { format!("{} · {place}", p.title) };
        let wide = |s: &str| f.width(s); let most = w - wide("0000 / 0000") - 4. * mm; if wide(&note) > most { let mut e = 0; let mut x = wide("…"); for (i, ch) in note.char_indices() { x += wide(ch.encode_utf8(&mut [0; 4])); if x > most { break; } e = i + ch.len_utf8(); } note.truncate(e); note.push('…'); }
        for (i, [a, b]) in l.into_iter().enumerate().filter(|x| j.wants(x.0 + 1)) {
            o.sheet()?; for y in (0..j.h).step_by(BAND) {
                let k = BAND.min(j.h - y); let Some(mut c) = Canvas::new(j.w as i32, k as i32) else { return Err(io::ErrorKind::OutOfMemory.into()) }; c.gray = true; let top = side[1] - y as f32;
                paint_paper(p, &mut c, [side[0], top - a], [0, round(top), j.w as i32, round(top + b - a)]);
                let base = j.h as f32 - side[1] - (f.asc + f.desc) as f32 - y as f32; let num = format!("{} / {n}", i + 1); c.no_clip(); c.text(&f, side[0], base, &note, 0xFF55_5555, 0.); c.text(&f, side[0] + w - wide(&num), base, &num, 0xFF55_5555, 0.); o.band(&c.px)?;
            } p.im.shed();
        } Ok(())
    }).unwrap_or(Err(io::ErrorKind::Other.into()))
}

/// Imprime un PDF: cada página en una hoja, a su tamaño o, si no cabe, más pequeña; y tumbada, si así va mejor.
pub fn pdf<W: Write>(v: &mut crate::pdf::view::View, j: &Job, o: &mut Press<W>) -> io::Result<()> {
    for i in (0..v.pages()).filter(|i| j.wants(i + 1)).take(LEAVES) {
        let s = v.measure(i).map(|v| v * j.dpi / 72.); let (w, h) = (j.w as f32, j.h as f32); let lie = (s[0] > s[1]) != (w > h) && (s[0] > w || s[1] > h); let (a, b) = if lie { (h, w) } else { (w, h) }; let k = (a / s[0]).min(b / s[1]).min(1.); let (pw, ph) = (((s[0] * k) as usize).max(1), ((s[1] * k) as usize).max(1));
        o.sheet()?; let pic = v.plate(i, (pw, ph)); let (tw, th) = if lie { (ph, pw) } else { (pw, ph) }; let (x0, y0) = ((j.w - tw.min(j.w)) / 2, (j.h - th.min(j.h)) / 2); let mut c = vec![];
        for y in (0..j.h).step_by(BAND) {
            c.clear(); c.resize(BAND.min(j.h - y) * j.w, !0u32); if let Some(p) = &pic { for (r, to) in (y..).zip(c.chunks_mut(j.w)) { let Some(r) = r.checked_sub(y0).filter(|&r| r < th) else { continue }; let to = &mut to[x0..x0 + tw]; if lie { for (q, d) in to.iter_mut().enumerate() { *d = p.px[(ph - 1 - q) * pw + r]; } } else { to.copy_from_slice(&p.px[r * pw..][..pw]); } } } o.band(&c)?;
        }
    } Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// Lee lo que sale, como lo hace quien habla con la impresora.
    pub fn read(mut b: &[u8], j: &Job) -> Vec<Vec<u32>> {
        let mut o = vec![]; let mut take = |n: usize| { let (a, r) = b.split_at(n); b = r; a };
        while take(1)[0] == 1 { let mut px = vec![]; for y in (0..j.h).step_by(BAND) { let n = BAND.min(j.h - y) * j.w; match take(1)[0] { 0 => px.extend(vec![0xFFFFFF; n]), 1 => px.extend(take(n).iter().map(|&v| v as u32 * 0x10101)), 2 => px.extend(take(n * 3).chunks(3).map(|c| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16)), k => panic!("{k}") } } o.push(px); } assert!(b.is_empty()); o
    }
    fn job(w: usize, h: usize) -> Job { Job { w, h, dpi: 96., off: [38., 38.], want: vec![] } }
    fn page(h: &str) -> Page { let mut p = Page::new("https://a.com/x", h.as_bytes().to_vec(), Env { s: 1., vw: 800., vh: 600., rem: 0., paper: false, cq: [0.; 2] }); p.update(); p }
    fn run(p: &mut Page, j: &Job) -> Vec<Vec<u32>> { let mut b = vec![]; let mut o = Press::new(&mut b, j.w); web(p, j, &mut o).unwrap(); o.end().unwrap(); read(&b, j) }
    fn has(px: &[u32], f: impl Fn(u32) -> bool) -> usize { px.iter().filter(|&&p| f(p)).count() }

    /// Las medidas de la impresora se comprueban antes de reservar nada.
    #[test] fn papel_medidas() {
        let j = Job::of(&[700, 1000, 96, 20, 20, 2, 3, 5, 5]).unwrap(); assert_eq!((j.w, j.h, j.want.clone()), (700, 1000, vec![(2, 3), (5, 5)])); assert!(!j.wants(1) && j.wants(2) && j.wants(3) && !j.wants(4) && j.wants(5));
        for l in [&[][..], &[700, 1000, 96, 20], &[0, 1000, 96, 0, 0], &[u32::MAX, u32::MAX, 96, 0, 0], &[30_000, 30_000, 96, 0, 0], &[700, 1000, 0, 0, 0]] { assert_eq!(Job::of(l), None, "{l:?}"); }
    }
    /// De los puntos de cada impresora a los que hay que dibujar: láser, de tinta, de etiquetas y un plano enorme.
    #[test] fn papel_impresoras() {
        assert_eq!(plan([4760, 6814], [600, 600], [100, 100]), [2380, 3407, 300, 50, 50]); assert_eq!(plan([5760, 4000], [1440, 720], [144, 72]), [1440, 2000, 360, 36, 36]); assert_eq!(plan([812, 1218], [203, 203], [0, 0]), [812, 1218, 203, 0, 0]);
        let l = plan([20_000, 28_000], [600, 600], [0, 0]); assert!(Job::of(&l).is_some_and(|j| j.w * j.h > MOST * 9 / 10), "{l:?}"); assert!(Job::of(&plan([0, 0], [0, 0], [0, 0])).is_none());
    }
    /// Ninguna línea ni foto queda partida, la página cambia de hoja cuando lo pide, un título no se queda solo abajo, y no falta ni sobra nada.
    #[test] fn papel_cortes() {
        let cuts = |h: &str, room: f32| { let p = page(&format!("<style>*{{margin:0;font:20px/30px sans-serif}}</style>{h}")); let mut c = Cuts::default(); c.see(&p, 0, 0., [0., p.lay.h], room); c.go(p.lay.h, room) };
        let l = cuts(&"<p>Una línea".repeat(20), 100.); assert_eq!(l.len(), 7); for w in l.windows(2) { assert_eq!(w[0][1], w[1][0]); } for a in &l[..6] { assert!((a[1] - a[0] - 90.).abs() < 5. && a[1] % 30. < 5., "{l:?}"); } assert!(l[6][1] > 590. && l[6][1] <= 600.);
        assert_eq!(cuts("<p>a<p style='break-before:page'>b<p style='page-break-after:always'>c<p>d", 500.).iter().map(|a| a[0]).collect::<Vec<_>>(), [0., 30., 90.]);
        assert_eq!(cuts("<div style='height:60px'>a</div><h2>Título</h2><p>b<p>c<p>d", 100.)[1][0], 60., "el título baja con su párrafo");
        assert_eq!(cuts("<div style='height:60px'>a</div><div style='break-inside:avoid'><p>b<p>c</div>", 100.)[1][0], 60.); assert_eq!(cuts("<div style='height:60px'>a</div><table><tr><td>b<br>c</table>", 100.)[1][0], 62.);
        // filas que se pisan un punto, renglones muy juntos y dos columnas descuadradas: ni media hoja en blanco, ni hojas de nada
        let row = "<table style='margin-bottom:-1px'><tr><td style='height:26px'>fila</table>"; let l = cuts(&row.repeat(30), 300.); assert!(l[..l.len() - 1].iter().all(|a| a[1] - a[0] > 260.), "{l:?}");
        let l = cuts(&format!("<div style='line-height:18px;width:100px'>{}</div>", "una línea ".repeat(60)), 300.); assert!(l.len() > 2 && l[..l.len() - 1].iter().all(|a| a[1] - a[0] > 270.), "{l:?}");
        assert_eq!(cuts("<div style='height:999px'>a</div><div style='border:1px solid;height:40px'></div><p>b", 1000.)[1][0], 999., "el borde baja con su recuadro");
        let col = |m: u32| format!("<div style='float:left;width:300px;margin-top:{m}px'>{}</div>", "<p>línea".repeat(40)); let l = cuts(&(col(0) + &col(14)), 300.); assert!(l[..l.len() - 1].iter().all(|a| a[1] - a[0] > 240.), "{l:?}");
        let l = cuts("<div style='height:900px;border:1px solid'>a</div>", 100.); assert_eq!(l.len(), 10, "lo que no cabe se parte: {l:?}"); assert_eq!(cuts("", 100.).len(), 1); assert_eq!(cuts("<p>a<div style='height:0;overflow:hidden'><p style='height:900px'>b</div>", 100.).len(), 1, "lo que no se ve no gasta papel");
    }
    /// Una hoja lleva sus reglas de papel, sin fondos y con las letras claras oscurecidas, salvo que la página pida lo contrario; y la página de la pantalla queda igual.
    #[test] fn papel_web() {
        let j = job(794, 600); let mut p = page("<title>Hola</title><style>body{margin:0;background:#102030;color:#eee}#a{height:50px;background:#f00}#b{height:50px;background:#00f;print-color-adjust:exact}.no{display:none}@media print{.no{display:block}#c{display:none}}</style><div id=a>Texto claro</div><div id=b></div><p class=no>Solo en papel<p id=c>No<div style='height:1200px'></div><p>fin");
        let was = (p.lay.h, p.lay.b.0.len(), p.scroll); let l = run(&mut p, &j); assert_eq!((p.lay.h, p.lay.b.0.len(), p.scroll), was); assert!(!p.env.paper && l.len() == 3, "{}", l.len());
        let red = |p: u32| p >> 16 & 255 > 200 && p >> 8 & 255 < 50; let blue = |p: u32| p & 255 > 200 && p >> 16 & 255 < 50 && p >> 8 & 255 < 50; assert_eq!((has(&l[0], red), has(&l[0], blue)), (0, 50 * 794)); let dark = has(&l[0][..60 * 794], |p| p & 255 < 180); assert!(dark > 100, "letras: {dark}"); assert!(has(&l[1], |p| p & 255 < 200) > 50, "lleva pie");
        let some = Job { want: vec![(2, 2)], ..j.clone() }; let k = run(&mut p, &some); assert!(k.len() == 1 && k[0] == l[1], "solo la hoja que se pide");
        let l = run(&mut page("<style>body{margin:0}</style><div style='width:1400px;height:20px;background:#0a0;print-color-adjust:exact'></div>"), &j); let w = has(&l[0], |p| p >> 8 & 255 > 150 && p & 255 < 20) as f32; assert!((w / 794. - 20. * 794. / 1400.).abs() < 1.5, "lo ancho se encoge hasta caber: {w}");
    }
}
