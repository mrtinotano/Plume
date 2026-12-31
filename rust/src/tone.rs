//! Archivos de sonido que no son MP4: qué hay dentro de un MP3, un OGG o un WAV y a qué hora toca cada trozo. Y los sonidos que una web carga para mezclarlos ella (`Clip`).
//! No se fía de ningún número del archivo: todo lo que se lee puede faltar.
use crate::h264::R;
use crate::mp4::{self, Code, Got, Sample};
use crate::{aac, mp3, vorbis};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
const BAD: &str = "sonido dañado";

/// Descifra uno cualquiera: de cada trozo, sus muestras a dos canales.
pub struct Dec { pub rate: u32, k: D } enum D { Aac(aac::Dec), Mp3(mp3::Dec), Vorbis(vorbis::Dec), Pcm(i16, u16) }
impl Dec {
    pub fn new(c: &Code) -> Option<Dec> { Some(match c { Code::Aac(c) => { let d = aac::Dec::new(c).ok()?; Dec { rate: d.rate, k: D::Aac(d) } } Code::Mp3(r) => Dec { rate: *r, k: D::Mp3(mp3::Dec::new(*r)) }, Code::Vorbis(s) => Dec { rate: s.rate, k: D::Vorbis(vorbis::Dec::new(s.clone())) }, Code::Pcm(r, b, n) => Dec { rate: *r, k: D::Pcm(*b, *n) }, _ => return None }) }
    pub fn frame(&mut self, b: &[u8]) -> R<Vec<[f32; 2]>> { match &mut self.k { D::Aac(d) => d.frame(b), D::Mp3(d) => d.frame(b), D::Vorbis(d) => d.frame(b), D::Pcm(bits, n) => { let w = bits.unsigned_abs() as usize / 8; let one = |b: &[u8]| match (*bits, b) { (8, [a]) => (*a as f32 - 128.) / 128., (16, [a, b]) => i16::from_le_bytes([*a, *b]) as f32 / 32768., (24, [a, b, c]) => (i32::from_le_bytes([0, *a, *b, *c]) >> 8) as f32 / 8388608., (32, [a, b, c, d]) => i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2147483648., (-32, [a, b, c, d]) => f32::from_le_bytes([*a, *b, *c, *d]), (_, b) => b.try_into().map_or(0., f64::from_le_bytes) as f32 }; let n = *n as usize; Ok(b.chunks_exact(w * n).map(|s| { let l = one(&s[..w]); [l, if n > 1 { one(&s[w..2 * w]) } else { l }] }).collect()) } } }
}
/// Cuántos trozos antes hay que empezar para que el que se busca salga bien.
pub fn lead(c: &Code) -> usize { match c { Code::Mp3(_) => 9, Code::Pcm(..) => 0, _ => 1 } }

enum Kind { Mp3 { /** la cabecera del primero */ first: Option<mp3::Head> }, Wav { left: Option<u64>, code: Option<(u32, i16, u16)> }, Ogg { serial: Option<u32>, part: Vec<u8>, /** falta el principio del que se está juntando */ lost: bool, count: u32, id: Vec<u8>, setup: Option<Arc<vorbis::Setup>>, last: usize } }
/// Un archivo que se va leyendo por donde llega: se le va dando y suelta lo que ya se puede usar, como `mp4::Feed`.
pub struct Feed { kind: Kind, tail: Vec<u8>, /** cuánto ocupa entero */ size: u64, /** muestras que han salido ya, las que sobran al principio y en cuál se acaba (0: no se sabe) */ n: u64, skip: u64, end: u64, rate: f64 }
impl Feed {
    /// Mira cómo empieza. `None`: no es de los que se leen aquí.
    pub fn sniff(b: &[u8], size: u64) -> Option<Feed> {
        let kind = if b.starts_with(b"OggS") { Kind::Ogg { serial: None, part: vec![], lost: false, count: 0, id: vec![], setup: None, last: 0 } } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WAVE") { Kind::Wav { left: None, code: None } } else if b.starts_with(b"ID3") || mp3::head(b).is_some() { Kind::Mp3 { first: None } } else { return None };
        Some(Feed { kind, tail: vec![], size, n: 0, skip: 0, end: 0, rate: 1. })
    }
    fn sample(&mut self, n: usize, at: usize, len: usize) -> Sample { let s = Sample { dts: (self.n as f64 - self.skip as f64) / self.rate, late: 0., dur: (n as f64 / self.rate) as f32, key: true, at: at as u64, len: len as u32, code: 0, data: None }; self.n += n as u64; s }
    /// `last`: ya no llegará más.
    pub fn push(&mut self, d: &[u8], last: bool) -> R<Vec<Got>> {
        self.tail.extend_from_slice(d); let b = std::mem::take(&mut self.tail); let mut out = vec![]; let mut l = vec![]; let mut p = 0usize; let mut own = None;
        match &self.kind { Kind::Mp3 { .. } => self.mp3(&b, &mut p, last, &mut out, &mut l)?, Kind::Wav { .. } => self.wav(&b, &mut p, last, &mut out, &mut l)?, Kind::Ogg { .. } => own = Some(self.ogg(&b, &mut p, &mut out, &mut l)?) }
        self.tail = b[p.min(b.len())..].to_vec(); if !l.is_empty() { let data = Arc::new(own.unwrap_or_else(|| { let mut b = b; b.truncate(p); b })); for s in &mut l { s.data = Some(data.clone()); } out.push(Got::Some(0, l)); } Ok(out)
    }
    fn mp3(&mut self, b: &[u8], p: &mut usize, last: bool, out: &mut Vec<Got>, l: &mut Vec<Sample>) -> R<()> {
        loop {
            let r = &b[*p..]; if self.n == 0 && r.starts_with(b"ID3") { let Some(h) = r.get(..10) else { break }; let n = h[6..].iter().fold(0usize, |a, x| a << 7 | (x & 127) as usize) + if h[5] & 16 != 0 { 20 } else { 10 }; if r.len() < n { if last { return Err(BAD); } break; } *p += n; continue; }
            if r.len() < 4 { break; } let Kind::Mp3 { first } = &mut self.kind else { break }; let fits = |h: &mp3::Head| first.is_none_or(|f| f.rate == h.rate && f.n == h.n);
            // Uno solo puede parecerlo por casualidad: el siguiente también tiene que serlo.
            let Some(h) = mp3::head(r).filter(fits).filter(|h| r.get(h.size..h.size + 4).is_none_or(|x| mp3::head(x).is_some_and(|x| x.rate == h.rate) || x.starts_with(b"TAG") || first.is_some())) else { *p += 1; if first.is_none() && *p > 1 << 20 { return Err(BAD); } continue }; if r.len() < h.size { if last { *p = b.len(); } break; }
            if first.is_none() {
                *first = Some(h); self.rate = h.rate as f64; let x = 4 + if r[1] & 1 == 0 { 2 } else { 0 } + mp3::side(&h); let u = |i: usize| r.get(i..i + 4).map_or(0, |v| u32::from_be_bytes(v.try_into().unwrap())); let mut total = 0u64; let tag = matches!(r.get(x..x + 4), Some(b"Xing" | b"Info")); let old = r.get(36..40) == Some(b"VBRI");
                if tag { let f = u(x + 4); let mut q = x + 8; if f & 1 != 0 { total = u(q) as u64 * h.n as u64; q += 4; } if f & 2 != 0 { q += 4; } if f & 4 != 0 { q += 100; } if f & 8 != 0 { q += 4; } if matches!(r.get(q..q + 4), Some(b"LAME" | b"Lavf" | b"Lavc")) && r.len() > q + 24 { let v = u(q + 20) & 0xFF_FFFF; let (a, z) = (v as u64 >> 12, v as u64 & 0xFFF); self.skip = a + 529; total = total.saturating_sub(a + z); self.end = total + self.skip; } } else if old { total = u(50) as u64 * h.n as u64; }
                let dur = if total > 0 { total as f64 / self.rate } else { self.size.saturating_sub(*p as u64) as f64 * 8. / (h.kbps as f64 * 1000.) }; out.push(Got::Head(vec![(false, Arc::new(Code::Mp3(h.rate)), (0, 0))], dur)); if tag || old { *p += h.size; continue; }
            }
            if self.end == 0 || self.n < self.end { let n = if self.end > 0 { (self.end - self.n).min(h.n as u64) as usize } else { h.n }; let s = self.sample(n, *p, h.size); l.push(s); } *p += h.size;
        } if last && matches!(self.kind, Kind::Mp3 { first: None }) { Err(BAD) } else { Ok(()) }
    }
    fn wav(&mut self, b: &[u8], p: &mut usize, last: bool, out: &mut Vec<Got>, l: &mut Vec<Sample>) -> R<()> {
        if self.n == 0 && *p == 0 && b.starts_with(b"RIFF") { *p = 12; } let u = |i: usize, n: usize| b.get(i..i + n).map(|v| v.iter().rev().fold(0u64, |a, x| a << 8 | *x as u64)); loop {
            let Kind::Wav { left, code } = &mut self.kind else { break }; if let (Some(n), Some((_, bits, ch))) = (*left, *code) { let w = bits.unsigned_abs() as usize / 8 * ch as usize; let have = (b.len() - *p).min(n.min(usize::MAX as u64) as usize); let k = (have / w).min(1024); if k == 0 || k < 1024 && !last && (have as u64) < n { if have as u64 == n || last { *p = b.len(); } break; } *left = Some(n - (k * w) as u64); let s = self.sample(k, *p, k * w); l.push(s); *p += k * w; continue; }
            let (Some(t), Some(n)) = (b.get(*p..*p + 4), u(*p + 4, 4)) else { break }; let at = *p + 8; match t {
                b"fmt " => { let f = |i, n| u(at + i, n).ok_or(BAD); let (mut tag, ch, rate, bits) = (f(0, 2)?, f(2, 2)? as u16, f(4, 4)? as u32, f(14, 2)? as i16); if tag == 0xFFFE { tag = f(24, 2)?; } let bits = match (tag, bits) { (1, 8 | 16 | 24 | 32) => bits, (3, 32 | 64) => -bits, _ => return Err("sonido WAV de una clase que no se sabe leer") }; if !(1..=32).contains(&ch) || !(1000..=384_000).contains(&rate) { return Err(BAD); } *code = Some((rate, bits, ch)); self.rate = rate as f64; }
                b"data" => { let (rate, bits, ch) = code.ok_or(BAD)?; let n = if n == 0 || n >= 0xFFFF_FF00 { u64::MAX } else { n }; *left = Some(n); *p = at; let w = bits.unsigned_abs() as u64 / 8 * ch as u64; let real = n.min(self.size.saturating_sub(at as u64)); out.push(Got::Head(vec![(false, Arc::new(Code::Pcm(rate, bits, ch)), (0, 0))], (real / w) as f64 / rate as f64)); continue; } _ => {}
            } let n = n + (n & 1); if at as u64 + n > b.len() as u64 { if last { return Err(BAD); } break; } *p = at + n as usize;
        } if last && matches!(self.kind, Kind::Wav { left: None, .. }) { Err(BAD) } else { Ok(()) }
    }
    /// Los trozos vienen repartidos en páginas: los junta, y devuelve dónde.
    fn ogg(&mut self, b: &[u8], p: &mut usize, out: &mut Vec<Got>, l: &mut Vec<Sample>) -> R<Vec<u8>> {
        let mut all = vec![]; loop {
            let r = &b[*p..]; if r.len() < 27 { break; } if !r.starts_with(b"OggS") { *p += 1; continue; } let segs = r[26] as usize; let Some(t) = r.get(27..27 + segs) else { break }; let body: usize = t.iter().map(|v| *v as usize).sum(); let Some(d) = r.get(27 + segs..27 + segs + body) else { break }; *p += 27 + segs + body;
            let (flags, grain, who) = (r[5], i64::from_le_bytes(r[6..14].try_into().unwrap()), u32::from_le_bytes(r[14..18].try_into().unwrap())); let Kind::Ogg { serial, part, lost, .. } = &mut self.kind else { break }; if serial.is_none() && flags & 2 != 0 && d.starts_with(b"\x01vorbis") { *serial = Some(who); } if *serial != Some(who) { continue; }
            if flags & 1 == 0 { part.clear(); *lost = false; } else if part.is_empty() { *lost = true; } let mut at = 0; for &n in t { let Kind::Ogg { part, lost, .. } = &mut self.kind else { break }; part.extend_from_slice(&d[at..at + n as usize]); at += n as usize; if part.len() > 4 << 20 { return Err(BAD); } if n < 255 { let v = std::mem::take(part); if !std::mem::take(lost) { self.packet(v, &mut all, out, l)?; } } }
            // La última página dice cuántas muestras valen: las que pasen de ahí sobran.
            if flags & 4 != 0 && grain >= 0 && (grain as u64) < self.n { let end = grain as f64 / self.rate; l.retain(|s| s.dts < end); if let Some(s) = l.last_mut() { s.dur = s.dur.min((end - s.dts) as f32); } self.n = grain as u64; }
        } Ok(all)
    }
    fn packet(&mut self, v: Vec<u8>, all: &mut Vec<u8>, out: &mut Vec<Got>, l: &mut Vec<Sample>) -> R<()> {
        let Kind::Ogg { count, id, setup, last, .. } = &mut self.kind else { return Ok(()) }; *count = count.saturating_add(1); match *count {
            1 => { vorbis::first(&v)?; *id = v; } 2 => {} 3 => { let s = Arc::new(vorbis::Setup::new(id, &v)?); let (_, _, kbps, _) = vorbis::first(id)?; self.rate = s.rate as f64; let dur = if kbps > 0 && kbps < 1 << 24 { self.size as f64 * 8. / kbps as f64 } else { 0. }; out.push(Got::Head(vec![(false, Arc::new(Code::Vorbis(s.clone())), (0, 0))], dur)); *setup = Some(s); }
            _ => { let Some(n) = setup.as_ref().ok_or(BAD)?.block(&v) else { return Ok(()) }; let many = if *last > 0 { (*last + n) / 4 } else { 0 }; *last = n; let at = all.len(); all.extend_from_slice(&v); let mut s = self.sample(many, at, v.len()); if many == 0 { s.dts -= 0.01; s.dur = 0.01; } l.push(s); }   // el primero no suena, pero hace falta para el siguiente
        } Ok(())
    }
}
/// Para leer un archivo seguido, sea del tipo que sea.
pub enum Any { Mp4(mp4::Feed), Tone(Feed) } impl Any { pub fn push(&mut self, d: &[u8], last: bool) -> R<Vec<Got>> { match self { Any::Mp4(f) => f.push(d), Any::Tone(f) => f.push(d, last) } } }

/// Un sonido cargado por una web para mezclarlo ella. Los largos se guardan sin descifrar, que ocupan diez veces menos, y se van descifrando al sonar.
pub struct Clip { pub rate: u32, pub chans: usize, pub len: usize, body: Body, /** lo que ocupa */ room: Room } enum Body { /** ya descifrado: las muestras de sus canales, alternas */ Flat(Vec<i16>), /** calculado por un guion: un canal tras otro */ Loose(Vec<Vec<f32>>), Packs(Arc<Code>, Vec<Sample>) }
/// A partir de cuántos segundos se guarda sin descifrar.
const LONG: usize = 12;
/// Memoria que una web tiene ocupada con sonidos, fuera de la de sus guiones. Con tope: a partir de ahí no hay más.
pub struct Room(usize); static USED: AtomicUsize = AtomicUsize::new(0); const FULL: usize = 256 << 20;
impl Room { pub fn take(n: usize) -> Option<Room> { let r = Room(n); if USED.fetch_add(n, Ordering::Relaxed) + n > FULL { None } else { Some(r) } } }
impl Drop for Room { fn drop(&mut self) { USED.fetch_sub(self.0, Ordering::Relaxed); } }
impl Clip {
    pub fn loose(rate: u32, l: Vec<Vec<f32>>) -> Option<Clip> { let len = l.first()?.len(); if l.iter().any(|c| c.len() != len) { return None; } Some(Clip { rate, chans: l.len(), len, room: Room::take(len * l.len() * 4)?, body: Body::Loose(l) }) }
    pub fn same(&self, rate: u32, l: &[Vec<f32>]) -> bool { self.rate == rate && matches!(&self.body, Body::Loose(m) if m == l) }
    /// Un canal, a esa frecuencia y con ese largo.
    pub fn channel(self: Arc<Self>, i: usize, len: usize, rate: f64) -> Vec<f32> { let k = self.rate as f64 / rate; let i = i.min(1); let mut r = Reader::new(self); (0..len).map(|n| { let x = n as f64 * k; let j = x as i64; let f = (x - j as f64) as f32; let a = r.get(j)[i]; if f == 0. { a } else { a + (r.get(j + 1)[i] - a) * f } }).collect() }
    pub fn bytes(&self) -> usize { self.room.0 }
    /// Lee un archivo entero.
    pub fn open(b: Vec<u8>) -> R<Clip> {
        let size = b.len() as u64; let whole = Room::take(b.len()).ok_or(BAD)?; let (code, list) = if let Some(mut f) = Feed::sniff(&b, size) { let mut code = None; let mut list = vec![]; for g in f.push(&b, true)? { match g { Got::Head(t, _) => code = t.into_iter().next().map(|t| t.1), Got::Some(_, l) => list = l } } drop(b); (code.ok_or(BAD)?, list) } else {
            let mut at = 0u64; let mut all = None; while let Some((t, h, n)) = b.get(at as usize..).and_then(mp4::head) { let n = if n == 0 { size - at } else { n }; if &t == b"moov" { all = Some(mp4::open(b.get(at as usize + h..(at + n).min(size) as usize).ok_or(BAD)?)?.0); break; } at = at.saturating_add(n); if at >= size { break; } }
            let t = all.ok_or(BAD)?.into_iter().find(|t| !t.video && matches!(*t.code, Code::Aac(_))).ok_or(BAD)?; let mut list = t.list; if list.is_empty() { let mut f = mp4::Feed::default(); for g in f.push(&b)? { if let Got::Some(_, l) = g { list.extend(l); } } } else { let d = Arc::new(b); for s in &mut list { s.data = Some(d.clone()); } } (t.code, list)
        };
        let mut d = Dec::new(&code).ok_or(BAD)?; let rate = d.rate; let end = list.last().map_or(0., |s| s.end()); let len = (end * rate as f64).round().clamp(0., 1e10) as usize; if len == 0 { return Err(BAD); }
        let chans = match &*code { Code::Pcm(_, _, n) => (*n as usize).min(2), Code::Vorbis(s) => s.chans.min(2), Code::Mp3(_) => list.iter().find_map(|s| mp3::head(s.bytes()?)).map_or(2, |h| h.chans), Code::Aac(c) => aac::Dec::new(c)?.chans.clamp(1, 2), _ => return Err(BAD) };
        if len > LONG * rate as usize { let ok = list.iter().take(12).filter(|s| s.bytes().is_some_and(|b| d.frame(b).is_ok())).count(); if ok == 0 { return Err(BAD); } return Ok(Clip { rate, chans, len, body: Body::Packs(code, list), room: whole }); }
        let room = Room::take(len * chans * 2).ok_or(BAD)?; let mut v = Vec::with_capacity(len * chans); let mut bad = 0; for s in &list { let from = (-s.dts * rate as f64).round().max(0.) as usize; let l = d.frame(s.bytes().ok_or(BAD)?).unwrap_or_else(|_| { bad += 1; vec![[0.; 2]; (s.dur as f64 * rate as f64).round() as usize] }); for s in l.iter().skip(from) { for x in &s[..chans] { v.push((x * 32768.).clamp(-32768., 32767.) as i16); } } }
        if bad == list.len() { return Err(BAD); } v.resize(len * chans, 0); v.shrink_to_fit(); Ok(Clip { rate, chans, len, body: Body::Flat(v), room })
    }
}
/// Por dónde se va leyendo un `Clip`.
pub struct Reader { pub clip: Arc<Clip>, /** de los guardados sin descifrar: quien descifra, cuál toca, y las muestras que tiene a mano desde cuál */ dec: Option<Dec>, next: usize, buf: Vec<[f32; 2]>, from: i64 }
impl Reader {
    pub fn new(clip: Arc<Clip>) -> Reader { Reader { clip, dec: None, next: 0, buf: vec![], from: 0 } }
    /// La muestra número `i`, a dos canales; fuera, silencio.
    #[inline] pub fn get(&mut self, i: i64) -> [f32; 2] {
        if i < 0 || i >= self.clip.len as i64 { return [0.; 2]; } let u = i as usize; match &self.clip.body { Body::Flat(v) => { const K: f32 = 1. / 32768.; if self.clip.chans == 1 { let x = v[u] as f32 * K; [x, x] } else { [v[u * 2] as f32 * K, v[u * 2 + 1] as f32 * K] } } Body::Loose(l) => [l[0][u], l.get(1).unwrap_or(&l[0])[u]], Body::Packs(..) => { let k = i - self.from; if k >= 0 && (k as usize) < self.buf.len() { return self.buf[k as usize]; } self.load(i); self.buf.get((i - self.from).max(0) as usize).copied().unwrap_or([0.; 2]) } }
    }
    fn load(&mut self, i: i64) {
        let c = self.clip.clone(); let Body::Packs(code, list) = &c.body else { return }; let r = c.rate as f64; let end = self.from + self.buf.len() as i64;
        if self.dec.is_none() || i < self.from || i > end + 4096 { let k = list.partition_point(|s| (s.dts * r).round() as i64 <= i).saturating_sub(1); self.next = k.saturating_sub(lead(code)); self.dec = Dec::new(code); self.buf.clear(); self.from = list.get(self.next).map_or(0, |s| (s.dts * r).round() as i64); }
        while self.from + self.buf.len() as i64 <= i { let (Some(s), Some(d)) = (list.get(self.next), &mut self.dec) else { return }; self.next += 1; let n = (s.dur as f64 * r).round() as usize; let mut v = s.bytes().and_then(|b| d.frame(b).ok()).unwrap_or_default(); v.resize(n, [0.; 2]); let cut = self.buf.len().saturating_sub(8); self.buf.drain(..cut); self.from += cut as i64; self.buf.append(&mut v); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// El mismo sonido de cuatro décimas en MP3 y en OGG: a la izquierda 1000 Hz, a la derecha 300. Entero, a pedacitos y desde el medio tiene que salir lo mismo.
    #[test] fn mp3_y_ogg() {
        for (b, lose) in [(&include_bytes!("datos/prueba.mp3")[..], 0.05), (&include_bytes!("datos/prueba.ogg")[..], 0.05)] {
            let c = Arc::new(Clip::open(b.to_vec()).unwrap()); assert_eq!((c.rate, c.chans, c.len), (44100, 2, 17640)); let mut r = Reader::new(c.clone());
            for (ch, hz, amp) in [(0, 1000., 0.5), (1, 300., 0.25)] { let e = (1000..16000).map(|i| (r.get(i)[ch] - amp * (i as f64 * hz * std::f64::consts::TAU / 44100.).sin() as f32).abs()).fold(0., f32::max); assert!(e < lose, "canal {ch}: {e}"); }
            let mut f = Feed::sniff(b, b.len() as u64).unwrap(); let mut l = vec![]; let mut code = None; for (i, p) in b.chunks(97).enumerate() { for g in f.push(p, (i + 1) * 97 >= b.len()).unwrap() { match g { Got::Head(t, _) => code = Some(t[0].1.clone()), Got::Some(_, s) => l.extend(s) } } }
            let packs = Arc::new(Clip { rate: 44100, chans: 2, len: 17640, body: Body::Packs(code.unwrap(), l), room: Room::take(1).unwrap() }); let mut q = Reader::new(packs); for i in (9000..17000).chain(300..2000) { let (a, b) = (r.get(i), q.get(i)); assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3, "{i}: {a:?} {b:?}"); }
        }
    }
    /// Archivos rotos de mil maneras: pueden no sonar, pero no tirar nada ni eternizarse.
    #[test] fn archivos_rotos() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x44\xac\0\0\0\0\0\0\x04\0\x10\0data\0\x02\0\0".to_vec(); wav.extend([7; 512]); let t = std::time::Instant::now(); let mut s = 7u32; let mut rnd = |n: usize| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; s as usize % n.max(1) }; let mut good = 0;
        for b in [&include_bytes!("datos/prueba.mp3")[..], include_bytes!("datos/prueba.ogg"), &wav] { for k in 0..400 { let mut v = b.to_vec(); for _ in 0..1 + rnd(12) { let i = if k % 2 == 0 { rnd(v.len()) } else { rnd(v.len().min(400)) }; v[i] = rnd(256) as u8; } if k % 3 == 0 { v.truncate(rnd(v.len())); } if let Ok(c) = Clip::open(v) { let c = Arc::new(c); let n = c.len as i64; let mut r = Reader::new(c); for i in (0..n.min(200_000)).step_by(7).chain([n - 1, n, -1, 5]) { let v = r.get(i); assert!(v[0].is_finite() && v[1].is_finite()); } good += 1; } } }
        assert!(good > 200, "{good}"); assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
    }
    /// Para comparar con otro programa: descifra los archivos de una carpeta y deja al lado lo que sale.
    #[test] #[ignore] fn laboratorio() {
        let Ok(dir) = std::env::var("NAV_SON") else { return }; for f in std::fs::read_dir(dir).unwrap() { let p = f.unwrap().path(); if !matches!(p.extension().and_then(|e| e.to_str()), Some("mp3" | "ogg" | "wav" | "m4a")) { continue; } let t = std::time::Instant::now(); let b = std::fs::read(&p).unwrap();
            match Clip::open(b) { Err(e) => println!("{} ERROR {e}", p.display()), Ok(c) => { let c = Arc::new(c); let (n, a) = (c.len, t.elapsed()); let mut r = Reader::new(c.clone()); let mut o = Vec::with_capacity(n * 8); for i in 0..n as i64 { for v in r.get(i) { o.extend(v.to_le_bytes()); } } let all = t.elapsed(); std::fs::write(p.with_extension(format!("{}.f32", p.extension().unwrap().to_str().unwrap())), o).unwrap(); println!("{} {} Hz {} canales {:.3} s, guardado {} KB, abrir {:.1} ms, todo {:.1} ms", p.file_name().unwrap().to_str().unwrap(), c.rate, c.chans, n as f64 / c.rate as f64, c.bytes() >> 10, a.as_secs_f64() * 1e3, all.as_secs_f64() * 1e3); } } }
    }
}
