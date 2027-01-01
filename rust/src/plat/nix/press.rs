//! Imprimir fuera de Windows: las hojas que manda la web, ya dibujadas, se guardan en un PDF. En Linux lo abre el programa que tenga la persona para verlos, que es quien conoce sus impresoras; en los demás se le da al sistema, que saca su cuadro de imprimir, y luego se borra.
use crate::paper;
use std::io::{PipeWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Por dónde mandar las hojas, y cómo son: A4 o, donde se usa, carta.
pub fn start(name: &str) -> Option<(PipeWriter, Vec<u32>)> {
    let size = if crate::say::locale() == "en-US" { [2550, 3300] } else { [2480, 3508] }; let edge = 118; let l = paper::plan([size[0] - 2 * edge, size[1] - 2 * edge], [300; 2], [edge; 2]); let j = paper::Job::of(&l)?; let (r, w) = std::io::pipe().ok()?; let to = place(name)?;
    std::thread::Builder::new().stack_size(128 << 10).spawn(move || { if std::fs::File::create_new(&to).is_ok_and(|f| bind(&j, std::io::BufReader::new(r), std::io::BufWriter::new(f)).is_some()) { super::view(&to); } else { let _ = std::fs::remove_file(&to); } }).ok()?; Some((w, l))
}
fn place(name: &str) -> Option<PathBuf> { let d = if cfg!(target_os = "linux") { super::folder()? } else { std::env::temp_dir() }; let _ = std::fs::create_dir_all(&d); let n = crate::save::tidy(&format!("{}.pdf", name.trim().chars().take(80).collect::<String>())); let n = n.strip_suffix(".pdf").unwrap_or(&n); (0..1000).map(|k| d.join(if k == 0 { format!("{n}.pdf") } else { format!("{n} ({k}).pdf") })).find(|p: &PathBuf| !Path::exists(p)) }
/// Aprieta las repeticiones, que en una hoja es casi todo: el blanco.
fn pack(b: &[u8], o: &mut Vec<u8>) { let mut i = 0; while i < b.len() { let run = b[i..].iter().take(128).take_while(|&&c| c == b[i]).count(); if run > 2 { o.extend([(257 - run) as u8, b[i]]); i += run; } else { let mut n = 1; while n < 128 && i + n < b.len() && !(i + n + 2 < b.len() && b[i + n] == b[i + n + 1] && b[i + n] == b[i + n + 2]) { n += 1; } o.push(n as u8 - 1); o.extend(&b[i..i + n]); i += n; } } }
/// Junta las hojas en un PDF. Nada: se han cortado.
fn bind(j: &paper::Job, mut r: impl Read, mut w: impl Write) -> Option<()> {
    let (mut at, mut out) = (vec![0usize; 3], 0); let mut put = |b: &[u8]| { out += b.len(); w.write_all(b).ok().map(|_| out) }; put(b"%PDF-1.4\n")?; let k = 72. / j.dpi; let (pw, ph) = ((j.w as f32 + 2. * j.off[0]) * k, (j.h as f32 + 2. * j.off[1]) * k); let byte = |r: &mut dyn Read| { let mut b = [0]; r.read_exact(&mut b).ok().map(|_| b[0]) }; let mut pages = vec![];
    for _ in 0..=paper::LEAVES {
        match byte(&mut r)? { 0 => break, 1 => {} _ => return None } let (mut draw, mut pics) = (String::new(), String::new());
        for y in (0..j.h).step_by(paper::BAND) {
            let n = paper::BAND.min(j.h - y); let by = match byte(&mut r)? { 0 => continue, 1 => 1, 2 => 3, _ => return None }; let mut b = vec![0; j.w * by * n]; r.read_exact(&mut b).ok()?; if by == 3 { for p in b.as_chunks_mut::<3>().0 { p.swap(0, 2); } } let mut z = vec![]; for l in b.chunks(j.w * by) { pack(l, &mut z); } z.push(128);
            let id = at.len(); at.push(put(b"")?); put(format!("{id} 0 obj\n<</Type/XObject/Subtype/Image/Width {}/Height {n}/BitsPerComponent 8/ColorSpace/Device{}/Filter/RunLengthDecode/Length {}>>stream\n", j.w, if by == 3 { "RGB" } else { "Gray" }, z.len()).as_bytes())?; put(&z)?; put(b"\nendstream\nendobj\n")?;
            pics += &format!("/I{id} {id} 0 R"); draw += &format!("q {:.3} 0 0 {:.3} {:.3} {:.3} cm /I{id} Do Q\n", j.w as f32 * k, n as f32 * k, j.off[0] * k, ph - (j.off[1] + (y + n) as f32) * k);
        }
        let id = at.len(); at.extend([put(b"")?, 0]); put(format!("{id} 0 obj\n<</Length {}>>stream\n{draw}endstream\nendobj\n", draw.len()).as_bytes())?; at[id + 1] = put(b"")?; pages.push(id + 1); put(format!("{} 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 {pw:.2} {ph:.2}]/Contents {id} 0 R/Resources<</XObject<<{pics}>>>>>>\nendobj\n", id + 1).as_bytes())?;
    }
    if pages.is_empty() { return None; } at[1] = put(b"")?; put(b"1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n")?; at[2] = put(b"")?; put(format!("2 0 obj\n<</Type/Pages/Count {}/Kids[{}]>>\nendobj\n", pages.len(), pages.iter().map(|p| format!("{p} 0 R ")).collect::<String>()).as_bytes())?;
    let x = put(b"")?; put(format!("xref\n0 {}\n0000000000 65535 f \n{}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF\n", at.len(), at[1..].iter().map(|a| format!("{a:010} 00000 n \n")).collect::<String>(), at.len()).as_bytes())?; w.flush().ok()
}
#[cfg(test)] #[test] fn encuadernar() {
    let j = paper::Job::of(&[60, 300, 72, 6, 6]).unwrap(); let mut s = vec![1, 1]; for y in 0..256usize { s.extend((0..60).map(|x| if x < 30 && y < 100 { 0u8 } else { 255 })); } s.push(2); for _ in 0..44 * 60 { s.extend([255, 0, 0]); } s.extend([1, 0, 0, 0]); let mut o = vec![]; bind(&j, &s[..], &mut o).unwrap(); assert!(bind(&j, &s[..900], &mut vec![]).is_none() && bind(&j, &[0u8][..], &mut vec![]).is_none());
    let mut z = vec![]; pack(b"aaaabcdddde", &mut z); assert_eq!(z, [253, b'a', 1, b'b', b'c', 253, b'd', 0, b'e']); let d = crate::pdf::Doc::open(o, b"").ok().unwrap(); assert_eq!(d.pages.len(), 2);
}
