//! Las formas normales de Unicode (NFC, NFD, NFKC y NFKD) y cómo se leen los nombres de sitio que no están en inglés (UTS #46).
//! Las tablas las hace `tools/norms.py`; se abren la primera vez que hacen falta.
use std::collections::HashMap;
use std::sync::OnceLock;
static BIN: &[u8] = include_bytes!("datos/normas.bin");

/// Cada uno: hasta dónde llega el trozo (sin contarlo) y de qué clase es.
type Runs = Vec<(u32, u8)>;
struct Tables { marks: Runs, never: Runs, way: Runs, tie: Runs, site: Runs, /** en qué se convierte en un nombre de sitio */ to: HashMap<u32, Vec<u32>>, /** en qué se separa, y si solo se parece */ apart: HashMap<u32, (bool, Vec<u32>)>, pairs: HashMap<(u32, u32), u32> }
struct In<'a> { b: &'a [u8], i: usize }
impl In<'_> {
    fn byte(&mut self) -> u8 { self.i += 1; self.b.get(self.i - 1).copied().unwrap_or(0) }
    fn num(&mut self) -> u32 { let (mut v, mut s) = (0, 0); loop { let b = self.byte(); v |= (b as u32 & 127) << s; s += 7; if b < 128 || s > 28 { return v; } } }
    fn word(&mut self, n: u8, mut last: u32) -> Vec<u32> { (0..n).map(|_| { let d = self.num(); last = if d & 1 == 0 { last + (d >> 1) } else { last - (d >> 1) - 1 }; last }).collect() }
}
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new(); T.get_or_init(|| {
        let all = crate::pics::unzip(BIN, "", 1 << 22).unwrap_or_default(); let mut at = 0; let mut next = || { let n = crate::pics::le32(&all, at).unwrap_or(0); at += 4 + n; In { b: &all[at - n..at], i: 0 } };
        let runs = |mut s: In| { let (mut r, mut c) = (vec![], 0); while s.i < s.b.len() { c += s.num(); r.push((c, s.byte())); } r }; let (marks, never, way, tie) = (runs(next()), runs(next()), runs(next()), runs(next()));
        let (mut s, mut site, mut to, mut c) = (next(), Runs::new(), HashMap::new(), 0); while s.i < s.b.len() { let n = s.num(); let k = s.byte(); if k == 3 { let n = s.byte(); to.insert(c, s.word(n, c)); } c += n; match site.last_mut() { Some(l) if l.1 == k => l.0 = c, _ => site.push((c, k)) } }
        let (mut s, mut apart, mut c) = (next(), HashMap::new(), 0); while s.i < s.b.len() { c += s.num(); let n = s.byte(); apart.insert(c, (n & 1 == 1, s.word(n >> 1, c))); }
        let pairs = apart.iter().filter(|(c, (like, w))| !like && w.len() == 2 && class(&never, **c) == 0).map(|(&c, (_, w))| ((w[0], w[1]), c)).collect(); Tables { marks, never, way, tie, site, to, apart, pairs }
    })
}
fn class(r: &Runs, c: u32) -> u8 { r.get(r.partition_point(|x| x.0 <= c)).map_or(0, |x| x.1) }

/// Pone un texto en una de las cuatro formas: `like`, también lo que solo se parece (la K); `join`, junto (la C).
pub fn form(s: &[u32], like: bool, join: bool) -> Vec<u32> {
    if s.iter().all(|&c| c < if like { 0xA0 } else if join { 0x300 } else { 0xC0 }) { return s.to_vec(); } let t = tables(); let mut o: Vec<(u32, u8)> = Vec::with_capacity(s.len());
    fn split(t: &Tables, c: u32, like: bool, o: &mut Vec<(u32, u8)>) {
        if let Some(i) = c.checked_sub(0xAC00).filter(|&i| i < 11172) { o.push((0x1100 + i / 588, 0)); o.push((0x1161 + i % 588 / 28, 0)); if i % 28 > 0 { o.push((0x11A7 + i % 28, 0)); } return; }
        match if c < 0xA0 { None } else { t.apart.get(&c) } { Some((k, w)) if like || !k => for &c in w { split(t, c, like, o); }, _ => o.push((c, if c < 0x300 { 0 } else { class(&t.marks, c) })) }
    }
    for &c in s { split(t, c, like, &mut o); } let mut i = 0; while i < o.len() { if o[i].1 == 0 { i += 1; continue; } let e = i + o[i..].iter().take_while(|x| x.1 > 0).count(); o[i..e].sort_by_key(|x| x.1); i = e; }
    if !join { return o.into_iter().map(|x| x.0).collect(); }
    // se junta cada marca con la letra que la lleva, si no hay otra de su clase en medio
    let mut r: Vec<u32> = Vec::with_capacity(o.len()); let (mut head, mut last) = (None, 0u8);
    for (c, k) in o {
        if let Some(h) = head { let a: u32 = r[h]; if (last == 0 && h + 1 == r.len()) || last > 0 && last < k {
            let one = if (0x1100..0x1113).contains(&a) && (0x1161..0x1176).contains(&c) { Some(0xAC00 + ((a - 0x1100) * 21 + c - 0x1161) * 28) } else if (0xAC00..0xD7A4).contains(&a) && (a - 0xAC00) % 28 == 0 && (0x11A8..0x11C3).contains(&c) { Some(a + c - 0x11A7) } else { t.pairs.get(&(a, c)).copied() }; if let Some(x) = one { r[h] = x; continue; }
        } } if k == 0 { head = Some(r.len()); } last = k; r.push(c);
    } r
}
pub fn text(s: &str, like: bool, join: bool) -> String { form(&s.chars().map(|c| c as u32).collect::<Vec<_>>(), like, join).into_iter().filter_map(char::from_u32).collect() }

/// Un nombre de sitio con letras que no son del inglés, como lo entiende la red. Nada: no puede existir.
pub fn site(d: &str) -> Option<String> {
    let t = tables(); let mut v = vec![]; for c in d.chars() { let c = c as u32; match class(&t.site, c) { 1 => {} 3 => v.extend_from_slice(t.to.get(&c)?), 2 => return None, _ => v.push(c) } } let v = form(&v, false, true);
    let ls: Vec<Vec<u32>> = v.split(|&c| c == 46).map(|l| { if !l.starts_with(&[120, 110, 45, 45]) { return Some(l.to_vec()); } let s: String = l[4..].iter().filter_map(|&c| char::from_u32(c)).collect(); let u: Vec<u32> = crate::url::unpuny(&s)?.chars().map(|c| c as u32).collect(); (u.iter().any(|&c| c > 127) && form(&u, false, true) == u && u.iter().all(|&c| class(&t.site, c) == 0)).then_some(u) }).collect::<Option<_>>()?;
    let way = |c: u32| class(&t.way, c); let right = ls.iter().flatten().any(|&c| matches!(way(c), 1 | 2));
    for l in &ls {
        let Some(&a) = l.first() else { continue }; if a > 127 && crate::js::uni::prop("M").is_some_and(|m| crate::js::uni::has(&m, a)) { return None; }
        // lo que une o separa letras solo vale entre letras que se unen
        for (i, &c) in l.iter().enumerate() { if c != 0x200C && c != 0x200D || i > 0 && class(&t.marks, l[i - 1]) == 9 { continue; } let tie = |c: &&u32| class(&t.tie, **c) != 4; if c == 0x200D || !matches!(l[..i].iter().rev().find(tie).map(|&c| class(&t.tie, c)), Some(1 | 2)) || !matches!(l[i + 1..].iter().find(tie).map(|&c| class(&t.tie, c)), Some(1 | 3)) { return None; } }
        // ni se pueden mezclar las que se escriben hacia un lado y hacia el otro de forma que engañen
        if right { let w: Vec<u8> = l.iter().map(|&c| way(c)).collect(); let end = *w.iter().rev().find(|&&x| x != 4)?; let ok = match w[0] { 1 => w.iter().all(|x| (1..6).contains(x)) && matches!(end, 1..=3) && !(w.contains(&2) && w.contains(&3)), 0 => w.iter().all(|x| matches!(x, 0 | 3..=5)) && matches!(end, 0 | 3), _ => false }; if !ok { return None; } }
    }
    let o = ls.iter().map(|l| { let s: String = l.iter().filter_map(|&c| char::from_u32(c)).collect(); if s.is_ascii() { Some(s) } else { crate::url::puny(&s) } }).collect::<Option<Vec<_>>>()?; Some(o.join("."))
}

#[cfg(test)] #[test] fn formas() {
    for (a, c, d, kc, kd) in [("\u{1E0B}\u{323}", "\u{1E0D}\u{307}", "d\u{323}\u{307}", "\u{1E0D}\u{307}", "d\u{323}\u{307}"), ("\u{AC01}", "\u{AC01}", "\u{1100}\u{1161}\u{11A8}", "\u{AC01}", "\u{1100}\u{1161}\u{11A8}"), ("\u{1100}\u{1161}\u{11A8}", "\u{AC01}", "\u{1100}\u{1161}\u{11A8}", "\u{AC01}", "\u{1100}\u{1161}\u{11A8}"), ("\u{FB01}\u{B2}\u{212B}", "\u{FB01}\u{B2}\u{C5}", "\u{FB01}\u{B2}A\u{30A}", "fi2\u{C5}", "fi2A\u{30A}"), ("\u{958}\u{FB1D}", "\u{915}\u{93C}\u{5D9}\u{5B4}", "\u{915}\u{93C}\u{5D9}\u{5B4}", "\u{915}\u{93C}\u{5D9}\u{5B4}", "\u{915}\u{93C}\u{5D9}\u{5B4}"), ("a\u{315}\u{300}", "\u{E0}\u{315}", "a\u{300}\u{315}", "\u{E0}\u{315}", "a\u{300}\u{315}"), ("\u{304B}\u{3099}", "\u{304C}", "\u{304B}\u{3099}", "\u{304C}", "\u{304B}\u{3099}"), ("\u{1100}\u{1161}\u{11A7}", "\u{AC00}\u{11A7}", "\u{1100}\u{1161}\u{11A7}", "\u{AC00}\u{11A7}", "\u{1100}\u{1161}\u{11A7}"), ("\u{344}\u{3B1}\u{345}", "\u{308}\u{301}\u{1FB3}", "\u{308}\u{301}\u{3B1}\u{345}", "\u{308}\u{301}\u{1FB3}", "\u{308}\u{301}\u{3B1}\u{345}"), ("\u{2126}\u{FF76}\u{FF9E}\u{3392}", "\u{3A9}\u{FF76}\u{FF9E}\u{3392}", "\u{3A9}\u{FF76}\u{FF9E}\u{3392}", "\u{3A9}\u{30AC}MHz", "\u{3A9}\u{30AB}\u{3099}MHz")] { assert_eq!([text(a, false, true), text(a, false, false), text(a, true, true), text(a, true, false)], [c, d, kc, kd], "{a}"); }
    for (a, w) in [("España.es", "xn--espaa-rta.es"), ("faß.de", "xn--fa-hia.de"), ("ＧＯ。com", "go.com"), ("例え.テスト", "xn--r8jz45g.xn--zckzah"), ("نامه‌ای", "xn--mgba3gch31f060k"), ("xn--a.ß", ""), ("\u{200D}.example", ""), ("يa", ""), ("www‥b.net", ""), ("look\u{34F}out.net", "lookout.net"), ("foo\u{300}.com", "xn--fo-3ja.com"), ("=\u{338}", "xn--1ch")] { assert_eq!(site(a).unwrap_or_default(), w, "{a}"); }
}
