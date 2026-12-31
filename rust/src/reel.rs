//! Fotos que se mueven: GIF, WebP y PNG animados. Del archivo se lee un cuadro cada vez, encima de lo que ya había: solo se guarda lo que se está viendo.
//! Como todo lo que llega de una web, puede estar hecho con mala idea: cada cuadro se comprueba antes de reservar nada.
use crate::page::Bitmap;
use crate::{pics, webp};

/// Un cuadro: dónde está en el archivo, dónde va en el lienzo, cuánto dura, qué queda al acabar (0: como está; 2: se borra; 3: lo que había antes) y si lo transparente deja ver lo de debajo.
#[derive(Clone, Debug, PartialEq)] pub struct Cut { pub at: usize, pub end: usize, pub r: [usize; 4], pub ms: u32, pub leave: u8, pub over: bool }
/// `now`: el que se ve. `turns`: vueltas que faltan (0: no para nunca).
pub struct Reel { w: usize, h: usize, cuts: Vec<Cut>, now: usize, turns: usize, still: bool, pub px: Option<Bitmap>, back: Option<Vec<u32>>, /** cuándo toca el siguiente */ pub due: f64, /** se ha pintado desde el último cambio */ pub shown: bool }
/// Por encima de esto se queda quieta: guardar el lienzo entero de una foto enorme no compensa.
const BIG: usize = 6_000_000; const MANY: usize = 5000;

fn be(b: &[u8], i: usize) -> Option<usize> { Some(u32::from_be_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?) as usize) }
/// Los cuadros de un PNG animado y cuántas vueltas da. Los datos de cada uno van de `at` a `end`, en uno o varios trozos.
fn apng(b: &[u8]) -> Option<(Vec<Cut>, usize)> {
    let (mut i, mut l, mut turns) = (8, Vec::<Cut>::new(), None); while let Some(n) = be(b, i) {
        let end = i.checked_add(12)?.checked_add(n)?; if end > b.len() { break; } let d = &b[i + 8..end - 4];
        match &b[i + 4..i + 8] { b"acTL" => turns = Some(be(d, 4)?), b"fcTL" => { turns?; if let Some(c) = l.last_mut() { c.end = i; } let k = |i| Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]) as u32); let (a, z) = (k(20)?, k(22)?); l.push(Cut { at: end, end, r: [be(d, 12)?, be(d, 16)?, be(d, 4)?, be(d, 8)?], ms: a * 1000 / if z == 0 { 100 } else { z }, leave: match d.get(24)? { 1 => 2, 2 => 3, _ => 0 }, over: d.get(25) == Some(&1) }); } b"IEND" => { if let Some(c) = l.last_mut() { c.end = i; } break; } _ => {} }
        i = end; if l.len() > MANY { return None; }
    } Some((l, turns?))
}
/// Ese cuadro, como si fuera un PNG suelto.
fn apng_cut(b: &[u8], c: &Cut) -> Option<Vec<u32>> {
    let mut o = b.get(..8)?.to_vec(); let mut put = |t: &[u8], d: &[&[u8]]| { o.extend((d.iter().map(|d| d.len()).sum::<usize>() as u32).to_be_bytes()); o.extend(t); d.iter().for_each(|d| o.extend(*d)); o.extend([0; 4]); };
    let mut i = 8; let mut data = vec![]; while let Some(n) = be(b, i) { let end = i.checked_add(12)?.checked_add(n)?; if end > b.len() || i >= c.end { break; } let (t, d) = (&b[i + 4..i + 8], &b[i + 8..end - 4]); match t { b"IHDR" => put(t, &[&(c.r[2] as u32).to_be_bytes(), &(c.r[3] as u32).to_be_bytes(), d.get(8..)?]), b"PLTE" | b"tRNS" => put(t, &[d]), b"IDAT" if i >= c.at => data.push(d), b"fdAT" if i >= c.at => data.push(d.get(4..)?), _ => {} } i = end; }
    put(b"IDAT", &data); put(b"IEND", &[]); pics::decode(&o, c.r[2] as i32, c.r[3] as i32)
}
impl Reel {
    /// Nada si es una foto normal.
    pub fn of(b: &[u8]) -> Option<Box<Reel>> {
        let (cuts, turns) = if b.starts_with(b"GIF8") { pics::gif_cuts(b, MANY)? } else if b.starts_with(b"RIFF") { webp::cuts(b, MANY)? } else if b.starts_with(b"\x89PNG") { apng(b)? } else { return None };
        let (w, h) = pics::size(b)?; let (w, h) = (w as usize, h as usize); if cuts.len() < 2 || w * h > BIG || cuts.iter().any(|c| c.r[2] == 0 || c.r[3] == 0 || c.r[0].checked_add(c.r[2]).is_none_or(|r| r > w) || c.r[1].checked_add(c.r[3]).is_none_or(|q| q > h)) { return None; }
        Some(Box::new(Reel { w, h, cuts, now: 0, turns, still: false, px: None, back: None, due: 0., shown: false }))
    }
    fn draw(&mut self, b: &[u8]) -> Option<()> {
        let c = self.cuts[self.now].clone(); let px = if b.starts_with(b"GIF8") { pics::gif_cut(b, c.at)? } else if b.starts_with(b"RIFF") { webp::cut(b.get(c.at..c.end)?)? } else { apng_cut(b, &c)? }; let [x, y, w, h] = c.r; if px.len() != w * h { return None; }
        let to = &mut self.px.as_mut()?.px; if c.leave == 3 { self.back = Some(to.clone()); }
        for (o, p) in to[y * self.w..].chunks_mut(self.w).zip(px.chunks(w)) { for (o, &p) in o[x..x + w].iter_mut().zip(p) { let a = p >> 24; *o = if a == 255 || !c.over { p } else if a == 0 { *o } else { let k = |s: u32| (p >> s & 255) + ((*o >> s & 255) * (255 - a) + 127) / 255; k(24).min(255) << 24 | k(16).min(255) << 16 | k(8).min(255) << 8 | k(0).min(255) }; } }
        Some(())
    }
    /// Pasa al siguiente si ya es su hora (`t`, en milésimas). Dice si ha cambiado el dibujo.
    pub fn step(&mut self, b: &[u8], t: f64) -> bool {
        if self.still || self.due > t { return false; } let first = self.px.is_none(); if first { let Some(m) = Bitmap::new(self.w as i32, self.h as i32, vec![0; self.w * self.h]) else { self.still = true; return false }; self.px = Some(m); self.now = 0; }
        else {
            let c = self.cuts[self.now].clone(); let [x, y, w, h] = c.r; if self.now + 1 == self.cuts.len() { if self.turns == 1 { self.still = true; return false; } self.turns = self.turns.saturating_sub(1); self.now = 0; if let Some(p) = &mut self.px { p.px.fill(0); } self.back = None; }
            else { self.now += 1; if let Some(p) = &mut self.px { match c.leave { 2 => for r in p.px[y * self.w..].chunks_mut(self.w).take(h) { r[x..x + w].fill(0); }, 3 => if let Some(b) = self.back.take() { p.px = b; }, _ => {} } } }
        }
        if self.draw(b).is_none() { self.still = true; } let ms = self.cuts[self.now].ms; self.due = t + if ms <= 10 { 100. } else { ms as f64 }; !first
    }
    /// Cuánto falta para que cambie, si se está viendo.
    pub fn wait(&self, t: f64) -> Option<f64> { (self.shown && !self.still).then_some((self.due - t).max(0.)) }
}

#[cfg(test)] mod tests {
    use super::*;
    /// De 3x2, hechas con Pillow: rojo entero, un punto verde encima, y azul en una esquina con el resto transparente.
    #[test] fn fotos_que_se_mueven() {
        for (name, b) in [("gif", &include_bytes!("datos/pruebas/mueve.gif")[..]), ("webp", include_bytes!("datos/pruebas/mueve.webp")), ("png", include_bytes!("datos/pruebas/mueve.png"))] {
            let mut r = Reel::of(b).unwrap_or_else(|| panic!("{name}: {:?}", if name == "png" { apng(b) } else { None })); assert_eq!((r.cuts.len(), r.w, r.h), (3, 3, 2), "{name}"); let hue = |p: u32| match p { 0 => '.', p => { let (r, g, b) = (p >> 16 & 255, p >> 8 & 255, p & 255); if r > 200 && g < 60 && b < 60 { 'r' } else if g > 200 && r < 60 && b < 60 { 'v' } else if b > 200 && r < 60 && g < 60 { 'a' } else { '?' } } };
            let mut t = 0.; let mut see = vec![]; for _ in 0..5 { r.step(b, t); see.push(r.px.as_ref().unwrap().px.iter().map(|&p| hue(p)).collect::<String>()); assert!(!r.step(b, t + 1.)); t = r.due; } assert_eq!(see[..4], ["rrrrrr", "vrrrrr", "vrrrra", "rrrrrr"], "{name}"); assert_eq!((see[4].clone(), t), (see[1].clone(), 50. + 60. + 70. + 50. + 60.), "{name}");
            // cortado o cambiado, ni falla ni se sale
            for n in 0..b.len() { if let Some(mut r) = Reel::of(&b[..n]) { for k in 0..4 { r.step(&b[..n], k as f64 * 1e3); } } let mut c = b.to_vec(); c[n] ^= 0x55; if let Some(mut r) = Reel::of(&c) { for k in 0..4 { r.step(&c, k as f64 * 1e6); } } c[n] = 255; if let Some(mut r) = Reel::of(&c) { for k in 0..4 { r.step(&c, k as f64 * 1e6); } } }
        }
        assert!(Reel::of(b"GIF89a").is_none() && Reel::of(b"").is_none());
    }
}
