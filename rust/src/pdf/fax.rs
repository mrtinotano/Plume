//! Páginas escaneadas en blanco y negro como las de los faxes (CCITT, grupos 3 y 4). También las usa JBIG2 por dentro.
use std::sync::OnceLock;

/// Los códigos, en orden: de 0 a 63 puntos, y luego de 64 en 64 hasta 1728.
const WHITE: &str = "00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 110101 101010 101011 0100111 0001100 0001000 0010111 0000011 0000100 0101000 0101011 0010011 0100100 0011000 00000010 00000011 00011010 00011011 00010010 00010011 00010100 00010101 00010110 00010111 00101000 00101001 00101010 00101011 00101100 00101101 00000100 00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 00100101 01011000 01011001 01011010 01011011 01001010 01001011 00110010 00110011 00110100 11011 10010 010111 0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 011001101 011010010 011010011 011010100 011010101 011010110 011010111 011011000 011011001 011011010 011011011 010011000 010011001 010011010 011000 010011011";
const BLACK: &str = "0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 00000111 000011000 0000010111 0000011000 0000001000 00001100111 00001101000 00001101100 00000110111 00000101000 00000010111 00000011000 000011001010 000011001011 000011001100 000011001101 000001101000 000001101001 000001101010 000001101011 000011010010 000011010011 000011010100 000011010101 000011010110 000011010111 000001101100 000001101101 000011011010 000011011011 000001010100 000001010101 000001010110 000001010111 000001100100 000001100101 000001010010 000001010011 000000100100 000000110111 000000111000 000000100111 000000101000 000001011000 000001011001 000000101011 000000101100 000001011010 000001100110 000001100111 0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 0000001101100 0000001101101 0000001001010 0000001001011 0000001001100 0000001001101 0000001110010 0000001110011 0000001110100 0000001110101 0000001110110 0000001110111 0000001010010 0000001010011 0000001010100 0000001010101 0000001011010 0000001011011 0000001100100 0000001100101";
/// De 1792 en adelante, iguales para los dos colores.
const LONG: &str = "00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 000000010110 000000010111 000000011100 000000011101 000000011110 000000011111";
/// Por los 13 bits siguientes: cuántos gasta y cuántos puntos son.
type Tab = Vec<(u8, u16)>;
fn tabs() -> &'static [Tab; 2] {
    static T: OnceLock<[Tab; 2]> = OnceLock::new(); T.get_or_init(|| [WHITE, BLACK].map(|l| {
        let mut t = vec![(0, 0); 1 << 13]; let mut put = |c: &str, run: usize| { let n = c.len(); let v = usize::from_str_radix(c, 2).unwrap() << (13 - n); for e in &mut t[v..v + (1 << (13 - n))] { debug_assert!(e.0 == 0); *e = (n as u8, run as u16); } };
        for (i, c) in l.split(' ').enumerate() { put(c, if i < 64 { i } else { (i - 63) * 64 }); } for (i, c) in LONG.split(' ').enumerate() { put(c, 1792 + i * 64); } t
    }))
}
pub struct Fax<'a> { b: &'a [u8], /** en bits */ pub i: usize }
impl Fax<'_> {
    fn peek(&self, n: usize) -> usize { let k = self.i / 8; let v = (0..4).fold(0u32, |v, j| v << 8 | self.b.get(k + j).copied().unwrap_or(0) as u32); (v << (self.i % 8) >> (32 - n)) as usize }
    fn over(&self) -> bool { self.i >= self.b.len() * 8 }
    fn run(&mut self, black: bool) -> Option<usize> { let mut sum = 0; loop { let (n, v) = tabs()[black as usize][self.peek(13)]; if n == 0 { return None; } self.i += n as usize; sum += v as usize; if v < 64 { return Some(sum); } if sum > 1 << 20 { return None; } } }
    /// Una raya, a partir de la de arriba. Son los sitios donde cambia el color, empezando en blanco.
    fn line(&mut self, up: &[usize], w: usize) -> Option<Vec<usize>> {
        let (mut o, mut at, mut black, mut k) = (vec![], 0usize, false, 0usize); let mut first = true;
        while at < w {
            // el cambio de arriba, del color contrario, que hay más a la derecha
            while k > 0 && up.get(k - 1).is_some_and(|&x| x > at || (first && x >= at)) { k -= 1; } while up.get(k).is_some_and(|&x| x < at || (x == at && !first)) || (k & 1 != black as usize) { k += 1; if k > up.len() + 1 { break; } } let b = |i: usize| up.get(i).copied().unwrap_or(w);
            let p = self.peek(7); let (n, d) = if p >> 6 == 1 { (1, 0) } else if p >> 4 == 3 { (3, 1) } else if p >> 4 == 2 { (3, -1) } else if p >> 4 == 1 {
                self.i += 3; let r = self.run(black)?; let s = self.run(!black)?; let a = (at + r).min(w); o.push(a); at = (a + s).min(w); o.push(at); first = false; continue;
            } else if p >> 3 == 1 { self.i += 4; at = b(k + 1); first = false; continue; } else if p >> 1 == 3 { (6, 2) } else if p >> 1 == 2 { (6, -2) } else if p == 3 { (7, 3) } else if p == 2 { (7, -3) } else { return None };
            self.i += n; let z = b(k) as i64 + d; if z < at as i64 { return None; } at = (z as usize).min(w); o.push(at); black = !black; first = false;
        } Some(o)
    }
    fn plain(&mut self, w: usize) -> Option<Vec<usize>> { let (mut o, mut at, mut black) = (vec![], 0, false); while at < w { at = (at + self.run(black)?).min(w); o.push(at); black = !black; } Some(o) }
}
/// Pinta los cambios de una raya: los puntos negros, a uno.
fn paint(l: &[usize], w: usize, o: &mut [u8]) { for p in l.chunks(2) { let (a, z) = (p[0], p.get(1).copied().unwrap_or(w)); if a >= z { continue; } let (i, j) = (a / 8, (z - 1) / 8); let (m, n) = (255u8 >> (a % 8), 255u8 << (7 - (z - 1) % 8)); if i == j { o[i] |= m & n; } else { o[i] |= m; o[i + 1..j].fill(255); o[j] |= n; } } }
pub struct Set { pub k: i64, pub w: usize, /** cuántas filas, o 0 si no se sabe */ pub h: usize, pub align: bool, pub black: bool }
/// Filas de bits, cada una en bytes enteros. Si algo no se entiende, hasta ahí.
pub fn decode(b: &[u8], s: &Set) -> Vec<u8> {
    let (w, step) = (s.w, s.w.div_ceil(8)); let mut f = Fax { b, i: 0 }; let (mut o, mut up) = (vec![], vec![]); let most = if s.h > 0 { s.h } else { 1 << 16 }; let mut bad = 0;
    while o.len() < most * step && !f.over() && o.len() < super::BIG {
        if s.align { f.i = f.i.next_multiple_of(8); } let mut two = s.k < 0; let mut eols = 0;
        // los finales de raya; en los del grupo 3, detrás va si la siguiente depende de esta
        loop { let was = f.i; let mut z = 0; while z < 11 && f.peek(1) == 0 && !f.over() { f.i += 1; z += 1; } if z == 11 { while f.peek(1) == 0 && !f.over() { f.i += 1; } f.i += 1; eols += 1; if s.k > 0 { two = f.peek(1) == 0; f.i += 1; } if s.k < 0 && eols > 1 { break; } } else { f.i = was; break; } }
        if eols > 1 || f.over() { break; } if s.k > 0 && eols == 0 { two = f.peek(1) == 0; f.i += 1; }
        match if two { f.line(&up, w) } else { f.plain(w) } {
            Some(l) => { let at = o.len(); o.resize(at + step, 0); paint(&l, w, &mut o[at..]); up = l; bad = 0; }
            // una raya estropeada repite la de arriba, y se sigue en la próxima marca
            None => { bad += 1; if s.k < 0 || bad > 50 { break; } while !f.over() && f.peek(12) != 1 { f.i += 1; } let at = o.len(); if at >= step { o.extend_from_within(at - step..); } else { o.resize(at + step, 0); } }
        }
    }
    if s.h > 0 { o.resize(s.h * step, 0); } if !s.black { for v in &mut o { *v = !*v; } } o
}
/// Para JBIG2: `h` filas del grupo 4, y cuántos bytes ha gastado.
pub fn inside(b: &[u8], w: usize, h: usize) -> (Vec<u8>, usize) {
    let step = w.div_ceil(8); let mut f = Fax { b, i: 0 }; let mut o = vec![0; step * h]; let mut up = vec![]; for r in o.chunks_mut(step.max(1)) { let Some(l) = f.line(&up, w) else { break }; paint(&l, w, r); up = l; }
    if f.peek(24) == 0x00_1001 { f.i += 24; } (o, f.i.div_ceil(8).min(b.len()))
}
