//! Lector de MP4: qué pistas trae un archivo, y dónde está y a qué hora toca cada trozo de imagen o de sonido. También los que llegan a pedazos.
//! No se fía de ningún número del archivo: todo lo que se lee puede faltar.
use crate::h264::R;
use std::sync::Arc;
const BAD: &str = "vídeo dañado"; const MANY: usize = 4_000_000;

pub enum Code { /** a qué frecuencia */ Mp3(u32), Vorbis(Arc<crate::vorbis::Setup>), /** frecuencia, bits de cada número (negativo: con decimales) y canales */ Pcm(u32, i16, u16), /** cuántos bytes dice cada pieza que ocupa, y las fichas de la imagen */ Avc(usize, Vec<Vec<u8>>), Aac(Vec<u8>), Other(String) }
/// Un trozo: una imagen, o un instante de sonido. Horas en segundos.
#[derive(Clone)] pub struct Sample { pub dts: f64, /** cuánto después de descifrarse se enseña */ pub late: f32, pub dur: f32, pub key: bool, pub at: u64, pub len: u32, pub code: u16, pub data: Option<Arc<Vec<u8>>> }
impl Sample { pub fn pts(&self) -> f64 { self.dts + self.late as f64 } pub fn end(&self) -> f64 { self.pts() + self.dur as f64 } pub fn bytes(&self) -> Option<&[u8]> { self.data.as_ref()?.get(self.at as usize..self.at as usize + self.len as usize) } }
pub struct Track { id: u32, pub video: bool, /** cuartos de vuelta con los que hay que enseñarla */ pub turn: u8, scale: f64, shift: f64, pub code: Arc<Code>, pub size: (u32, u32), /** los del archivo, si vienen ya en la cabecera */ pub list: Vec<Sample>, /** lo que valen por defecto: duración, tamaño y señales */ base: [u32; 3], next: f64 }

fn be(b: &[u8], at: usize, n: usize) -> R<u64> { b.get(at..at.checked_add(n).ok_or(BAD)?).map(|s| s.iter().fold(0, |a, x| a << 8 | *x as u64)).ok_or(BAD) }
fn u4(b: &[u8], at: usize) -> R<u32> { be(b, at, 4).map(|v| v as u32) }
/// La caja que empieza en `b`: nombre, cuánto ocupa su cabecera y cuánto ella entera (0: hasta el final).
pub fn head(b: &[u8]) -> Option<([u8; 4], usize, u64)> { let n = be(b, 0, 4).ok()?; let t = b.get(4..8)?.try_into().ok()?; if n == 1 { return Some((t, 16, be(b, 8, 8).ok()?.max(16))); } Some((t, 8, if n == 0 { 0 } else { n.max(8) })) }
fn boxes(b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> { let mut at = 0; std::iter::from_fn(move || { let r = &b[at..]; let (t, h, n) = head(r)?; let n = if n == 0 { r.len() } else { n.min(r.len() as u64) as usize }; at += n; Some((t, r.get(h..n)?)) }) }
fn find<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> { path.iter().try_fold(b, |b, p| boxes(b).find(|x| x.0 == **p).map(|x| x.1)) }

/// Lee la cabecera (`moov`): las pistas y cuánto dura (0: no se sabe).
pub fn open(moov: &[u8]) -> R<(Vec<Track>, f64)> {
    let mv = find(moov, &[b"mvhd"]).ok_or(BAD)?; let wide = mv.first() == Some(&1); let (scale, n) = if wide { (u4(mv, 20)?, be(mv, 24, 8)?) } else { (u4(mv, 12)?, u4(mv, 16)? as u64) }; let ms = scale.max(1) as f64; let mut dur = if n >= u32::MAX as u64 && !wide { 0. } else { n as f64 / ms };
    let mex = find(moov, &[b"mvex"]); if let Some(h) = mex.and_then(|m| find(m, &[b"mehd"])) { dur = dur.max(if h.first() == Some(&1) { be(h, 4, 8)? } else { u4(h, 4)? as u64 } as f64 / ms); } let mut out = vec![];
    for (_, tr) in boxes(moov).filter(|b| &b.0 == b"trak") { let Some(mut t) = track(tr, ms)? else { continue }; if let Some(m) = mex { for (_, x) in boxes(m).filter(|b| &b.0 == b"trex") { if u4(x, 4)? == t.id { t.base = [u4(x, 12)?, u4(x, 16)?, u4(x, 20)?]; } } } if dur == 0. { dur = t.list.last().map_or(0., |s| s.end()); } out.push(t); }
    if out.is_empty() { return Err("no trae ni imagen ni sonido"); } Ok((out, if dur.is_finite() { dur } else { 0. }))
}
fn track(tr: &[u8], ms: f64) -> R<Option<Track>> {
    let kind = find(tr, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)).ok_or(BAD)?; let video = match kind { b"vide" => true, b"soun" => false, _ => return Ok(None) };
    let tk = find(tr, &[b"tkhd"]).ok_or(BAD)?; let id = u4(tk, if tk.first() == Some(&1) { 20 } else { 12 })?; let m = |i: usize| u4(tk, (if tk.first() == Some(&1) { 52 } else { 40 }) + i * 4).unwrap_or(0) as i32; let turn = match (m(0).signum(), m(1).signum(), m(3).signum(), m(4).signum()) { (0, 1, -1, 0) => 1, (-1, 0, 0, -1) => 2, (0, -1, 1, 0) => 3, _ => 0 }; let md = find(tr, &[b"mdia", b"mdhd"]).ok_or(BAD)?; let scale = u4(md, if md.first() == Some(&1) { 20 } else { 12 })?.max(1) as f64;
    let mut shift = 0.; if let Some(e) = find(tr, &[b"edts", b"elst"]) { let w = e.first() == Some(&1); for i in 0..(u4(e, 4)? as usize).min(8) { let (d, t) = if w { (be(e, 8 + i * 20, 8)?, be(e, 16 + i * 20, 8)? as i64) } else { (u4(e, 8 + i * 12)? as u64, u4(e, 12 + i * 12)? as i32 as i64) }; if t >= 0 { shift -= t as f64 / scale; break; } shift += d as f64 / ms; } }
    let st = find(tr, &[b"mdia", b"minf", b"stbl"]).ok_or(BAD)?; let sd = find(st, &[b"stsd"]).ok_or(BAD)?; let (t, e) = boxes(sd.get(8..).ok_or(BAD)?).next().ok_or(BAD)?; let name = String::from_utf8_lossy(&t).into_owned();
    let mut size = (0, 0); let code = if video { size = (be(e, 24, 2)? as u32, be(e, 26, 2)? as u32); match find(e.get(78..).ok_or(BAD)?, &[b"avcC"]) { Some(c) if matches!(&t, b"avc1" | b"avc3") => avc(c)?, _ => Code::Other(name) } }
        else { let skip = match be(e, 8, 2)? { 1 => 44, 2 => 64, _ => 28 }; let r = e.get(skip..).unwrap_or(&[]); match find(r, &[b"esds"]).or_else(|| find(r, &[b"wave", b"esds"])).and_then(esds) { Some(c) if &t == b"mp4a" => Code::Aac(c), _ => Code::Other(name) } };
    let mut t = Track { id, video, turn, scale, shift, code: Arc::new(code), size, list: vec![], base: [0; 3], next: 0. }; t.table(st)?; Ok(Some(t))
}
fn avc(c: &[u8]) -> R<Code> { let mut l = vec![]; let mut at = 6; let nal = (be(c, 4, 1)? & 3) as usize + 1; for k in 0..2 { let n = if k == 0 { be(c, 5, 1)? & 31 } else { at += 1; be(c, at - 1, 1)? }; for _ in 0..n { let n = be(c, at, 2)? as usize; l.push(c.get(at + 2..at + 2 + n).ok_or(BAD)?.to_vec()); at += 2 + n; } } Ok(Code::Avc(nal, l)) }
/// La ficha del sonido está dentro de tres cajitas de otro formato, cada una con su longitud escrita de 7 en 7 bits.
fn esds(b: &[u8]) -> Option<Vec<u8>> {
    let mut at = 4; loop { let t = *b.get(at)?; at += 1; let mut n = 0usize; for _ in 0..4 { let c = *b.get(at)?; at += 1; n = n << 7 | (c & 127) as usize; if c & 128 == 0 { break; } }
        match t { 3 => { let f = *b.get(at + 2)?; at += 3; if f & 128 != 0 { at += 2; } if f & 64 != 0 { at += 1 + *b.get(at)? as usize; } if f & 32 != 0 { at += 2; } } 4 => { if !matches!(b.get(at)?, 0x40 | 0x66..=0x68) { return None; } at += 13; } 5 => return Some(b.get(at..at.checked_add(n)?)?.to_vec()), _ => at += n } }
}
impl Track {
    /// La lista de trozos de un archivo normal, que viene en la cabecera repartida en cinco tablas.
    fn table(&mut self, st: &[u8]) -> R<()> {
        let t = |k: &[u8; 4]| find(st, &[k]).unwrap_or(&[]); let count = |b: &[u8], at: usize, w: usize| u4(b, at).map_or(0, |n| (n as usize).min(b.len().saturating_sub(at + 4) / w)); let sz = t(b"stsz"); if sz.len() < 12 { return Ok(()); } let one = u4(sz, 4)?; let n = if one > 0 { u4(sz, 8)? as usize } else { count(sz, 8, 4) }; if n > MANY { return Err(BAD); } if n == 0 { return Ok(()); }
        let (co, wide) = match find(st, &[b"stco"]) { Some(c) => (c, 4), None => (t(b"co64"), 8) }; let (sc, tt, ct, ss) = (t(b"stsc"), t(b"stts"), t(b"ctts"), find(st, &[b"stss"])); let mut l = Vec::with_capacity(n); let (mut run, runs) = (0, count(sc, 4, 12)); if one > 0 && co.len() < 8 { return Err(BAD); }
        for c in 0..count(co, 4, wide) { while run + 1 < runs && u4(sc, 8 + (run + 1) * 12)? as usize <= c + 1 { run += 1; } let mut at = be(co, 8 + c * wide, wide)?; for _ in 0..u4(sc, 12 + run * 12)? { if l.len() >= n { break; } let len = if one > 0 { one } else { u4(sz, 12 + l.len() * 4)? }; l.push(Sample { dts: 0., late: 0., dur: 0., key: ss.is_none(), at, len, code: 0, data: None }); at = at.saturating_add(len as u64); } }
        let (mut i, mut now) = (0, 0u64); for k in 0..count(tt, 4, 8) { let d = u4(tt, 12 + k * 8)?; for _ in 0..u4(tt, 8 + k * 8)? { let Some(s) = l.get_mut(i) else { break }; s.dts = now as f64 / self.scale + self.shift; s.dur = (d as f64 / self.scale) as f32; now += d as u64; i += 1; } } l.truncate(i);
        let mut i = 0; for k in 0..count(ct, 4, 8) { let d = u4(ct, 12 + k * 8)? as i32; for _ in 0..u4(ct, 8 + k * 8)? { let Some(s) = l.get_mut(i) else { break }; s.late = (d as f64 / self.scale) as f32; i += 1; } }
        if let Some(ss) = ss { for k in 0..count(ss, 4, 4) { if let Some(s) = l.get_mut((u4(ss, 8 + k * 4)? as usize).wrapping_sub(1)) { s.key = true; } } } self.list = l; Ok(())
    }
    pub fn whole(&self) -> bool { !self.list.is_empty() }
}
/// Un `moof`: qué trozos trae el pedazo que viene detrás, por pista. `at`: dónde empieza él.
fn frag(b: &[u8], at: u64, tracks: &mut [Track], plus: f64) -> R<Vec<(usize, Vec<Sample>)>> {
    let mut out = vec![]; let mut end = at; for (_, tf) in boxes(b).filter(|b| &b.0 == b"traf") {
        let h = find(tf, &[b"tfhd"]).ok_or(BAD)?; let fl = u4(h, 0)?; let id = u4(h, 4)?; let Some(k) = tracks.iter().position(|t| t.id == id) else { continue }; let t = &mut tracks[k]; let mut p = 8; let mut base = if fl & 0x20000 != 0 || out.is_empty() { at } else { end }; if fl & 1 != 0 { base = be(h, p, 8)?; p += 8; } if fl & 2 != 0 { p += 4; } let mut def = t.base; for (i, d) in def.iter_mut().enumerate() { if fl & 8 << i != 0 { *d = u4(h, p)?; p += 4; } }
        if let Some(d) = find(tf, &[b"tfdt"]) { t.next = if d.first() == Some(&1) { be(d, 4, 8)? } else { u4(d, 4)? as u64 } as f64 / t.scale; } let mut l = vec![]; let mut pos = base;
        for (_, r) in boxes(tf).filter(|b| &b.0 == b"trun") { let fl = u4(r, 0)?; let n = u4(r, 4)? as usize; let mut p = 8; if fl & 1 != 0 { pos = base.checked_add_signed(u4(r, p)? as i32 as i64).ok_or(BAD)?; p += 4; } let mut first = None; if fl & 4 != 0 { first = Some(u4(r, p)?); p += 4; } let w = (fl >> 8 & 15).count_ones() as usize * 4; if n > MANY || w > 0 && n > r.len().saturating_sub(p) / w || w == 0 && n > 100_000 { return Err(BAD); }
            for i in 0..n { let mut v = [def[0], def[1], if i == 0 { first.unwrap_or(def[2]) } else { def[2] }, 0]; for (j, v) in v.iter_mut().enumerate() { if fl >> (8 + j) & 1 != 0 { *v = u4(r, p)?; p += 4; } } let dur = v[0] as f64 / t.scale; l.push(Sample { dts: t.next + t.shift + plus, late: (v[3] as i32 as f64 / t.scale) as f32, dur: dur as f32, key: !t.video || v[2] & 0x10000 == 0, at: pos, len: v[1], code: 0, data: None }); t.next += dur; pos = pos.checked_add(v[1] as u64).ok_or(BAD)?; } }
        end = pos; out.push((k, l));
    } Ok(out)
}

/// Un MP4 que llega a pedazos: se le va dando y suelta lo que ya se puede usar.
#[derive(Default)] pub struct Feed { tail: Vec<u8>, at: u64, tracks: Vec<Track>, wait: Vec<(usize, Vec<Sample>)>, /** cuánto se retrasa todo */ pub plus: f64 }
pub enum Got { Head(Vec<(bool, Arc<Code>, (u32, u32))>, f64), /** de cuál de las pistas de la cabecera */ Some(usize, Vec<Sample>) }
impl Feed {
    pub fn clear(&mut self) { self.at += self.tail.len() as u64; self.tail = vec![]; self.wait.clear(); }
    pub fn push(&mut self, d: &[u8]) -> R<Vec<Got>> {
        self.tail.extend_from_slice(d); let mut out = vec![]; while let Some((t, h, n)) = head(&self.tail) { if n == 0 || n > 256 << 20 { return Err(BAD); } let n = n as usize; if self.tail.len() < n { break; } let rest = self.tail.split_off(n); let b = std::mem::replace(&mut self.tail, rest); let at = self.at; self.at += n as u64;
            match &t { b"moov" => { let (l, dur) = open(&b[h..])?; self.tracks = l; self.wait.clear(); out.push(Got::Head(self.tracks.iter().map(|t| (t.video, t.code.clone(), t.size)).collect(), dur)); } b"moof" => { let l = frag(&b[h..], at, &mut self.tracks, self.plus)?; self.wait.extend(l); }
                b"mdat" => { let b = Arc::new(b); for (k, l) in &mut self.wait { let v: Vec<Sample> = l.extract_if(.., |s| s.at >= at && s.at + s.len as u64 <= at + n as u64).map(|s| Sample { at: s.at - at, data: Some(b.clone()), ..s }).collect(); if !v.is_empty() { out.push(Got::Some(*k, v)); } } self.wait.retain(|w| !w.1.is_empty()); } _ => {} } } Ok(out)
    }
}
