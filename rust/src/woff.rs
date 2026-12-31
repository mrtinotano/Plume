//! Las letras que traen las webs: WOFF2, WOFF o un TrueType suelto. De cualquiera sale un TrueType con solo las tablas que se usan aquí.
//! Llegan de fuera: un archivo roto da `None` o letras raras, nunca más memoria de la cuenta.
use crate::ttf::{b2, b4};
use std::borrow::Cow;

const MAX: usize = 24 << 20;
type Tag = [u8; 4];
type Tables<'a> = Vec<(Tag, Cow<'a, [u8]>)>;
fn kept(t: &Tag) -> bool { matches!(t, b"cmap" | b"head" | b"hhea" | b"hmtx" | b"maxp" | b"glyf" | b"loca" | b"OS/2" | b"GSUB" | b"GPOS" | b"GDEF" | b"COLR" | b"CPAL" | b"fvar" | b"avar" | b"gvar" | b"CFF ") }
const KNOWN: &[u8; 252] = b"cmapheadhheahmtxmaxpnameOS/2postcvt fpgmglyflocaprepCFF VORGEBDTEBLCgasphdmxkernLTSHPCLTVDMXvheavmtxBASEGDEFGPOSGSUBEBSCJSTFMATHCBDTCBLCCOLRCPALSVG sbixacntavarbdatblocbslncvarfdscfeatfmtxfvargvarhstyjustlcarmortmorxopbdproptrakZapfSilfGlatGlocFeatSill";

/// El archivo, listo para `ttf::Face`.
pub fn open(b: &[u8]) -> Option<Vec<u8>> {
    let l = match b.get(..4)? { b"wOF2" => two(b)?, b"wOFF" => one(b)?, [0, 1, 0, 0] | b"true" | b"OTTO" => { let mut l = vec![]; for i in 0..b2(b, 4).min(200) { let o = 12 + i * 16; let (at, n) = (b4(b, o + 8), b4(b, o + 12)); l.push((b.get(o..o + 4)?.try_into().ok()?, Cow::Borrowed(b.get(at..at + n)?))); } l } _ => return None };
    let l: Tables = l.into_iter().filter(|t| kept(&t.0)).collect(); let mut o = vec![0, 1, 0, 0, 0, l.len() as u8, 0, 0, 0, 0, 0, 0]; let mut at = 12 + l.len() * 16; for (t, d) in &l { o.extend(t); o.extend([0; 4]); o.extend((at as u32).to_be_bytes()); o.extend((d.len() as u32).to_be_bytes()); at += d.len(); } o.reserve_exact(at - o.len()); for (_, d) in &l { o.extend_from_slice(d); } Some(o)
}
fn one(b: &[u8]) -> Option<Tables<'_>> {
    let mut l = vec![]; let mut sum = 0; for i in 0..b2(b, 12).min(200) { let o = 44 + i * 20; let t: Tag = b.get(o..o + 4)?.try_into().ok()?; if !kept(&t) { continue; } let (at, n, full) = (b4(b, o + 4), b4(b, o + 8), b4(b, o + 12)); let d = b.get(at..at + n)?; sum += full; if sum > MAX { return None; } l.push((t, if n < full { let mut v = vec![0; full]; crate::pics::Inflate::new(d)?.read(&mut v).then_some(())?; Cow::Owned(v) } else { Cow::Borrowed(d) })); } Some(l)
}
/// Bytes que se leen de principio a fin.
struct R<'a>(&'a [u8]);
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let (a, z) = self.0.split_at_checked(n)?; self.0 = z; Some(a) }
    fn u8(&mut self) -> Option<usize> { self.take(1).map(|b| b[0] as usize) }
    fn u16(&mut self) -> Option<usize> { self.take(2).map(|b| b2(b, 0)) }
    fn u32(&mut self) -> Option<usize> { self.take(4).map(|b| b4(b, 0)) }
    /// Los números cortos en un byte y los demás en dos o tres.
    fn short(&mut self) -> Option<usize> { Some(match self.u8()? { 253 => self.u16()?, 255 => 253 + self.u8()?, 254 => 506 + self.u8()?, c => c }) }
    fn long(&mut self) -> Option<usize> { let mut v = 0usize; for i in 0..5 { let c = self.u8()?; if i == 0 && c == 0x80 { return None; } v = v << 7 | c & 127; if c < 128 { return (v <= u32::MAX as usize).then_some(v); } } None }
}
fn two(b: &[u8]) -> Option<Tables<'static>> {
    let mut r = R(b.get(48..)?); let (mut l, mut sum) = (vec![], 0usize);
    for _ in 0..b2(b, 12) { let f = r.u8()?; let t: Tag = match f & 63 { 63 => r.take(4)?.try_into().ok()?, k => KNOWN[k * 4..k * 4 + 4].try_into().ok()? }; let glyf = matches!(&t, b"glyf" | b"loca"); let changed = (f >> 6 == 0) == glyf; let full = r.long()?; let n = if changed { r.long()? } else { full }; sum += n; if sum > MAX { return None; } l.push((t, n, changed)); }
    let data = crate::brotli::unpack(r.take(b4(b, 20))?, sum)?; let (mut at, mut out) = (0, Tables::new()); let mut part = |n: usize| { let d = data.get(at..at + n); at += n; d }; let mut l2 = vec![]; for (t, n, c) in l { l2.push((t, part(n)?, c)); }
    let find = |t: &Tag| l2.iter().find(|x| x.0 == *t).map(|x| x.1);
    for &(t, d, changed) in &l2 {
        match &t { b"glyf" if changed => { let (g, l) = shapes(d)?; out.push((t, g.into())); out.push((*b"loca", l.into())); } b"loca" if changed => {} b"hmtx" if changed => { let (f, n) = (*d.first()?, b2(find(b"hhea")?, 34)); if f & 0xFC != 0 { return None; } out.push((t, d.get(1..1 + n * 2)?.chunks_exact(2).flat_map(|a| [a[0], a[1], 0, 0]).collect::<Vec<u8>>().into())); }   // de cada letra solo interesa lo que avanza
            t if kept(t) => out.push((*t, d.to_vec().into())), _ => {} }
    }
    if l2.iter().any(|x| x.0 == *b"glyf" && x.2) { let h = out.iter_mut().find(|t| t.0 == *b"head")?.1.to_mut(); *h.get_mut(51)? = 1; } Some(out)
}
/// Deshace el orden en que WOFF2 guarda los contornos. Da `glyf` y `loca`, esta con posiciones de cuatro bytes.
fn shapes(b: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut r = R(b); r.u32()?; let n = r.u16()?; r.u16()?; let mut size = [0; 7]; for s in &mut size { *s = r.u32()?; } let mut s = size.into_iter().map(|n| r.take(n).map(R)); let mut next = || s.next()?; let (mut contours, mut points, mut flags, mut shape, mut parts, mut boxes) = (next()?, next()?, next()?, next()?, next()?, next()?);
    let has = boxes.take(n.div_ceil(32) * 4)?; let (mut out, mut loca, mut pts, mut ends): (Vec<u8>, Vec<u8>, Vec<(i32, i32, bool)>, Vec<usize>) = (vec![], Vec::with_capacity(n * 4 + 4), vec![], vec![]);
    for g in 0..n {
        loca.extend((out.len() as u32).to_be_bytes()); let c = contours.u16()?; let own = has[g / 8] >> (7 - g % 8) & 1 == 1; if c == 0 { if own { return None; } continue; } if out.len() > MAX { return None; } out.extend((c as u16).to_be_bytes());
        if c == 0xFFFF {
            let all = parts.0; let (start, mut tuned) = (all.len(), false); loop { let f = parts.u16()?; parts.take(2 + if f & 1 != 0 { 4 } else { 2 } + if f & 8 != 0 { 2 } else if f & 0x40 != 0 { 4 } else if f & 0x80 != 0 { 8 } else { 0 })?; tuned |= f & 0x100 != 0; if f & 0x20 == 0 { break; } }
            if !own { return None; } out.extend(boxes.take(8)?); out.extend(&all[..start - parts.0.len()]); if tuned { shape.short()?; } continue;
        }
        pts.clear(); ends.clear(); let mut total = 0; for _ in 0..c { total += points.short()?; ends.push(total); } if total > 0xFFFF { return None; }
        for &f in flags.take(total)? {
            let on = f < 128; let f = f as i32 & 127; let (a, z) = (if f & 1 != 0 { 1 } else { -1 }, if f & 2 != 0 { 1 } else { -1 }); let d = shape.take(match f { 0..84 => 1, 84..120 => 2, 120..124 => 3, _ => 4 })?; let v = |i: usize| d[i] as i32;
            let (dx, dy) = match f { 0..10 => (0, a * (((f & 14) << 7) + v(0))), 10..20 => (a * ((((f - 10) & 14) << 7) + v(0)), 0), 20..84 => { let k = f - 20; (a * (1 + (k & 0x30) + (v(0) >> 4)), z * (1 + ((k & 12) << 2) + (v(0) & 15))) } 84..120 => { let k = f - 84; (a * (1 + (k / 12 << 8) + v(0)), z * (1 + (k % 12 >> 2 << 8) + v(1))) } 120..124 => (a * ((v(0) << 4) + (v(1) >> 4)), z * (((v(1) & 15) << 8) + v(2))), _ => (a * ((v(0) << 8) + v(1)), z * ((v(2) << 8) + v(3))) };
            pts.push((dx, dy, on));
        }
        shape.short()?; if own { out.extend(boxes.take(8)?); } else { let (mut x, mut y, mut k) = (0, 0, [i32::MAX, i32::MAX, i32::MIN, i32::MIN]); for p in &pts { x += p.0; y += p.1; k = [k[0].min(x), k[1].min(y), k[2].max(x), k[3].max(y)]; } for v in k { out.extend((v as i16).to_be_bytes()); } }
        for e in &ends { out.extend((e.wrapping_sub(1) as u16).to_be_bytes()); } out.extend([0, 0]); let kind = |d: i32, short: u8, same: u8| if d == 0 { same } else if d.abs() < 256 { short | if d > 0 { same } else { 0 } } else { 0 }; out.extend(pts.iter().map(|p| p.2 as u8 | kind(p.0, 2, 16) | kind(p.1, 4, 32)));
        for axis in 0..2 { for p in &pts { let d = if axis == 0 { p.0 } else { p.1 }; if d == 0 { continue; } if d.abs() < 256 { out.push(d.unsigned_abs() as u8); } else { out.extend((d as i16).to_be_bytes()); } } }
    }
    loca.extend((out.len() as u32).to_be_bytes()); Some((out, loca))
}
