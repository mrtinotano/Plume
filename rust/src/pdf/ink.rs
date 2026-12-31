//! Los colores de un PDF: pantalla, imprenta, tintas sueltas y paletas; y las funciones con las que calcula degradados y mezclas.
use super::{Dict, Doc, Lex, Ob, Tok};
use std::rc::Rc;

// ---------- funciones ----------
pub enum Func { Grid { dom: Vec<f32>, range: Vec<f32>, size: Vec<usize>, enc: Vec<f32>, dec: Vec<f32>, v: Vec<f32>, n: usize }, Pow { dom: Vec<f32>, range: Vec<f32>, a: Vec<f32>, z: Vec<f32>, e: f32 }, Join { dom: Vec<f32>, l: Vec<Func>, at: Vec<f32>, enc: Vec<f32> }, Calc { dom: Vec<f32>, range: Vec<f32>, code: Vec<Op> }, /** una por color */ Each(Vec<Func>), Same }
pub enum Op { Num(f32), Do(u8), /** si se cumple, y si no */ If(Vec<Op>, Vec<Op>) }
const WORDS: &[&str] = &["abs", "add", "atan", "ceiling", "cos", "cvi", "cvr", "div", "exp", "floor", "idiv", "ln", "log", "mod", "mul", "neg", "round", "sin", "sqrt", "sub", "truncate", "and", "bitshift", "eq", "false", "ge", "gt", "le", "lt", "ne", "not", "or", "true", "xor", "copy", "dup", "exch", "index", "pop", "roll"];
fn clip(v: &mut [f32], d: &[f32]) { for (v, d) in v.iter_mut().zip(d.chunks_exact(2)) { *v = v.max(d[0]).min(d[1].max(d[0])); if v.is_nan() { *v = d[0]; } } }
fn slide(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 { if b == a { c } else { c + (x - a) * (d - c) / (b - a) } }
impl Func {
    pub fn read(doc: &Doc, o: &Ob, deep: u32) -> Option<Func> {
        let o = doc.val(o); if deep > 8 { return None; } if let Ob::List(l) = &o { return Some(Func::Each(l.iter().take(32).map(|f| Func::read(doc, f, deep + 1)).collect::<Option<_>>()?)); } if o.is("Identity") { return Some(Func::Same); }
        let d = o.dict()?; let g = |k: &str| doc.nums(d.get(k)); let (dom, range) = (g("Domain"), g("Range")); if dom.len() < 2 { return None; } let or = |v: Vec<f32>, e: &[f32]| if v.is_empty() { e.to_vec() } else { v };
        match doc.at(d, "FunctionType").int()? {
            0 => {
                let Ob::Stream(s) = &o else { return None }; let size: Vec<usize> = g("Size").iter().map(|&n| (n as usize).max(1)).collect(); let (m, n) = (dom.len() / 2, range.len() / 2); let bits = doc.at(d, "BitsPerSample").int()? as u32; if size.len() != m || n == 0 || m > 8 || !matches!(bits, 1..=32) { return None; }
                let total = size.iter().try_fold(n, |a, &b| a.checked_mul(b)).filter(|&t| t <= 1 << 22)?; let b = doc.plain(s); let mut r = Reader::new(&b); let max = ((1u64 << bits) - 1) as f32; let v = (0..total).map(|_| r.get(bits) as f32 / max).collect();
                let enc = or(g("Encode"), &size.iter().flat_map(|&s| [0., s as f32 - 1.]).collect::<Vec<_>>()); let dec = or(g("Decode"), &range); if enc.len() < m * 2 || dec.len() < n * 2 { return None; } Some(Func::Grid { dom, range, size, enc, dec, v, n })
            }
            2 => { let (a, z) = (or(g("C0"), &[0.]), or(g("C1"), &[1.])); (a.len() == z.len()).then(|| Func::Pow { dom, range, a, z, e: doc.at(d, "N").num().unwrap_or(1.) }) }
            3 => { let l = doc.at(d, "Functions").list().iter().take(1000).map(|f| Func::read(doc, f, deep + 1)).collect::<Option<Vec<_>>>()?; let (at, enc) = (g("Bounds"), g("Encode")); (!l.is_empty() && at.len() + 1 >= l.len() && enc.len() >= l.len() * 2).then_some(Func::Join { dom, l, at, enc }) }
            4 => { let Ob::Stream(s) = &o else { return None }; let b = doc.plain(s); let mut l = Lex::new(&b, 0, false); while let Tok::Word(a, z) = l.next(0) { if &b[a..z] == b"{" { return Some(Func::Calc { dom, range, code: program(&mut l, 0, &mut 0)? }); } } None }
            _ => None
        }
    }
    pub fn run(&self, x: &[f32]) -> Vec<f32> {
        match self {
            Func::Same => x.to_vec(), Func::Each(l) => l.iter().map(|f| f.run(x).first().copied().unwrap_or(0.)).collect(),
            Func::Pow { dom, range, a, z, e } => { let mut t = [x.first().copied().unwrap_or(0.)]; clip(&mut t, dom); let k = if *e == 1. { t[0] } else { t[0].powf(*e) }; let mut o: Vec<f32> = a.iter().zip(z).map(|(a, z)| a + k * (z - a)).collect(); clip(&mut o, range); o }
            Func::Join { dom, l, at, enc } => { let mut t = [x.first().copied().unwrap_or(0.)]; clip(&mut t, dom); let k = at[..l.len() - 1].iter().position(|&b| t[0] < b).unwrap_or(l.len() - 1); let (a, b) = (if k == 0 { dom[0] } else { at[k - 1] }, if k + 1 == l.len() { dom[1] } else { at[k] }); l[k].run(&[slide(t[0], a, b, enc[k * 2], enc[k * 2 + 1])]) }
            Func::Grid { dom, range, size, enc, dec, v, n } => {
                let m = size.len(); let mut x: Vec<f32> = (0..m).map(|i| x.get(i).copied().unwrap_or(0.)).collect(); clip(&mut x, dom); let mut at = vec![(0usize, 0f32); m]; for i in 0..m { let e = slide(x[i], dom[i * 2], dom[i * 2 + 1], enc[i * 2], enc[i * 2 + 1]).clamp(0., size[i] as f32 - 1.); let k = (e as usize).min(size[i].saturating_sub(2)); at[i] = (k, e - k as f32); }
                let mut o = vec![0f32; *n]; for c in 0..1usize << m { let (mut k, mut i, mut step) = (1f32, 0, 1); for (j, &(a, f)) in at.iter().enumerate() { let up = c >> j & 1; k *= if up == 1 { f } else { 1. - f }; i += (a + up).min(size[j] - 1) * step; step *= size[j]; } if k > 0. { for (o, v) in o.iter_mut().zip(&v[i * n..]) { *o += v * k; } } }
                for (o, d) in o.iter_mut().zip(dec.chunks_exact(2)) { *o = d[0] + *o * (d[1] - d[0]); } clip(&mut o, range); o
            }
            Func::Calc { dom, range, code } => { let mut s: Vec<f32> = x.to_vec(); clip(&mut s, dom); let n = range.len() / 2; if steps(code, &mut s).is_none() { return vec![0.; n]; } let k = s.len().saturating_sub(n); let mut o = s.split_off(k); o.resize(n, 0.); clip(&mut o, range); o }
        }
    }
}
fn program(l: &mut Lex, deep: u32, n: &mut usize) -> Option<Vec<Op>> {
    let (mut o, mut blocks) = (vec![], vec![]); if deep > 20 { return None; }
    loop {
        *n += 1; if *n > 20_000 { return None; }
        match l.next(0) {
            Tok::Ob(Ob::Num(v)) => o.push(Op::Num(v as f32)), Tok::Ob(Ob::Bool(b)) => o.push(Op::Num(b as u8 as f32)), Tok::End => return Some(o),
            Tok::Word(a, z) => match &l.b[a..z] { b"{" => blocks.push(program(l, deep + 1, n)?), b"}" => return Some(o), b"if" => o.push(Op::If(blocks.pop()?, vec![])), b"ifelse" => { let no = blocks.pop()?; o.push(Op::If(blocks.pop()?, no)); } w => o.push(Op::Do(WORDS.iter().position(|x| x.as_bytes() == w)? as u8)) }, _ => return None
        }
    }
}
fn steps(code: &[Op], s: &mut Vec<f32>) -> Option<()> {
    for c in code {
        if s.len() > 200 { return None; }
        match c {
            Op::Num(v) => s.push(*v), Op::If(a, b) => { let v = s.pop()?; steps(if v != 0. { a } else { b }, s)?; }
            Op::Do(k) => {
                let two = |s: &mut Vec<f32>, f: fn(f32, f32) -> f32| { let b = s.pop()?; let a = s.pop()?; s.push(f(a, b)); Some(()) }; let one = |s: &mut Vec<f32>, f: fn(f32) -> f32| { let a = s.pop()?; s.push(f(a)); Some(()) };
                match WORDS[*k as usize] {
                    "abs" => one(s, f32::abs)?, "add" => two(s, |a, b| a + b)?, "atan" => two(s, |a, b| { let d = a.atan2(b).to_degrees(); if d < 0. { d + 360. } else { d } })?, "ceiling" => one(s, f32::ceil)?, "cos" => one(s, |a| a.to_radians().cos())?, "cvi" | "truncate" => one(s, f32::trunc)?, "cvr" => {}
                    "div" => two(s, |a, b| if b == 0. { 0. } else { a / b })?, "exp" => two(s, f32::powf)?, "floor" => one(s, f32::floor)?, "idiv" => two(s, |a, b| if b == 0. { 0. } else { (a / b).trunc() })?, "ln" => one(s, f32::ln)?, "log" => one(s, f32::log10)?, "mod" => two(s, |a, b| if b == 0. { 0. } else { a % b })?, "mul" => two(s, |a, b| a * b)?, "neg" => one(s, |a| -a)?,
                    "round" => one(s, |a| (a + 0.5).floor())?, "sin" => one(s, |a| a.to_radians().sin())?, "sqrt" => one(s, |a| a.max(0.).sqrt())?, "sub" => two(s, |a, b| a - b)?, "and" => two(s, |a, b| (a as i32 & b as i32) as f32)?, "or" => two(s, |a, b| (a as i32 | b as i32) as f32)?, "xor" => two(s, |a, b| (a as i32 ^ b as i32) as f32)?,
                    "bitshift" => two(s, |a, b| { let (a, b) = (a as i32, b as i32); (if b >= 0 { a.checked_shl(b as u32) } else { a.checked_shr(b.unsigned_abs()) }).unwrap_or(0) as f32 })?, "eq" => two(s, |a, b| (a == b) as u8 as f32)?, "ne" => two(s, |a, b| (a != b) as u8 as f32)?, "ge" => two(s, |a, b| (a >= b) as u8 as f32)?, "gt" => two(s, |a, b| (a > b) as u8 as f32)?, "le" => two(s, |a, b| (a <= b) as u8 as f32)?, "lt" => two(s, |a, b| (a < b) as u8 as f32)?,
                    "false" => s.push(0.), "true" => s.push(1.), "not" => one(s, |a| if a == 0. || a == 1. { 1. - a } else { !(a as i32) as f32 })?, "dup" => { let v = *s.last()?; s.push(v); } "exch" => { let n = s.len(); if n < 2 { return None; } s.swap(n - 1, n - 2); } "pop" => { s.pop()?; }
                    "copy" => { let n = s.pop()? as usize; let k = s.len().checked_sub(n)?; if n > 100 { return None; } s.extend_from_within(k..); } "index" => { let n = s.pop()? as usize; let v = *s.get(s.len().checked_sub(n.checked_add(1)?)?)?; s.push(v); }
                    _ => { let (j, n) = (s.pop()? as i64, s.pop()? as usize); let k = s.len().checked_sub(n)?; if n > 0 { s[k..].rotate_right(j.rem_euclid(n as i64) as usize); } }
                }
            }
        }
    } Some(())
}
/// Números de tantos bits, seguidos.
pub struct Reader<'a> { b: &'a [u8], pub i: usize }
impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> { Reader { b, i: 0 } }
    pub fn get(&mut self, n: u32) -> u32 { let mut v = 0u64; let mut left = n; while left > 0 { let (k, s) = (self.i / 8, (self.i % 8) as u32); let t = left.min(8 - s); let c = self.b.get(k).copied().unwrap_or(0) as u64; v = v << t | (c >> (8 - s - t)) & ((1 << t) - 1); self.i += t as usize; left -= t; } v as u32 }
    pub fn align(&mut self) { self.i = self.i.next_multiple_of(8); }
    pub fn over(&self) -> bool { self.i >= self.b.len() * 8 }
}

// ---------- espacios de color ----------
#[derive(Clone)] pub enum Space { Gray, Rgb, Cmyk, Lab([f32; 3], [f32; 4]), /** una paleta, ya en colores de pantalla */ Index(Rc<[u32]>), /** tintas con nombre y la receta para imitarlas */ Tint(usize, Rc<(Space, Func)>, /** todas son `None`: no pinta */ bool), Pattern(Option<Rc<Space>>) }
/// Cada combinación de las cuatro tintas a tope (cian, magenta, amarillo y negro, de más peso a menos), y lo que se corre cada tinta entre medias, visto en rojo, verde y azul. Ajustado a mano con medidas de una imprenta corriente.
const PRESS: [[f32; 3]; 16] = [[255., 255., 255.], [34.7, 30., 30.5], [266.8, 241., 7.9], [24., 25.2, -15.9], [233.5, 6.9, 140.8], [21.6, -29.7, -0.1], [231.8, 30.4, 36.6], [21.9, -33.4, -40.1], [-126.9, 173.5, 234.9], [-51.2, 6.5, 33.5], [-55.3, 164.6, 78.4], [-52.2, 7.9, -18.1], [43.8, 47.8, 143.7], [-20., -41.3, 1.9], [51., 50.7, 54.6], [-24.7, -28.6, -28.5]];
const SPREAD: [[(f32, f32); 4]; 3] = [[(-0.15, -0.493), (0.57, -0.368), (0.812, -0.625), (0.085, -0.639)], [(0.333, -0.062), (0.031, -0.641), (1.634, -0.724), (-0.02, -0.639)], [(1.744, -1.613), (0.14, 0.063), (-0.038, -0.265), (-0.066, -0.525)]];
fn pack(r: f32, g: f32, b: f32) -> u32 { let k = |v: f32| (v.clamp(0., 255.) + 0.5) as u32; 0xFF00_0000 | k(r) << 16 | k(g) << 8 | k(b) }
pub fn cmyk(c: f32, m: f32, y: f32, k: f32) -> u32 {
    let v = [c, m, y, k].map(|v| v.clamp(0., 1.)); if v[0] + v[1] + v[2] == 0. { let k = v[3]; let t = k + (0.1 - 0.6 * k) * k * (1. - k); return pack(255. - 220. * t, 255. - 224. * t, 255. - 223. * t); } let one = |ch: usize| { let mut l: [f32; 16] = std::array::from_fn(|i| PRESS[i][ch]); let mut n = 8; for (v, g) in v.iter().zip(SPREAD[ch]) { let t = v + (g.0 + g.1 * v) * v * (1. - v); for i in 0..n { l[i] += (l[i + n] - l[i]) * t; } n /= 2; } l[0] }; pack(one(0), one(1), one(2))
}
impl Space {
    /// `res`: los recursos de la página, donde se buscan los que tienen nombre.
    pub fn read(doc: &Doc, o: &Ob, res: Option<&Dict>, deep: u32) -> Option<Space> {
        let o = doc.val(o); if deep > 8 { return None; }
        if let Ob::Name(n) = &o {
            return Some(match &n[..] { b"DeviceGray" | b"G" | b"CalGray" => Space::Gray, b"DeviceRGB" | b"RGB" | b"CalRGB" => Space::Rgb, b"DeviceCMYK" | b"CMYK" => Space::Cmyk, b"Pattern" => Space::Pattern(None), _ => { let l = doc.at(res?, "ColorSpace"); let v = doc.at(l.dict()?, std::str::from_utf8(n).ok()?); if v.nil() || v == o { return None; } return Space::read(doc, &v, res, deep + 1); } });
        }
        let l = o.list(); let at = |i: usize| l.get(i).map_or(Ob::Nil, |x| doc.val(x));
        match at(0).name() {
            b"ICCBased" => { let p = at(1); let d = p.dict()?; let n = doc.at(d, "N").int().unwrap_or(0); match n { 1 => Some(Space::Gray), 3 => match Space::read(doc, d.get("Alternate"), res, deep + 1) { Some(s @ Space::Lab(..)) => Some(s), _ => Some(Space::Rgb) }, 4 => Some(Space::Cmyk), _ => Space::read(doc, d.get("Alternate"), res, deep + 1) } }
            b"Lab" => { let p = at(1); let d = p.dict()?; let w = doc.nums(d.get("WhitePoint")); let r = doc.nums(d.get("Range")); Some(Space::Lab([w.first().copied().unwrap_or(0.95), w.get(1).copied().unwrap_or(1.), w.get(2).copied().unwrap_or(1.09)], if r.len() == 4 { [r[0], r[1], r[2], r[3]] } else { [-100., 100., -100., 100.] })) }
            b"Indexed" | b"I" => {
                let base = Space::read(doc, l.get(1)?, res, deep + 1)?; if matches!(base, Space::Index(_) | Space::Pattern(_)) { return None; } let hi = at(2).int()?.clamp(0, 255) as usize; let t = match at(3) { Ob::Str(s) => s.to_vec(), Ob::Stream(s) => doc.plain(&s), _ => return None }; let n = base.n();
                Some(Space::Index((0..=hi).map(|i| { let c: Vec<f32> = (0..n).map(|k| { let v = t.get(i * n + k).copied().unwrap_or(0) as f32 / 255.; base.span(k, v) }).collect(); base.rgb(&c) }).collect()))
            }
            b"Separation" | b"DeviceN" => { let names = at(1); let l1 = names.list(); let n = if l1.is_empty() { 1 } else { l1.len() }; if n > 32 { return None; } let none = if l1.is_empty() { names.is("None") } else { l1.iter().all(|x| x.is("None")) }; Some(Space::Tint(n, Rc::new((Space::read(doc, l.get(2)?, res, deep + 1)?, Func::read(doc, l.get(3)?, 0)?)), none)) }
            b"Pattern" => Some(Space::Pattern(l.get(1).and_then(|b| Space::read(doc, b, res, deep + 1)).map(Rc::new))), b"" => None, _ => Space::read(doc, l.first()?, res, deep + 1)
        }
    }
    pub fn n(&self) -> usize { match self { Space::Gray | Space::Index(_) => 1, Space::Rgb | Space::Lab(..) => 3, Space::Cmyk => 4, Space::Tint(n, ..) => *n, Space::Pattern(b) => b.as_ref().map_or(0, |b| b.n()) } }
    /// De 0 a 1, a lo que va de verdad ese número.
    pub fn span(&self, k: usize, v: f32) -> f32 { match self { Space::Lab(_, r) => match k { 0 => v * 100., 1 => r[0] + v * (r[1] - r[0]), _ => r[2] + v * (r[3] - r[2]) }, _ => v } }
    /// Con el que se empieza.
    pub fn first(&self) -> Vec<f32> { match self { Space::Cmyk => vec![0., 0., 0., 1.], Space::Tint(n, ..) => vec![1.; *n], s => vec![0.; s.n()] } }
    pub fn rgb(&self, c: &[f32]) -> u32 {
        let g = |i: usize| c.get(i).copied().unwrap_or(0.);
        match self {
            Space::Gray => pack(g(0) * 255., g(0) * 255., g(0) * 255.), Space::Rgb => pack(g(0) * 255., g(1) * 255., g(2) * 255.), Space::Cmyk => cmyk(g(0), g(1), g(2), g(3)), Space::Index(t) => t[(g(0).max(0.) as usize).min(t.len() - 1)], Space::Tint(_, t, none) => if *none { 0 } else { t.0.rgb(&t.1.run(c)) }, Space::Pattern(_) => 0xFF00_0000,
            Space::Lab(w, _) => {
                let m = (g(0) + 16.) / 116.; let f = |t: f32| if t >= 6. / 29. { t * t * t } else { 108. / 841. * (t - 4. / 29.) }; let (x, y, z) = (f(m + g(1) / 500.), f(m), f(m - g(2) / 200.)); let _ = w; let (x, y, z) = (x * 0.95047, y, z * 1.08883);   // al blanco de la pantalla
                let k = |v: f32| 255. * if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 }; pack(k(3.2406 * x - 1.5372 * y - 0.4986 * z), k(-0.9689 * x + 1.8758 * y + 0.0415 * z), k(0.0557 * x - 0.204 * y + 1.057 * z))
            }
        }
    }
}
/// Pasa filas de una foto a colores de pantalla. Los números repetidos no se vuelven a calcular.
pub struct Paint { sp: Space, bits: u32, dec: Vec<f32>, table: Vec<u32>, plain: bool, last: Option<(Vec<u32>, u32)>, memo: crate::util::Map<u32, u32> }
impl Paint {
    pub fn new(sp: &Space, bits: u32, dec: &[f32]) -> Paint {
        let n = sp.n(); let max = ((1u64 << bits) - 1) as f32; let index = matches!(sp, Space::Index(_)); let usual: Vec<f32> = (0..n).flat_map(|k| if index { [0., max] } else { [sp.span(k, 0.), sp.span(k, 1.)] }).collect(); let given = dec.len() >= n * 2; let dec = if given { dec[..n * 2].to_vec() } else { usual.clone() };
        let mut p = Paint { sp: sp.clone(), bits, plain: bits == 8 && dec == usual && matches!(sp, Space::Rgb), dec, table: vec![], last: None, memo: Default::default() }; if n == 1 && bits <= 8 { p.table = (0..1u32 << bits).map(|v| p.one(&[v])).collect(); } p
    }
    fn one(&self, v: &[u32]) -> u32 { let max = ((1u64 << self.bits) - 1) as f32; let c: Vec<f32> = v.iter().zip(self.dec.chunks_exact(2)).map(|(&v, d)| d[0] + v as f32 / max * (d[1] - d[0])).collect(); self.sp.rgb(&c) }
    pub fn row(&mut self, b: &[u8], o: &mut [u32]) {
        let n = self.sp.n(); if self.plain { for (o, c) in o.iter_mut().zip(b.chunks_exact(3)) { *o = 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32; } return; }
        if !self.table.is_empty() { if self.bits == 8 { for (o, &c) in o.iter_mut().zip(b) { *o = self.table[c as usize]; } } else { let mut r = Reader::new(b); for o in o { *o = self.table[r.get(self.bits) as usize]; } } return; }
        let mut r = Reader::new(b); let mut v = vec![0u32; n];
        for o in o {
            for v in &mut v { *v = r.get(self.bits); } if let Some((l, c)) = &self.last { if *l == v { *o = *c; continue; } }
            let c = if n <= 4 && self.bits == 8 { let k = v.iter().fold(0, |k, &v| k << 8 | v); if let Some(&c) = self.memo.get(&k) { c } else { let c = self.one(&v); if self.memo.len() > 60_000 { self.memo.clear(); } self.memo.insert(k, c); c } } else { self.one(&v) }; self.last = Some((v.clone(), c)); *o = c;
        }
    }
}

#[test] fn colores_y_cuentas() {
    let near = |a: u32, b: u32| (0..3).all(|k| (a >> (k * 8) & 255).abs_diff(b >> (k * 8) & 255) < 8); assert!(near(cmyk(0., 0., 0., 0.), 0xFFFFFF) && near(cmyk(0., 1., 1., 0.), 0xEE1D23) && near(cmyk(0., 0., 0., 1.), 0x231F20)); assert_eq!(Space::Lab([1.; 3], [0.; 4]).rgb(&[100., 0., 0.]) >> 8 & 0xFF, 255);
    let go = |src: &[u8], x: &[f32]| { let src = [b"{", src, b"}"].concat(); let mut l = Lex::new(&src, 1, false); let code = program(&mut l, 0, &mut 0).unwrap(); let mut s = x.to_vec(); steps(&code, &mut s).unwrap(); s };
    assert_eq!(go(b"dup 0.5 gt { 1 exch sub } { 2 mul } ifelse", &[0.25]), [0.5]); assert_eq!(go(b"dup 0.5 gt { 1 exch sub } { 2 mul } ifelse", &[0.75]), [0.25]); assert_eq!(go(b"3 1 roll 1 index", &[1., 2., 3.]), [3., 1., 2., 1.]); assert_eq!(go(b"7 2 mod 9 sqrt 90 sin", &[]), [1., 3., 1.]);
    let p = Func::Pow { dom: vec![0., 1.], range: vec![], a: vec![0., 1.], z: vec![1., 0.], e: 1. }; assert_eq!(p.run(&[0.25]), [0.25, 0.75]); let g = Func::Grid { dom: vec![0., 1.], range: vec![0., 1.], size: vec![3], enc: vec![0., 2.], dec: vec![0., 1.], v: vec![0., 1., 0.], n: 1 }; assert_eq!((g.run(&[0.25])[0], g.run(&[0.5])[0], g.run(&[9.])[0]), (0.5, 1., 0.));
    let mut o = [0; 3]; Paint::new(&Space::Gray, 1, &[1., 0.]).row(&[0b1010_0000], &mut o); assert_eq!(o, [0xFF000000, 0xFFFFFFFF, 0xFF000000]);
}
