//! Escrituras en las que cada letra cambia según las de al lado: une, sustituye, ordena y coloca los signos siguiendo las tablas
//! GSUB y GPOS del archivo de letras. El latín, el griego, el cirílico o el chino no pasan por aquí: una letra, un dibujo.
use crate::ttf::{Face, b2, b4, s2, seek};

/// Un signo colocado: dibujo, avance y desplazamiento, en unidades del archivo.
#[derive(Clone, Copy, Default)]
pub struct G { pub g: u16, pub adv: i32, pub dx: i32, pub dy: i32, c: u32, mask: u32, lig: u16, comp: u16, /** a qué signo va pegado */ on: Option<(usize, i32, i32)>, cat: Cat, syl: u16 }
#[derive(Clone, Copy, PartialEq, Default)]
enum Cat { #[default] X, C, V, H, N, /** vocal que se escribe antes */ Pre, M, S, Ra, J, /** erre que se escribe delante */ Up }
const ALL: u32 = 1; const ISOL: u32 = 2; const FINA: u32 = 4; const MEDI: u32 = 8; const INIT: u32 = 16; const RPHF: u32 = 32; const HALF: u32 = 64; const POST: u32 = 128;
type Tag = &'static [u8; 4];
#[derive(Clone, Copy, PartialEq)]
enum Kind { Plain, Arab, Indic, Khmer, Mymr }

/// Escritura de un signo: sus nombres en el archivo (el nuevo y el antiguo) y cómo se trata.
fn script(c: u32) -> (Tag, Tag, Kind) {
    use Kind::*;
    match c {
        0x590..=0x5FF | 0xFB1D..=0xFB4F => (b"hebr", b"hebr", Plain), 0x700..=0x74F | 0x860..=0x86F => (b"syrc", b"syrc", Arab), 0x600..=0x77F | 0x8A0..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => (b"arab", b"arab", Arab), 0x780..=0x7BF => (b"thaa", b"thaa", Plain), 0x7C0..=0x7FF => (b"nko ", b"nko ", Arab),
        0x900..=0x97F | 0xA8E0..=0xA8FF => (b"dev2", b"deva", Indic), 0x980..=0x9FF => (b"bng2", b"beng", Indic), 0xA00..=0xA7F => (b"gur2", b"guru", Indic), 0xA80..=0xAFF => (b"gjr2", b"gujr", Indic), 0xB00..=0xB7F => (b"ory2", b"orya", Indic), 0xB80..=0xBFF => (b"tml2", b"taml", Indic), 0xC00..=0xC7F => (b"tel2", b"telu", Indic), 0xC80..=0xCFF => (b"knd2", b"knda", Indic), 0xD00..=0xD7F => (b"mlm2", b"mlym", Indic), 0xD80..=0xDFF => (b"sinh", b"sinh", Indic),
        0xE00..=0xE7F => (b"thai", b"thai", Plain), 0xE80..=0xEFF => (b"lao ", b"lao ", Plain), 0xF00..=0xFFF => (b"tibt", b"tibt", Plain), 0x1000..=0x109F | 0xAA60..=0xAA7F | 0xA9E0..=0xA9FF => (b"mym2", b"mymr", Mymr), 0x1780..=0x17FF => (b"khmr", b"khmr", Khmer), 0x1800..=0x18AF => (b"mong", b"mong", Arab),
        0x370..=0x3FF | 0x1F00..=0x1FFF => (b"grek", b"grek", Plain), 0x400..=0x52F => (b"cyrl", b"cyrl", Plain), _ => (b"latn", b"DFLT", Plain),
    }
}
/// ¿Se escribe de derecha a izquierda?
pub fn rtl(c: char) -> bool { matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF) }
/// Tildes y demás signos que se ponen encima, debajo o alrededor del anterior.
pub fn mark(c: char) -> bool { matches!(c as u32, 0x300..=0x36F | 0x483..=0x489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F) }

/// Coloca un trozo escrito con una sola escritura y un solo archivo. Los de derecha a izquierda salen ya dados la vuelta.
pub fn shape(f: &Face, s: &str) -> Vec<G> {
    let (tag, old, kind) = script(s.chars().map(|c| c as u32).find(|&c| c > 0x2FF && !mark(char::from_u32(c).unwrap_or(' ')) && c != 0x200C && c != 0x200D).unwrap_or(0)); let back = s.chars().any(rtl);
    let mut v: Vec<G> = Vec::with_capacity(s.len()); for c in s.chars() { for c in split(c).into_iter().filter(|&c| c != 0 && !(0xFE00..0xFE10).contains(&c)) { v.push(G { g: char::from_u32(c).map_or(0, |c| f.gid(c)), c, mask: ALL, ..Default::default() }); } }
    if f.gsub == 0 && f.morx != 0 { apple(&f.b, f.morx, back, &mut v); }
    let tags = [tag, old, b"DFLT", b"latn"]; let sub = Ot::new(f, f.gsub, false, &tags); let run = |v: &mut Vec<G>, l: &[&[(Tag, u32)]]| for s in l { sub.stage(v, s); }; let all = |l: &[Tag]| l.iter().map(|&t| (t, ALL)).collect::<Vec<_>>();
    match kind {
        Kind::Arab => { join(&mut v); run(&mut v, &[&all(&[b"ccmp", b"locl"]), &[(b"isol", ISOL)], &[(b"fina", FINA)], &[(b"medi", MEDI)], &[(b"init", INIT)], &all(&[b"rlig"]), &all(&[b"calt"]), &all(&[b"liga", b"clig", b"mset"])]); }
        Kind::Plain => { for k in 1..v.len() { if matches!((v[k].c, v[k - 1].c), (0xE4D, 0xE48..=0xE4B) | (0xECD, 0xEC8..=0xECB)) { v.swap(k, k - 1); } } run(&mut v, &[&all(&[b"ccmp", b"locl", b"rlig", b"calt", b"clig", b"liga", b"abvs", b"blws"])]) }
        Kind::Khmer | Kind::Mymr => { early(&mut v, kind == Kind::Khmer); run(&mut v, &[&all(&[b"locl", b"ccmp"]), &all(&[b"rphf"]), &all(&[b"pref"]), &all(&[b"blwf"]), &all(&[b"abvf"]), &all(&[b"pstf"]), &all(&[b"cfar"]), &all(&[b"pres", b"abvs", b"blws", b"psts", b"clig", b"calt", b"liga", b"rlig"])]); }
        Kind::Indic => {
            indic(&sub, &mut v, tag); run(&mut v, &[&all(&[b"locl", b"ccmp"]), &all(&[b"nukt"]), &all(&[b"akhn"]), &[(b"rphf", RPHF)], &all(&[b"rkrf"])]); front(&sub, &mut v); run(&mut v, &[&[(b"blwf", POST)], &[(b"abvf", POST)], &[(b"half", HALF)], &[(b"pstf", POST)], &all(&[b"vatu"]), &all(&[b"cjct"])]);
            settle(&mut v, tag); run(&mut v, &[&all(&[b"init", b"pres", b"abvs", b"blws", b"psts", b"haln", b"calt", b"clig", b"liga"])]);
        }
    }
    v.retain(|g| !matches!(g.c, 0x200B..=0x200F | 0xFE00..=0xFE0F | 0xE0020..=0xE007F) || (g.c == 0x200D && g.lig != 0)); let flat = matches!(kind, Kind::Arab | Kind::Plain); for g in &mut v { g.adv = if flat && f.gdef != 0 && sub.class(g.g) == 3 { 0 } else { f.adv(g.g) }; }
    let pos = Ot::new(f, f.gpos, true, &tags); pos.stage(&mut v, &all(&[b"curs", b"kern", b"dist", b"abvm", b"blwm", b"mark", b"mkmk"]));
    // cada signo pegado se mide desde el suyo: hay que descontar lo que se ha avanzado entre los dos
    for i in 0..v.len() { let Some((j, x, y)) = v[i].on else { continue }; if j >= i { continue; } let gone: i32 = if back { -v[j + 1..=i].iter().map(|g| g.adv).sum::<i32>() } else { v[j..i].iter().map(|g| g.adv).sum() }; (v[i].dx, v[i].dy) = (v[j].dx + x - gone, v[j].dy + y); } if back { v.reverse(); } v
}

/// Vocales que se escriben en dos trozos, uno a cada lado.
fn split(c: char) -> [u32; 3] {
    let c = c as u32; let (a, b, d) = match c {
        0x9CB => (0x9C7, 0x9BE, 0), 0x9CC => (0x9C7, 0x9D7, 0), 0xB48 => (0xB47, 0xB56, 0), 0xB4B => (0xB47, 0xB3E, 0), 0xB4C => (0xB47, 0xB57, 0), 0xBCA => (0xBC6, 0xBBE, 0), 0xBCB => (0xBC7, 0xBBE, 0), 0xBCC => (0xBC6, 0xBD7, 0), 0xC48 => (0xC46, 0xC56, 0), 0xCC0 => (0xCBF, 0xCD5, 0), 0xCC7 => (0xCC6, 0xCD5, 0), 0xCC8 => (0xCC6, 0xCD6, 0), 0xCCA => (0xCC6, 0xCC2, 0), 0xCCB => (0xCC6, 0xCC2, 0xCD5),
        0xD4A => (0xD46, 0xD3E, 0), 0xD4B => (0xD47, 0xD3E, 0), 0xD4C => (0xD46, 0xD57, 0), 0xDDA => (0xDD9, 0xDCA, 0), 0xDDC => (0xDD9, 0xDCF, 0), 0xDDD => (0xDD9, 0xDCF, 0xDCA), 0xDDE => (0xDD9, 0xDDF, 0), 0x17BE | 0x17BF | 0x17C0 | 0x17C4 | 0x17C5 => (0x17C1, c, 0), 0xE33 => (0xE4D, 0xE32, 0), 0xEB3 => (0xECD, 0xEB2, 0), _ => (c, 0, 0),
    }; [a, b, d]
}

/// Árabe y parecidas: qué forma toca a cada letra según se una por delante, por detrás o por los dos lados.
fn join(v: &mut [G]) {
    // 0: no se une; 1: solo a la anterior; 2: a las dos; 3: transparente (no cuenta)
    let ty = |c: u32| match c {
        0x64B..=0x65F | 0x670 | 0x6D6..=0x6DC | 0x6DF..=0x6E4 | 0x6E7 | 0x6E8 | 0x6EA..=0x6ED | 0x610..=0x61A | 0x711 | 0x730..=0x74A | 0x7EB..=0x7F3 | 0x8D3..=0x8FF | 0x200E | 0x200F | 0x180B..=0x180D => 3,
        0x622..=0x625 | 0x627 | 0x629 | 0x62F..=0x632 | 0x648 | 0x671..=0x673 | 0x675..=0x677 | 0x688..=0x699 | 0x6C0 | 0x6C3..=0x6CB | 0x6CD | 0x6CF | 0x6D2 | 0x6D3 | 0x6D5 | 0x6EE | 0x6EF | 0x710 | 0x715..=0x719 | 0x71E | 0x728 | 0x72A | 0x72C | 0x72F | 0x759..=0x75B | 0x76B | 0x76C | 0x771 | 0x773 | 0x774 | 0x778 | 0x779 | 0x8AA..=0x8AC | 0x8AE => 1,
        0x620..=0x64A | 0x66E..=0x6D3 | 0x6FA..=0x6FF | 0x712..=0x76A | 0x76D..=0x77F | 0x7CA..=0x7EA | 0x7FA | 0x8A0..=0x8C7 | 0x200D | 0x1807 | 0x180A | 0x1820..=0x18AA if c != 0x621 && c != 0x674 && c != 0x6D4 => 2, _ => 0,
    };
    let mut last: Option<(usize, bool)> = None;   // la anterior, y si se une a la siguiente
    for i in 0..v.len() { let t = ty(v[i].c); if t == 3 { continue; } let tie = t > 0 && last.is_some_and(|l| l.1); if tie { let k = last.unwrap().0; let m = &mut v[k].mask; *m = ALL | if *m & FINA != 0 { MEDI } else { INIT }; } v[i].mask = ALL | if tie { FINA } else { ISOL }; last = Some((i, t == 2)); }
}

/// Jemer y birmano: lo que se escribe antes de la consonante va delante de ella.
fn early(v: &mut Vec<G>, khmer: bool) {
    let mut i = 0;
    while i < v.len() {
        let head = |c: u32| if khmer { matches!(c, 0x1780..=0x17B3) } else { matches!(c, 0x1000..=0x102A | 0x103F | 0x104E | 0x1050..=0x1055 | 0x105A..=0x105D | 0x1061 | 0x1065 | 0x1066 | 0x106E..=0x1070 | 0x1075..=0x1081 | 0xAA60..=0xAA7A) }; let tie = if khmer { 0x17D2 } else { 0x1039 };
        let kinzi = !khmer && i + 2 < v.len() && v[i + 1].c == 0x103A && v[i + 2].c == 0x1039; let mut e = i + if kinzi { 4 } else { 1 }; while e < v.len() && (!head(v[e].c) || v[e - 1].c == tie) { e += 1; } let e = e.min(v.len()); let mut at = i;
        if head(v[i].c) {
            if kinzi && i + 3 < e { v[i..i + 4].rotate_left(3); }
            for k in i + 1..e { if if khmer { matches!(v[k].c, 0x17C1..=0x17C3) } else { v[k].c == 0x1031 } { v[at..=k].rotate_right(1); at += 1; } }
            for k in at + 1..e { if khmer { if v[k].c == 0x179A && v[k - 1].c == 0x17D2 { v[at..=k].rotate_right(2); at += 2; } } else if v[k].c == 0x103C { v[at..=k].rotate_right(1); at += 1; } }
        } i = e;
    }
}

/// Escrituras de la India: qué es cada signo. Todas ordenan su trozo de Unicode igual, menos la cingalesa.
fn kind_of(c: u32) -> Cat {
    use Cat::*; let o = c & 0x7F;
    if c == 0x200C || c == 0x200D { return J; } if !(0x900..0xE00).contains(&c) { return X; }
    if c >= 0xD80 { return match o { 0x02 | 0x03 => S, 0x05..=0x16 => V, 0x3B => Ra, 0x1A..=0x46 => C, 0x4A => H, 0x59 | 0x5B => Pre, 0x4F..=0x5F | 0x72 | 0x73 => M, _ => X }; }
    if matches!(c, 0x93F | 0x9BF | 0x9C7 | 0x9C8 | 0xA3F | 0xABF | 0xB47 | 0xBC6..=0xBC8 | 0xD46..=0xD48) { return Pre; }
    match o { 0x00..=0x03 | 0x51..=0x54 if c != 0xD54 => S, 0x30 => Ra, 0x70 if c == 0x9F0 => Ra, 0x70 | 0x71 if c < 0xA00 => S, 0x70 | 0x71 if (0xA70..=0xA71).contains(&c) => S, 0x04..=0x14 | 0x60 | 0x61 => V, 0x15..=0x39 | 0x58..=0x5F => C, 0x3C => N, 0x4D => H, 0x3E..=0x4C | 0x55..=0x57 | 0x62 | 0x63 => M, _ => X }
}
/// Parte en sílabas, busca la consonante principal de cada una y marca el papel de las demás.
fn indic(o: &Ot, v: &mut Vec<G>, tag: Tag) {
    use Cat::*; for g in v.iter_mut() { g.cat = kind_of(g.c); } let cons = |c: Cat| c == C || c == Ra; let (mut i, mut syl) = (0, 0u16); let few = matches!(tag, b"tel2" | b"knd2");
    let form = |h: G, c: G| [b"blwf", b"pstf", b"pref"].iter().any(|t: &&'static [u8; 4]| { let mut w = vec![G { mask: ALL, ..h }, G { mask: ALL, ..c }]; o.stage(&mut w, &[(*t, ALL)]); w.len() < 2 || w[0].g != h.g || w[1].g != c.g });
    while i < v.len() {
        syl = syl.wrapping_add(1); let st = i; let mut e = i + 1;
        if cons(v[i].cat) || v[i].cat == V || v[i].cat == X { while e < v.len() { let c = v[e].cat; if c == X || c == V { break; } if cons(c) && !(v[e - 1].cat == H || (v[e - 1].cat == J && e > st + 1 && v[e - 2].cat == H)) { break; } e += 1; } }
        let s = &mut v[st..e]; for g in s.iter_mut() { g.syl = syl; } i = e;
        let reph = s.len() > 2 && s[0].cat == Ra && s[1].cat == H && if matches!(tag, b"tel2" | b"sinh") { s[2].cat == J && s[2].c == 0x200D } else { cons(s[2].cat) || s[2].cat == V } && tag != b"mlm2" && tag != b"tml2"; let from = if reph { 2 } else { 0 };
        let all: Vec<usize> = (from..s.len()).filter(|&k| cons(s[k].cat)).collect(); let Some(&first) = all.first() else { if reph { s[0].mask |= RPHF; s[1].mask |= RPHF; } continue };
        let mut base = first; if !few { for &k in all.iter().rev() { base = k; if k == first || s[k - 1].cat != H || !(tag != b"dev2" && tag != b"gjr2" && tag != b"sinh" && form(s[k - 1], s[k])) { break; } } }
        if reph { s[0].mask |= RPHF; s[1].mask |= RPHF; } for k in from..base { s[k].mask |= HALF; } for k in 2..s.len() { if s[k].c == 0x200C && s[k - 1].cat == H { s[k - 1].mask &= !HALF; s[k - 2].mask &= !HALF; } } for g in &mut s[base + 1..] { g.mask |= POST; } if s.get(base + 1).is_some_and(|g| g.cat == J && g.c == 0x200D) { s[base].mask |= HALF; }
        if let Some(k) = (base..s.len()).find(|&k| s[k].cat == Pre) { s[from..=k].rotate_right(1); }
    }
}
/// La erre que algunas escrituras ponen delante aunque se pronuncie después: la que forme el archivo queda marcada.
fn front(o: &Ot, v: &mut Vec<G>) { let tied = |g: &G| g.cat == Cat::C && kind_of(g.c) == Cat::H; for g in v.iter_mut() { if tied(g) { g.c = 0x915; } } o.stage(v, &[(b"pref", POST)]); for g in v.iter_mut() { if tied(g) { g.cat = Cat::Up; } } }
/// Tras formar las medias letras: la vocal que va delante se arrima a lo que ha quedado de su consonante, y la erre alta pasa a su sitio.
fn settle(v: &mut [G], tag: Tag) {
    use Cat::*; let mut i = 0;
    while i < v.len() {
        let e = v[i..].iter().position(|g| g.syl != v[i].syl).map_or(v.len(), |k| i + k); let s = &mut v[i..e]; i = e; let reph = s.len() > 1 && s[0].cat == Ra && s[0].mask & RPHF != 0 && s[1].mask & RPHF == 0;
        if let Some(p) = s.iter().position(|g| g.cat == Pre) { if let Some(h) = (p + 1..s.len()).rev().find(|&k| s[k].cat == H && s[k].mask & HALF != 0 && s[k].lig == 0) { s[p..=h].rotate_left(1); } }
        if let Some(k) = s.iter().position(|g| g.cat == Up) { let to = s.iter().position(|g| matches!(g.cat, C | Ra | V) && g.mask & RPHF == 0).unwrap_or(k); if to < k { s[to..=k].rotate_right(1); } }
        if reph { let main = s.iter().rposition(|g| matches!(g.cat, C | Ra | V) && g.mask & RPHF == 0).unwrap_or(0); let to = match tag { b"ory2" | b"sinh" | b"bng2" => main, _ => s.iter().rposition(|g| g.cat != S).unwrap_or(0).max(main) }; s[..=to].rotate_left(1); }
    }
}

/// ¿Junta palabras enteras en un solo signo? Así funcionan las letras de iconos.
pub fn names(f: &Face) -> bool {
    if f.gsub == 0 { return false; } let o = Ot::new(f, f.gsub, false, &[]); let b = o.b;
    (0..200).any(|n| { let (l, ..) = o.look(n); l != 0 && (0..b2(b, l + 4).min(20)).any(|i| { let s = l + b2(b, l + 6 + i * 2); let s = match b2(b, l) { 4 => s, 7 if b2(b, s + 2) == 4 => s + b4(b, s + 4), _ => return false }; (0..b2(b, s + 4).min(60)).any(|j| { let s = s + b2(b, s + 6 + j * 2); (0..b2(b, s).min(30)).any(|k| b2(b, s + b2(b, s + 2 + k * 2) + 2) >= 6) }) }) })
}

// ---------- las tablas de Apple ----------
const GONE: u16 = 0xFFFF;
/// Lo que dice de un signo una de sus listas, en cualquiera de los formatos.
fn value(b: &[u8], o: usize, g: u16) -> Option<usize> {
    let g = g as usize; let (size, n) = (b2(b, o + 2), b2(b, o + 4)); let r = |i: usize| o + 12 + i * size; let find = || seek(n, g, |i| b2(b, r(i)));
    match b2(b, o) {
        0 => Some(b2(b, o + 2 + g * 2)), 6 => find().filter(|&i| b2(b, r(i)) == g).map(|i| b2(b, r(i) + 2)), 8 => g.checked_sub(size).filter(|&k| k < n).map(|k| b2(b, o + 6 + k * 2)),
        f @ (2 | 4) => find().filter(|&i| b2(b, r(i) + 2) <= g).map(|i| { let x = b2(b, r(i) + 4); if f == 2 { x } else { b2(b, o + x + (g - b2(b, r(i) + 2)) * 2) } }), _ => None,
    }
}
/// La tabla `morx`, que llevan los archivos de Apple en vez de GSUB: cambiar un signo por otro, según los de al lado o no, y unir varios. Así salen las banderas y las familias de sus emojis.
/// límite: ni mueve signos de sitio ni mete nuevos (los tipos 0 y 5), que son cosa de sus letras antiguas de la India.
fn apple(b: &[u8], t: usize, back: bool, v: &mut Vec<G>) {
    let (mut c, mut fuel) = (t + 8, v.len() * 200 + 20_000);
    for _ in 0..b4(b, t + 4).min(100) {
        let mut s = c + 16 + b4(b, c + 8) * 12;
        for _ in 0..b4(b, c + 12).min(500) {
            let (len, how) = (b4(b, s), b4(b, s + 4)); if len < 12 { break; } let turn = (how >> 30 & 1 != 0) != (back && how >> 28 & 1 == 0);
            if b4(b, c) & b4(b, s + 8) != 0 && (how >> 31 == 0 || how >> 29 & 1 != 0) { if turn { v.reverse(); } walk(b, s + 12, how & 0xFF, v, &mut fuel); if turn { v.reverse(); } } s += len;
        }
        let len = b4(b, c + 4); if len < 16 { break; } c += len;
    } v.retain(|g| g.g != GONE);
}
/// Recorre los signos con una de sus máquinas de estados: cada signo es de una clase, y el estado y la clase dicen qué hacer y cuál es el estado siguiente.
fn walk(b: &[u8], o: usize, ty: usize, v: &mut [G], fuel: &mut usize) {
    if ty == 4 { for g in v.iter_mut().filter(|g| g.g != GONE) { if let Some(n) = value(b, o, g.g) { g.g = n as u16; } } } if ty != 1 && ty != 2 || v.is_empty() { return; }
    let at = |k: usize| o + b4(b, o + k * 4); let wide = b4(b, o); let (mut st, mut i, mut mark, mut held) = (0, 0, None, vec![]);
    while *fuel > 0 {
        *fuel -= 1; let k = match v.get(i) { None => 0, Some(g) if g.g == GONE => 2, Some(g) => value(b, at(1), g.g).filter(|&k| k < wide).unwrap_or(1) };
        let e = at(3) + b2(b, at(2) + (st * wide + k) * 2) * if ty == 1 { 8 } else { 6 }; let fl = b2(b, e + 2);
        if ty == 1 {
            if i < v.len() || mark.is_some() { for (x, p) in [(b2(b, e + 4), mark.unwrap_or(0)), (b2(b, e + 6), i.min(v.len() - 1))] { if x != 0xFFFF && let Some(n) = value(b, at(4) + b4(b, at(4) + x * 4), v[p].g) { v[p].g = n as u16; } } } if fl & 0x8000 != 0 { mark = Some(i.min(v.len() - 1)); }
        } else {
            if fl & 0x8000 != 0 && held.last() != Some(&i) { held.push(i); }
            // de la última a la primera: entre todas dicen qué dibujo sale, que se queda en el sitio de la primera
            if fl & 0x2000 != 0 && i < v.len() { let (mut a, mut n) = (b2(b, e + 4), 0); let mut top = held.len(); while top > 0 { top -= 1; let p = held[top]; let act = b4(b, at(4) + a * 4) as u32; n += usize::try_from(at(5) as i64 + (v[p].g as i64 + ((act << 2) as i32 >> 2) as i64) * 2).map_or(0, |q| b2(b, q)); if act >> 30 != 0 { v[p].g = b2(b, at(6) + n * 2) as u16; for &x in &held[top + 1..] { v[x].g = GONE; } held.truncate(top + 1); } if act >> 31 != 0 { break; } if top == 0 { held.clear(); } a += 1; } }
        }
        if i >= v.len() { return; } st = b2(b, e); if fl & 0x4000 == 0 { i += 1; }
    }
}

// ---------- las tablas ----------
struct Ot<'a> { f: &'a Face, b: &'a [u8], t: usize, pos: bool, lang: usize }
impl<'a> Ot<'a> {
    fn new(f: &'a Face, t: usize, pos: bool, tags: &[Tag]) -> Ot<'a> {
        let b = &*f.b; let l = t + b2(b, t + 4); let find = |g: &Tag| (0..b2(b, l).min(200)).find(|&i| b.get(l + 2 + i * 6..l + 6 + i * 6) == Some(&g[..])).map(|i| l + b2(b, l + 6 + i * 6)); let lang = if t == 0 { 0 } else { tags.iter().find_map(find).map_or(0, |s| s + if b2(b, s) != 0 { b2(b, s) } else { b2(b, s + 8) }) }; Ot { f, b, t, pos, lang }
    }
    /// Aplica a la vez varias funciones del archivo, en el orden que dice él, cada una a los signos que llevan su marca.
    fn stage(&self, v: &mut Vec<G>, want: &[(Tag, u32)]) {
        if self.lang == 0 { return; } let (b, fl) = (self.b, self.t + b2(self.b, self.t + 6)); let mut l: Vec<(usize, u32)> = vec![];
        for i in 0..b2(b, self.lang + 4).min(500) { let k = b2(b, self.lang + 6 + i * 2); let r = fl + 2 + k * 6; let Some(&(_, m)) = want.iter().find(|w| b.get(r..r + 4) == Some(&w.0[..])) else { continue }; let o = fl + b2(b, r + 4); for j in 0..b2(b, o + 2).min(500) { let n = b2(b, o + 4 + j * 2); match l.iter_mut().find(|x| x.0 == n) { Some(x) => x.1 |= m, None => l.push((n, m)) } } }
        l.sort(); let mut fuel = v.len() * 40 + 2000; for (n, m) in l { let (_, flag, set) = self.look(n); let mut i = 0; while i < v.len() { if fuel == 0 { return; } fuel -= 1; i = if v[i].mask & m != 0 && !self.skip(flag, set, v[i].g) { self.at(n, v, i, 0).map_or(i + 1, |n| n.max(i + 1)) } else { i + 1 }; } }
    }
    fn look(&self, n: usize) -> (usize, usize, usize) { let l = self.t + b2(self.b, self.t + 8); if n >= b2(self.b, l) { return (0, 0, 0); } let o = l + b2(self.b, l + 2 + n * 2); let f = b2(self.b, o + 2); (o, f, if f & 0x10 != 0 { b2(self.b, o + 6 + b2(self.b, o + 4) * 2) } else { 0 }) }
    fn cover(&self, o: usize, g: u16) -> Option<usize> {
        let (b, g, n) = (self.b, g as usize, b2(self.b, o + 2)); if b2(b, o) == 1 { return seek(n, g, |i| b2(b, o + 4 + i * 2)).filter(|&i| b2(b, o + 4 + i * 2) == g); }
        if b2(b, o) != 2 { return None; } let r = |i: usize| o + 4 + i * 6; seek(n, g, |i| b2(b, r(i) + 2)).filter(|&i| b2(b, r(i)) <= g).map(|i| b2(b, r(i) + 4) + g - b2(b, r(i)))
    }
    fn group(&self, o: usize, g: u16) -> usize {
        let (b, g) = (self.b, g as usize); if b2(b, o) == 1 { let s = b2(b, o + 2); return if g >= s && g - s < b2(b, o + 4) { b2(b, o + 6 + (g - s) * 2) } else { 0 }; }
        if b2(b, o) != 2 { return 0; } let r = |i: usize| o + 4 + i * 6; seek(b2(b, o + 2), g, |i| b2(b, r(i) + 2)).filter(|&i| b2(b, r(i)) <= g).map_or(0, |i| b2(b, r(i) + 4))
    }
    /// 1: letra; 2: letras unidas; 3: signo que se pone sobre otra; 4: trozo.
    fn class(&self, g: u16) -> usize { let d = self.f.gdef; if d == 0 || b2(self.b, d + 4) == 0 { 0 } else { self.group(d + b2(self.b, d + 4), g) } }
    fn skip(&self, flag: usize, set: usize, g: u16) -> bool {
        if flag & 0xFF1E == 0 { return false; } let c = self.class(g); if (c == 1 && flag & 2 != 0) || (c == 2 && flag & 4 != 0) || (c == 3 && flag & 8 != 0) { return true; } if c != 3 { return false; } let d = self.f.gdef;
        if flag & 0x10 != 0 { let s = d + b2(self.b, d + 12); return self.cover(s + b4(self.b, s + 4 + set * 4), g).is_none(); } flag >> 8 != 0 && self.group(d + b2(self.b, d + 10), g) != flag >> 8
    }
    /// El signo visible siguiente a `i` (o el anterior).
    fn step(&self, v: &[G], i: usize, fwd: bool, fl: (usize, usize)) -> Option<usize> { let ok = |k: &usize| !self.skip(fl.0, fl.1, v[*k].g); if fwd { (i + 1..v.len()).find(ok) } else { (0..i).rev().find(ok) } }
    /// Aplica la regla `n` en `i`. Devuelve por dónde seguir, si ha hecho algo.
    fn at(&self, n: usize, v: &mut Vec<G>, i: usize, deep: u8) -> Option<usize> {
        let (o, flag, set) = self.look(n); if o == 0 || deep > 8 || v.len() > 20_000 { return None; } let b = self.b; let fl = (flag, set);
        for k in 0..b2(b, o + 4).min(300) { let (mut ty, mut s) = (b2(b, o), o + b2(b, o + 6 + k * 2)); if ty == if self.pos { 9 } else { 7 } { ty = b2(b, s + 2); s += b4(b, s + 4); } let r = if self.pos { match ty { 7 | 8 => self.around(s, ty == 8, v, i, fl, deep), _ => self.place(ty, s, v, i, fl) } } else { match ty { 5 | 6 => self.around(s, ty == 6, v, i, fl, deep), _ => self.swap(ty, s, v, i, fl) } }; if r.is_some() { return r; } } None
    }
    fn swap(&self, ty: usize, s: usize, v: &mut Vec<G>, i: usize, fl: (usize, usize)) -> Option<usize> {
        let b = self.b; let c = self.cover(s + b2(b, s + 2), v[i].g)?; let set = s + b2(b, s + 6 + c * 2);
        match ty {
            1 => { v[i].g = if b2(b, s) == 1 { (v[i].g as i32 + s2(b, s + 4)) as u16 } else { b2(b, s + 6 + c * 2) as u16 }; Some(i + 1) }
            2 => { let n = b2(b, set).min(50); let g = v[i]; v.splice(i..=i, (0..n).map(|k| G { g: b2(b, set + 2 + k * 2) as u16, ..g })); Some(i + n) } 3 => { v[i].g = b2(b, set + 2) as u16; Some(i + 1) }
            4 => (0..b2(b, set).min(1000)).find_map(|k| {
                let l = set + b2(b, set + 2 + k * 2); let n = b2(b, l + 2); if n == 0 || n > 60 { return None; } let mut at = vec![i]; for j in 1..n { let p = self.step(v, *at.last()?, true, fl)?; if v[p].g as usize != b2(b, l + 2 + j * 2) { return None; } at.push(p); }
                v[i].g = b2(b, l) as u16; let id = (i as u16).wrapping_mul(64) | 1; if n > 1 { v[i].lig = id; v[i].comp = n as u16; let (mut part, mut p) = (1, i + 1); while p < v.len() && (p < at[n - 1] || self.class(v[p].g) == 3) { if at.contains(&p) { part += 1; } else { (v[p].lig, v[p].comp) = (id, part); } p += 1; } if v[i].cat == Cat::H { v[i].cat = Cat::C; } }
                if self.class(b2(b, l) as u16) == 3 { v[i].lig = 0; } let m = at[1..].iter().fold(0, |m, &p| m | v[p].mask); v[i].mask |= m & (POST | HALF); for &p in at[1..].iter().rev() { v.remove(p); } Some(i + 1)
            }), _ => None,
        }
    }
    /// Reglas que dependen de lo que haya alrededor.
    fn around(&self, s: usize, chain: bool, v: &mut Vec<G>, i: usize, fl: (usize, usize), deep: u8) -> Option<usize> {
        let b = self.b; let kind = b2(b, s); let c = if kind == 3 { 0 } else { self.cover(s + b2(b, s + 2), v[i].g)? };
        let same = |w: usize, val: usize, g: u16| match kind { 1 => val == g as usize, 2 => val == self.group(s + b2(b, s + 4 + if chain { w * 2 } else { 0 }), g), _ => self.cover(s + val, g).is_some() };   // w: 0 lo de detrás, 1 lo propio, 2 lo de delante
        let rules: Vec<usize> = match kind { 1 | 2 => { let (head, row) = if kind == 1 { (4, c) } else { (if chain { 10 } else { 6 }, self.group(s + b2(b, s + 4 + chain as usize * 2), v[i].g)) }; let set = b2(b, s + head + 2 + row * 2); if set == 0 || row >= b2(b, s + head) { return None; } let set = s + set; (0..b2(b, set).min(500)).map(|k| set + b2(b, set + 2 + k * 2)).collect() } 3 => vec![s + 2], _ => return None };
        'rule: for r in rules {
            let mut p = r; let list = |p: &mut usize, less: usize| { let n = b2(b, *p).saturating_sub(less).min(60); let l: Vec<usize> = (0..n).map(|k| b2(b, *p + 2 + k * 2)).collect(); *p += 2 + n * 2; l }; let full = kind == 3; let less = !full as usize; let (back, input, ahead, recs);
            if chain { back = list(&mut p, 0); input = list(&mut p, less); ahead = list(&mut p, 0); recs = b2(b, p); p += 2; } else { let n = b2(b, p).min(60); recs = b2(b, p + 2); p += 4; input = (0..n.saturating_sub(less)).map(|k| b2(b, p + k * 2)).collect(); p += input.len() * 2; back = vec![]; ahead = vec![]; }
            let mut at = vec![]; if full { let Some(&x) = input.first() else { continue }; if !same(1, x, v[i].g) { continue; } } at.push(i); for &x in &input[full as usize..] { let Some(n) = self.step(v, at[at.len() - 1], true, fl) else { continue 'rule }; if !same(1, x, v[n].g) { continue 'rule; } at.push(n); }
            let mut q = i; for &x in &back { let Some(n) = self.step(v, q, false, fl) else { continue 'rule }; if !same(0, x, v[n].g) { continue 'rule; } q = n; } let mut q = at[at.len() - 1]; for &x in &ahead { let Some(n) = self.step(v, q, true, fl) else { continue 'rule }; if !same(2, x, v[n].g) { continue 'rule; } q = n; }
            for k in 0..recs.min(60) { let (w, l) = (b2(b, p + k * 4), b2(b, p + 2 + k * 4)); let Some(&pos) = at.get(w) else { continue }; if pos >= v.len() { continue; } let was = v.len(); self.at(l, v, pos, deep + 1); let grew = v.len() as isize - was as isize; if grew != 0 { for a in &mut at[w + 1..] { *a = a.saturating_add_signed(grew).max(pos); } } } return Some(at[at.len() - 1] + 1);
        } None
    }
    fn anchor(&self, o: usize) -> (i32, i32) { (s2(self.b, o + 2), s2(self.b, o + 4)) }
    fn nudge(&self, o: usize, fmt: usize, g: &mut G) { let mut p = o; for (k, t) in [&mut g.dx, &mut g.dy, &mut g.adv].into_iter().enumerate() { if fmt >> k & 1 != 0 { *t += s2(self.b, p); p += 2; } } }
    fn place(&self, ty: usize, s: usize, v: &mut Vec<G>, i: usize, fl: (usize, usize)) -> Option<usize> {
        let b = self.b; let c = self.cover(s + b2(b, s + 2), v[i].g)?; let size = |f: usize| (f & 0xFF).count_ones() as usize * 2;
        match ty {
            1 => { let f = b2(b, s + 4); self.nudge(if b2(b, s) == 1 { s + 6 } else { s + 8 + c * size(f) }, f, &mut v[i]); Some(i + 1) }
            2 => {
                let j = self.step(v, i, true, fl)?; let (f1, f2) = (b2(b, s + 4), b2(b, s + 6)); let step = size(f1) + size(f2);
                let o = if b2(b, s) == 1 { let set = s + b2(b, s + 10 + c * 2); let g = v[j].g as usize; let r = |k: usize| set + 2 + k * (2 + step); seek(b2(b, set), g, |k| b2(b, r(k))).filter(|&k| b2(b, r(k)) == g).map(|k| r(k) + 2)? } else { let (x, y) = (self.group(s + b2(b, s + 8), v[i].g), self.group(s + b2(b, s + 10), v[j].g)); if x >= b2(b, s + 12) || y >= b2(b, s + 14) { return None; } s + 16 + (x * b2(b, s + 14) + y) * step };
                self.nudge(o, f1, &mut v[i]); self.nudge(o + size(f1), f2, &mut v[j]); Some(if f2 != 0 { j + 1 } else { j })
            }
            3 => { let j = self.step(v, i, true, fl)?; let d = self.cover(s + b2(b, s + 2), v[j].g)?; let (exit, entry) = (b2(b, s + 8 + c * 4), b2(b, s + 6 + d * 4)); if exit == 0 || entry == 0 { return None; } let (e, n) = (self.anchor(s + exit), self.anchor(s + entry)); let dy = v[i].dy; if fl.0 & 1 == 0 { v[j].dy = dy + e.1 - n.1; } else { let d = n.1 - e.1; for g in &mut v[..=i] { if g.dy != 0 || d != 0 { g.dy += d; } } } Some(j) }
            4..=6 => {
                let j = if ty == 6 { self.step(v, i, false, fl).filter(|&j| self.class(v[j].g) == 3)? } else { (0..i).rev().find(|&j| self.class(v[j].g) != 3)? }; let d = self.cover(s + b2(b, s + 4), v[j].g)?; let n = b2(b, s + 6); let (marks, bases) = (s + b2(b, s + 8), s + b2(b, s + 10)); let (k, m) = (b2(b, marks + 2 + c * 4), marks + b2(b, marks + 4 + c * 4)); if k >= n { return None; }
                let (t, row) = if ty == 5 { let l = bases + b2(b, bases + 2 + d * 2); let q = b2(b, l); if q == 0 { return None; } let part = if v[i].lig == v[j].lig && v[i].lig != 0 { (v[i].comp as usize).clamp(1, q) } else { q }; (l, part - 1) } else { (bases, d) }; let a = b2(b, t + 2 + (row * n + k) * 2); if a == 0 { return None; } let (p, q) = (self.anchor(t + a), self.anchor(m)); v[i].on = Some((j, p.0 - q.0, p.1 - q.1)); Some(i + 1)
            } _ => None,
        }
    }
}

/// Una tabla `morx` hecha a mano: la D pasa a ser una A; la B detrás de una C, una X; y A B y A B C se unen en uno. Lleva además un cambio apagado.
#[cfg(test)] #[test] fn letras_morx() {
    let h = "0002000000000001000000010000014e00000000000000040000001400000004000000020008000100010007000000140000000400000001000800060001000100000072000000010000000100000006000000140000001e000000420000005a0008000200020005000400000000000000000001000000000000000000000001000000000000000000000001000200000000ffffffff00020000ffffffff00000000ffff0000000000040008000200010007000000a40000000200000001000000070000001c000000280000006000000080000000900000009400080001000300040005000600000000000000000001000000000000000000000000000100000000000000000002000000010003000000000000000000000001000000040000000000000002800000000002000000000003a00000020000a000000000003ffffffefffffffc3ffffffeffffffff0000000100040005";
    let b: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap()).collect(); let (a, bb, c, ab, abc, d, x) = (1, 2, 3, 4, 5, 6, 7);
    let see = |b: &[u8], l: &[u16]| { let mut v: Vec<G> = l.iter().map(|&g| G { g, ..Default::default() }).collect(); apple(b, 0, false, &mut v); v.iter().map(|g| g.g).collect::<Vec<_>>() };
    for (l, r) in [(vec![a], vec![a]), (vec![a, bb], vec![ab]), (vec![d, bb, c, a, bb], vec![abc, ab]), (vec![a, c, bb], vec![a, c, x]), (vec![c, a, bb, a], vec![c, ab, a]), (vec![], vec![])] { assert_eq!(see(&b, &l), r, "{l:?}"); }
    // rota por cualquier sitio, ni se cuelga ni se sale
    for i in 0..b.len() { for n in [0, 0x7F, 0xFF] { let mut b = b.clone(); b[i] = n; see(&b, &[a, bb, c, d, 9]); } see(&b[..i], &[a, bb, c]); }
}
