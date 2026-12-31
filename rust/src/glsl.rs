//! Los programas que las webs mandan para dibujar en 3D (GLSL ES 1.00 y 3.00): se leen y se traducen a órdenes sencillas (`lanes.rs`).
//! Las funciones se copian donde se llaman; un vector es una lista de números sueltos, y lo que solo hacen algunos puntos (`if`, bucles) se lleva con máscaras.
use crate::gl::{X_BUFS, X_SLOPE};
use crate::lanes::{self, Arr, Code, Env, O, Op, Tex, W};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

type Er<T> = Result<T, String>;
type Name = Rc<str>;

// ---------- palabras ----------
#[derive(Clone, PartialEq, Debug)] enum T { Id(Name), Int(u32, bool), Flt(f32), Op(&'static str), End }
#[derive(Clone, Debug)] struct Tok { t: T, line: u32 }
const SIGNS: [&str; 46] = ["<<=", ">>=", "++", "--", "<=", ">=", "==", "!=", "&&", "||", "^^", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "(", ")", "{", "}", "[", "]", ".", ",", ";", ":", "?", "+", "-", "*", "/", "%", "<", ">", "=", "!", "&", "|", "^", "~", "#"];
fn at_line<X>(line: u32, m: impl std::fmt::Display) -> Er<X> { Err(format!("ERROR: 0:{line}: {m}")) }
/// Sin comentarios, y con las líneas partidas juntas.
fn clean(s: &str) -> Er<String> {
    let b: Vec<char> = s.replace("\r\n", "\n").replace('\r', "\n").chars().collect(); let mut o = String::with_capacity(b.len()); let mut i = 0; let mut owed = 0;
    while i < b.len() { match (b[i], b.get(i + 1)) {
        ('/', Some('/')) => while i < b.len() && b[i] != '\n' { if b[i] == '\\' && b.get(i + 1) == Some(&'\n') { i += 1; owed += 1; } i += 1; }, ('/', Some('*')) => { i += 2; while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) { if b[i] == '\n' { o.push('\n'); } i += 1; } if i >= b.len() { return at_line(o.matches('\n').count() as u32 + 1, "unterminated comment"); } i += 2; o.push(' '); }
        ('\\', Some('\n')) => { i += 2; owed += 1; } ('\n', _) => { o.push('\n'); while owed > 0 { o.push('\n'); owed -= 1; } i += 1; } (c, _) => { o.push(c); i += 1; }
    } } Ok(o)
}
fn lex(s: &str, line: u32, o: &mut Vec<Tok>) -> Er<()> {
    let b = s.as_bytes(); let mut i = 0;
    while i < b.len() {
        let c = b[i]; if c.is_ascii_whitespace() { i += 1; continue; } let from = i;
        if c.is_ascii_alphabetic() || c == b'_' { while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; } o.push(Tok { t: T::Id(s[from..i].into()), line }); continue; }
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            if c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) { i += 2; let k = i; while i < b.len() && b[i].is_ascii_hexdigit() { i += 1; } let v = u32::from_str_radix(&s[k..i], 16).or_else(|_| at_line(line, "invalid number"))?; let u = matches!(b.get(i), Some(b'u' | b'U')); if u { i += 1; } o.push(Tok { t: T::Int(v, u), line }); continue; }
            let mut real = false; while i < b.len() { match b[i] { b'0'..=b'9' => {} b'.' => real = true, b'e' | b'E' => { real = true; if matches!(b.get(i + 1), Some(b'+' | b'-')) { i += 1; } } _ => break } i += 1; }
            let w = &s[from..i]; if real || matches!(b.get(i), Some(b'f' | b'F')) { if matches!(b.get(i), Some(b'f' | b'F')) { i += 1; } o.push(Tok { t: T::Flt(w.parse().or_else(|_| at_line(line, format!("'{w}' : invalid number")))?), line }); continue; }
            let u = matches!(b.get(i), Some(b'u' | b'U')); if u { i += 1; } let v = if w.len() > 1 && w.starts_with('0') { u64::from_str_radix(w, 8) } else { w.parse::<u64>() }.or_else(|_| at_line(line, "invalid number"))?; o.push(Tok { t: T::Int(v as u32, u), line }); continue;
        }
        let Some(p) = SIGNS.iter().find(|p| s[i..].as_bytes().starts_with(p.as_bytes())) else { return at_line(line, format!("'{}' : syntax error", s[i..].chars().next().unwrap_or(' '))) }; i += p.len(); o.push(Tok { t: T::Op(p), line });
    } Ok(())
}
struct Mac { args: Option<Vec<Name>>, body: Vec<Tok> }
/// Cambia las palabras definidas con `#define` por lo que significan.
fn expand(l: &[Tok], m: &HashMap<Name, Mac>, hide: &mut Vec<Name>, o: &mut Vec<Tok>) -> Er<()> {
    let mut i = 0;
    while i < l.len() {
        let k = &l[i]; i += 1; if o.len() > 1_000_000 { return at_line(k.line, "program too long"); } let T::Id(n) = &k.t else { o.push(k.clone()); continue }; if &**n == "__LINE__" { o.push(Tok { t: T::Int(k.line, false), line: k.line }); continue; }
        let Some(x) = m.get(n).filter(|_| !hide.contains(n)) else { o.push(k.clone()); continue }; let mut body: Vec<Tok> = vec![];
        if let Some(ps) = &x.args {
            if l.get(i).is_none_or(|t| t.t != T::Op("(")) { o.push(k.clone()); continue; } i += 1; let mut args: Vec<Vec<Tok>> = vec![vec![]]; let mut deep = 0;
            loop { let Some(t) = l.get(i) else { return at_line(k.line, format!("'{n}' : unterminated macro call")) }; i += 1; match &t.t { T::Op("(") => deep += 1, T::Op(")") if deep == 0 => break, T::Op(")") => deep -= 1, T::Op(",") if deep == 0 => { args.push(vec![]); continue; } _ => {} } args.last_mut().unwrap().push(t.clone()); }
            if ps.is_empty() && args.len() == 1 && args[0].is_empty() { args.clear(); } if args.len() != ps.len() { return at_line(k.line, format!("'{n}' : wrong number of macro arguments")); } let mut full = vec![]; for a in &args { let mut v = vec![]; expand(a, m, hide, &mut v)?; full.push(v); }
            for t in &x.body { if let T::Id(w) = &t.t { if let Some(p) = ps.iter().position(|p| p == w) { body.extend(full[p].iter().cloned()); continue; } } body.push(t.clone()); }
        } else { body.extend(x.body.iter().cloned()); }
        for t in &mut body { t.line = k.line; } hide.push(n.clone()); let r = expand(&body, m, hide, o); hide.pop(); r?;
    } Ok(())
}
/// La cuenta de un `#if`. Nada: hay un nombre que no se ha definido, o divide por cero.
fn tally(l: &[Tok], i: &mut usize, min: u8, line: u32) -> Er<Option<i64>> {
    let Some(t) = l.get(*i) else { return at_line(line, "#if : syntax error") }; *i += 1;
    let mut v = match &t.t { T::Int(n, _) => Some(*n as i32 as i64), T::Id(_) => None, T::Op("(") => { let v = tally(l, i, 0, line)?; if l.get(*i).is_none_or(|t| t.t != T::Op(")")) { return at_line(line, "#if : missing ')'"); } *i += 1; v } T::Op("!") => tally(l, i, 20, line)?.map(|v| (v == 0) as i64), T::Op("-") => tally(l, i, 20, line)?.map(|v| -v), T::Op("+") => tally(l, i, 20, line)?, T::Op("~") => tally(l, i, 20, line)?.map(|v| !v), _ => return at_line(line, "#if : syntax error") };
    while let Some(Tok { t: T::Op(p), .. }) = l.get(*i) { let k = rank(p); if k == 0 || k <= min || k < 2 { break; } *i += 1; let w = tally(l, i, k, line)?; let f = |b: bool| b as i64; match (*p, v) { ("||", Some(x)) if x != 0 => { v = Some(1); continue; } ("&&", Some(0)) => continue, _ => {} } let (Some(a), Some(w)) = (v, w) else { v = None; continue }; let v_ = a; v = Some(match *p { "||" => f(v_ != 0 || w != 0), "&&" => f(v_ != 0 && w != 0), "|" => v_ | w, "^" => v_ ^ w, "&" => v_ & w, "==" => f(v_ == w), "!=" => f(v_ != w), "<" => f(v_ < w), ">" => f(v_ > w), "<=" => f(v_ <= w), ">=" => f(v_ >= w), "<<" => v_.wrapping_shl(w as u32), ">>" => v_.wrapping_shr(w as u32), "+" => v_.wrapping_add(w), "-" => v_.wrapping_sub(w), "*" => v_.wrapping_mul(w), "/" | "%" if w == 0 => { v = None; continue; } "/" => v_.wrapping_div(w), "%" => v_.wrapping_rem(w), _ => return at_line(line, "#if : syntax error") }); }
    Ok(v)
}
fn rank(p: &str) -> u8 { match p { "||" => 2, "^^" => 3, "&&" => 4, "|" => 5, "^" => 6, "&" => 7, "==" | "!=" => 8, "<" | ">" | "<=" | ">=" => 9, "<<" | ">>" => 10, "+" | "-" => 11, "*" | "/" | "%" => 12, _ => 0 } }
/// Las extensiones que un programa puede pedir, si antes las ha pedido la página: su bit de `gl::EXTS`.
const EXTS: [(&str, u32); 4] = [("GL_OES_standard_derivatives", X_SLOPE), ("GL_EXT_frag_depth", X_FDEPTH), ("GL_EXT_shader_texture_lod", X_LOD), ("GL_EXT_draw_buffers", X_BUFS)];
const X_FDEPTH: u32 = 1 << 15; const X_LOD: u32 = 1 << 16;
/// Cómo leer un programa, además de los bits de lo que ha pedido la página: que el contexto es de la versión 2, y que se le exigen todas las normas de las webs.
pub const TWO: u32 = 1 << 30; pub const FIRM: u32 = 1 << 31;
/// El texto en palabras; si es de la versión 3.00, lo que tiene encendido, y si pide que todo salga igual siempre (`invariant`).
struct Prep { l: Vec<Tok>, es3: bool, on: u32, all: bool }
fn prepare(src: &str, mode: u32) -> Er<Prep> {
    let s = clean(src)?; let mut m: HashMap<Name, Mac> = HashMap::new(); let head = |l: &str| l.trim().strip_prefix('#').is_some_and(|r| r.split_whitespace().take(3).eq(["version", "300", "es"])); let es3 = head(src.lines().next().unwrap_or("")); let long = if es3 || mode & TWO != 0 { 1024 } else { 256 }; let set = |m: &mut HashMap<Name, Mac>, k: &str, v: u32| { m.insert(k.into(), Mac { args: None, body: vec![Tok { t: T::Int(v, false), line: 0 }] }); };
    set(&mut m, "GL_ES", 1); set(&mut m, "__VERSION__", if es3 { 300 } else { 100 }); set(&mut m, "GL_FRAGMENT_PRECISION_HIGH", 1); set(&mut m, "__FILE__", 0); if !es3 { for e in EXTS { if mode & e.1 != 0 { set(&mut m, e.0, 1); } } }
    // de cada `#if`: si esta parte vale, si ya ha valido alguna y si valía lo de fuera
    let mut ifs: Vec<(bool, bool, bool)> = vec![]; let (mut wait, mut out) = (vec![], vec![]); let (mut on_, mut all) = (0, false);
    for (n, l) in s.split('\n').enumerate() {
        let line = n as u32 + 1; let on = ifs.last().is_none_or(|i| i.0); if on && l.len() > long && l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w.len() > long) { return at_line(line, "identifier too long"); }
        let Some(d) = l.trim_start().strip_prefix('#') else { if on { lex(l, line, &mut wait)?; } continue }; let d = d.trim(); let e = d.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(d.len()); let (word, rest) = d.split_at(e);
        let test = |m: &HashMap<Name, Mac>| -> Er<bool> { let mut l = vec![]; lex(rest, line, &mut l)?; let mut v: Vec<Tok> = vec![]; let mut i = 0; while i < l.len() { if l[i].t == T::Id("defined".into()) { let p = l.get(i + 1).is_some_and(|t| t.t == T::Op("(")); let k = i + 1 + p as usize; let Some(T::Id(n)) = l.get(k).map(|t| &t.t) else { return at_line(line, "defined : syntax error") }; v.push(Tok { t: T::Int(m.contains_key(n) as u32, false), line }); i = k + 1 + p as usize; } else { v.push(l[i].clone()); i += 1; } } let mut o = vec![]; expand(&v, m, &mut vec![], &mut o)?; match tally(&o, &mut 0, 0, line)? { Some(v) => Ok(v != 0), None => at_line(line, "#if : undefined identifier or division by zero") } };
        match word {
            "ifdef" | "ifndef" => { let y = m.contains_key(rest.split_whitespace().next().unwrap_or("")) == (word == "ifdef"); ifs.push((on && y, y, on)); } "if" => { let y = on && test(&m)?; ifs.push((y, y, on)); }
            "elif" => { let Some(&(_, had, up)) = ifs.last() else { return at_line(line, "#elif : unexpected") }; let y = up && !had && test(&m)?; *ifs.last_mut().unwrap() = (y, had || y, up); } "else" => { let Some(x) = ifs.last_mut() else { return at_line(line, "#else : unexpected") }; *x = (x.2 && !x.1, true, x.2); } "endif" => { if ifs.pop().is_none() { return at_line(line, "#endif : unexpected"); } }
            _ if !on => {}
            "define" => {
                expand(&wait, &m, &mut vec![], &mut out)?; wait.clear(); let r = rest.trim_start(); let e = r.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(r.len()); let (name, r) = r.split_at(e); if name.is_empty() { return at_line(line, "#define : syntax error"); }
                let (args, r) = if let Some(r) = r.strip_prefix('(') { let Some(e) = r.find(')') else { return at_line(line, "#define : missing ')'") }; (Some(r[..e].split(',').map(|a| a.trim().into()).filter(|a: &Name| !a.is_empty()).collect()), &r[e + 1..]) } else { (None, r) }; let mut body = vec![]; lex(r, line, &mut body)?; m.insert(name.into(), Mac { args, body });
            }
            "undef" => { expand(&wait, &m, &mut vec![], &mut out)?; wait.clear(); m.remove(rest.trim()); } "error" => return at_line(line, format!("#error {}", rest.trim())),
            "extension" => {
                let (n, how) = rest.split_once(':').unwrap_or((rest, "")); let (n, how) = (n.trim(), how.trim()); let bit = if es3 { 0 } else { EXTS.iter().find(|e| e.0 == n && mode & e.1 != 0).map_or(0, |e| e.1) };
                match how { "enable" | "require" if n == "all" => return at_line(line, "'all' : extension cannot have this behavior"), "require" if bit == 0 => return at_line(line, format!("'{n}' : extension is not supported")), "disable" if n == "all" => on_ = 0, "disable" => on_ &= !bit, _ => on_ |= bit }
            }
            "version" => if !(line == 1 && es3 || rest.trim() == "100" && wait.is_empty() && out.is_empty()) { return at_line(line, "#version directive must be 100, or 300 es on the first line of the shader"); },
            "line" => { let (mut l, mut o) = (vec![], vec![]); lex(rest, line, &mut l)?; expand(&l, &m, &mut vec![], &mut o)?; if !(1..=2).contains(&o.len()) || !o.iter().all(|t| matches!(t.t, T::Int(..))) { return at_line(line, "#line : invalid line directive"); } }
            "pragma" => all |= rest.split_whitespace().collect::<String>() == "STDGLinvariant(all)", "" if rest.is_empty() => {} _ => return at_line(line, format!("'{word}' : invalid directive name")),
        }
    }
    if es3 && mode & TWO == 0 { return at_line(1, "#version 300 es is not supported"); } if !ifs.is_empty() { return at_line(s.split('\n').count() as u32, "unterminated #if"); } expand(&wait, &m, &mut vec![], &mut out)?; Ok(Prep { l: out, es3, on: if mode & FIRM == 0 { !0 } else { on_ }, all })
}

// ---------- frases ----------
#[derive(Clone, Copy, PartialEq, Debug)] pub enum B { Void, Bool, Int, Uint, Float, Struct(usize), /** 0 plana, 1 cubo, 2 con fondo, 3 en capas; comparando; de decimales, enteros o enteros sin signo */ Samp(u8, bool, u8) }
/// Un tipo: `c` columnas de `r` números; y, si es una lista, cuántos de cada.
#[derive(Clone, PartialEq, Debug)] pub struct Ty { pub b: B, pub c: u8, pub r: u8, pub dims: Vec<u32> }
#[derive(Clone, Debug)] struct Raw { b: B, c: u8, r: u8, dims: Vec<E>, /** cuánta precisión: 0 no tiene, 1 poca, 2 media, 3 mucha */ p: u8 }
#[derive(Clone, Debug)]
enum E { Lit(B, u32), Var(Name), Call(Name, Vec<E>), Ctor(Raw, Vec<E>), Idx(Box<E>, Box<E>), Dot(Box<E>, Name), Un(&'static str, Box<E>), Post(&'static str, Box<E>), Bin(&'static str, Box<E>, Box<E>), Set(&'static str, Box<E>, Box<E>), If(Box<[E; 3]>), Seq(Box<E>, Box<E>), Len(Box<E>) }
#[derive(Clone, Copy, PartialEq, Debug)] enum Q { No, Const, Uniform, In, Out, InOut }
#[derive(Clone, Debug)] struct Qual { q: Q, flat: bool, loc: i32, row: bool, p: u8, inv: bool }
#[derive(Clone, Debug)] struct Decl { name: Name, ty: Raw, init: Option<E>, q: Qual }
#[derive(Clone, Debug)] enum S { Decl(Vec<Decl>), Ex(E), If(E, Vec<St>, Vec<St>), /** principio, condición, paso, cuerpo, si se mira al final */ For(Vec<St>, Option<E>, Option<E>, Vec<St>, bool), Switch(E, Vec<St>), Case(Option<E>), Ret(Option<E>), Break, Continue, Discard, Block(Vec<St>) }
#[derive(Clone, Debug)] struct St { line: u32, s: S }
struct Fun { name: Name, ret: Raw, ps: Vec<Decl>, body: Vec<St>, /** nombres que cambia */ wr: HashSet<Name>, early: bool, /** es de `LIBRARY` */ lib: bool }
enum Item { Vars(u32, Vec<Decl>), Block(u32, Name, Option<Name>, Vec<Decl>, Vec<E>, bool) }
struct Parser { l: Vec<Tok>, i: usize, frag: bool, es3: bool, /** exige todas las normas */ firm: bool, on: u32, /** la página ha pedido dibujar en varias imágenes */ many: bool, /** las estructuras: cuál es y a qué hondura se ha puesto */ names: HashMap<Name, (usize, u32)>, structs: Vec<(Name, Vec<Decl>)>, items: Vec<Item>, funs: Vec<Rc<Fun>>, deep: u32, /** la precisión de lo que no la dice, según `slot` */ prec: [u8; 26], inner: bool, lib: bool, /** todo tiene que salir igual siempre, o solo esto */ all: bool, inv: HashSet<Name> }
/// De qué clase es la precisión de un tipo.
fn slot(b: B) -> Option<usize> { match b { B::Float => Some(0), B::Int | B::Uint => Some(1), B::Samp(d, s, k) => Some(2 + d as usize + 4 * s as usize + 8 * k as usize), _ => None } }
/// Palabras que nadie puede usar de nombre: las de las dos versiones, y las que solo son de una.
const TAKEN: &str = " const uniform break continue do for while if else in out inout true false lowp mediump highp precision invariant discard return struct flat asm class union enum typedef template this goto switch default inline noinline volatile public static extern external interface long short double half fixed unsigned superp input output hvec2 hvec3 hvec4 dvec2 dvec3 dvec4 fvec2 fvec3 fvec4 sampler1D sampler1DShadow sampler2DRect sampler3DRect sampler2DRectShadow sizeof cast namespace using attribute varying ";
const TAKEN1: &str = " packed sampler3D sampler2DShadow "; const TAKEN3: &str = " layout centroid smooth case ";

fn base(n: &str, es3: bool) -> Option<(B, u8, u8)> {
    if !es3 && !matches!(n, "void" | "bool" | "int" | "float" | "vec2" | "vec3" | "vec4" | "ivec2" | "ivec3" | "ivec4" | "bvec2" | "bvec3" | "bvec4" | "mat2" | "mat3" | "mat4" | "sampler2D" | "samplerCube") { return None; }
    Some(match n {
        "void" => (B::Void, 1, 1), "bool" => (B::Bool, 1, 1), "int" => (B::Int, 1, 1), "uint" => (B::Uint, 1, 1), "float" => (B::Float, 1, 1), "mat2" => (B::Float, 2, 2), "mat3" => (B::Float, 3, 3), "mat4" => (B::Float, 4, 4),
        _ => { if let Some((k, r)) = n.split_once("sampler") { let t = match k { "" => 0, "i" => 1, "u" => 2, _ => return None }; let (r, sh) = r.strip_suffix("Shadow").map_or((r, false), |r| (r, true)); return Some((B::Samp(match r { "2D" => 0, "Cube" => 1, "3D" => 2, "2DArray" => 3, _ => return None }, sh, t), 1, 1)); }
            if let Some(r) = n.strip_prefix("mat") { let b = r.as_bytes(); return (b.len() == 3 && b[1] == b'x' && (b'2'..=b'4').contains(&b[0]) && (b'2'..=b'4').contains(&b[2])).then(|| (B::Float, b[0] - 48, b[2] - 48)); }
            let (k, r) = n.split_once("vec")?; let r: u8 = r.parse().ok().filter(|r| (2..=4).contains(r))?; (match k { "" => B::Float, "i" => B::Int, "u" => B::Uint, "b" => B::Bool, _ => return None }, 1, r) }
    })
}
impl Parser {
    fn peek(&self) -> &T { self.l.get(self.i).map_or(&T::End, |t| &t.t) }
    fn line(&self) -> u32 { self.l.get(self.i).or(self.l.last()).map_or(1, |t| t.line) }
    fn next(&mut self) -> T { let t = self.peek().clone(); self.i += 1; t }
    fn is(&self, p: &str) -> bool { matches!(self.peek(), T::Op(q) if *q == p) }
    fn word(&self, p: &str) -> bool { matches!(self.peek(), T::Id(q) if &**q == p) }
    fn eat(&mut self, p: &str) -> bool { let y = self.is(p); self.i += y as usize; y }
    fn eat_word(&mut self, p: &str) -> bool { let y = self.word(p); self.i += y as usize; y }
    fn bad<X>(&self) -> Er<X> { let w = match self.peek() { T::Id(n) => n.to_string(), T::Op(p) => p.to_string(), T::Int(n, _) => n.to_string(), T::Flt(n) => n.to_string(), T::End => "end of file".into() }; at_line(self.line(), format!("'{w}' : syntax error")) }
    fn want(&mut self, p: &str) -> Er<()> { if self.eat(p) { Ok(()) } else { self.bad() } }
    fn name(&mut self) -> Er<Name> { if let T::Id(n) = self.peek() { let n = n.clone(); self.i += 1; Ok(n) } else { self.bad() } }
    /// El nombre de algo nuevo, que no puede ser uno de los reservados.
    fn fresh(&mut self) -> Er<Name> { let line = self.line(); let n = self.name()?; if self.firm && (n.starts_with("gl_") || n.starts_with("webgl_") || n.starts_with("_webgl_") || base(&n, self.es3).is_some() || { let w = format!(" {n} "); TAKEN.contains(&w) || if self.es3 { TAKEN3 } else { TAKEN1 }.contains(&w) }) { return at_line(line, format!("'{n}' : reserved word or prefix")); } Ok(n) }
    fn known(&self, t: &T) -> Option<(B, u8, u8)> { let T::Id(n) = t else { return None }; self.names.get(n).map(|&(i, _)| (B::Struct(i), 1, 1)).or_else(|| base(n, self.es3)) }
    /// El tipo de algo que se declara, con su precisión.
    fn typed(&mut self, q: &Qual) -> Er<Raw> { let line = self.line(); let mut t = self.ty()?; match slot(t.b) { Some(k) => { t.p = if q.p > 0 { q.p } else { self.prec[k] }; if t.p == 0 { return at_line(line, format!("No precision specified for ({})", if t.b == B::Float { "float" } else { "sampler" })); } } None => if self.firm && q.p > 0 { return at_line(line, "illegal type for precision qualifier"); } } Ok(t) }
    /// Lo que sigue a `precision`.
    fn precision(&mut self) -> Er<()> { let p = match self.next() { T::Id(n) => ["lowp", "mediump", "highp"].iter().position(|p| **p == *n).map_or(0, |i| i as u8 + 1), _ => 0 }; let Some(k) = self.known(self.peek()).filter(|t| p > 0 && (t.1, t.2) == (1, 1) && t.0 != B::Uint).and_then(|t| slot(t.0)) else { return at_line(self.line(), "illegal type for default precision qualifier") }; self.prec[k] = p; self.i += 1; self.want(";") }
    fn dims(&mut self, d: &mut Vec<E>) -> Er<()> { let mut l = vec![]; while self.eat("[") { l.push(if self.is("]") { E::Lit(B::Void, 0) } else { self.expr()? }); self.want("]")?; } l.append(d); *d = l; Ok(()) }
    fn ty(&mut self) -> Er<Raw> {
        if self.word("struct") {
            let line = self.line(); if self.inner && self.firm { return at_line(line, "embedded struct definitions are not allowed"); } self.i += 1; let n: Name = if let T::Id(_) = self.peek() { self.fresh()? } else { "".into() }; self.want("{")?; self.inner = true; let mut l = vec![]; while !self.eat("}") { let q = self.quals()?; let t = self.typed(&q)?; self.vars(&mut l, t, q, false)?; } self.inner = false;
            if self.firm && (l.is_empty() || self.names.get(&n).is_some_and(|x| x.1 == self.deep)) { return at_line(line, format!("'{n}' : empty struct or redefinition")); } let i = self.structs.len(); self.structs.push((n.clone(), l)); if !n.is_empty() { self.names.insert(n, (i, self.deep)); } return Ok(Raw { b: B::Struct(i), c: 1, r: 1, dims: vec![], p: 0 });
        }
        let Some((b, c, r)) = self.known(self.peek()) else { return self.bad() }; self.i += 1; let mut dims = vec![]; if self.is("[") { self.dims(&mut dims)?; } Ok(Raw { b, c, r, dims, p: 0 })
    }
    fn quals(&mut self) -> Er<Qual> {
        let mut q = Qual { q: Q::No, flat: false, loc: -1, row: false, p: 0, inv: false };
        loop { let T::Id(n) = self.peek() else { return Ok(q) }; match &**n {
            "const" => q.q = Q::Const, "uniform" => q.q = Q::Uniform, "attribute" if !self.es3 && !self.frag => q.q = Q::In, "varying" if !self.es3 => q.q = if self.frag { Q::In } else { Q::Out }, "in" => if q.q != Q::Const { q.q = Q::In }, "out" => q.q = Q::Out, "inout" => q.q = Q::InOut, "flat" if self.es3 => q.flat = true, "smooth" | "centroid" if self.es3 => {} "invariant" => q.inv = true, "highp" => q.p = 3, "mediump" => q.p = 2, "lowp" => q.p = 1, "precise" => {}
            "layout" if self.es3 => { self.i += 1; self.want("(")?; while !self.eat(")") { let n = self.name()?; let v = if self.eat("=") { match self.next() { T::Int(v, _) => v as i32, _ => return self.bad() } } else { 0 }; match &*n { "location" => q.loc = v, "row_major" => q.row = true, "packed" | "shared" if self.firm => return at_line(self.line(), format!("'{n}' : only std140 layout is allowed in WebGL")), "std140" | "column_major" | "packed" | "shared" => {} _ => if self.firm { return at_line(self.line(), format!("'{n}' : invalid layout qualifier")); } } self.eat(","); } continue; } _ => return Ok(q),
        } self.i += 1; }
    }
    fn vars(&mut self, l: &mut Vec<Decl>, ty: Raw, q: Qual, init: bool) -> Er<()> { if init { self.eat(","); } loop { let name = self.fresh()?; let mut t = ty.clone(); if self.is("[") { self.dims(&mut t.dims)?; } let v = if init && self.eat("=") { Some(self.assign()?) } else { None }; l.push(Decl { name, ty: t, init: v, q: q.clone() }); if !self.eat(",") { break; } } self.want(";") }
    fn program(&mut self) -> Er<()> {
        while *self.peek() != T::End {
            let line = self.line(); if self.eat(";") { continue; } if self.eat_word("precision") { self.precision()?; continue; } let side = if self.frag && !self.es3 { Q::In } else { Q::Out };
            if self.word("invariant") { // lo que tiene que salir igual siempre: algo que ya está puesto
                let k = self.i; self.i += 1; if matches!(self.peek(), T::Id(n) if base(n, self.es3).is_none() && !["varying", "in", "out", "centroid", "flat", "smooth", "highp", "mediump", "lowp"].contains(&&**n)) {
                    loop { let n = self.name()?; let ok = match &*n { "gl_Position" | "gl_PointSize" => !self.frag, "gl_FragCoord" | "gl_PointCoord" | "gl_FragColor" | "gl_FragData" => self.frag && !self.es3, _ => self.items.iter().any(|i| matches!(i, Item::Vars(_, l) if l.iter().any(|d| d.name == n && d.q.q == side))) }; if !ok && self.firm { return at_line(line, format!("'{n}' : cannot be invariant")); } self.inv.insert(n); if !self.eat(",") { break; } } self.want(";")?; continue;
                } self.i = k;
            }
            if self.firm && !self.es3 && (self.word("in") || self.word("out") || self.word("inout")) { return self.bad(); } let q = self.quals()?; if self.eat(";") { continue; }
            if q.q == Q::Uniform && matches!(self.peek(), T::Id(_)) && self.l.get(self.i + 1).is_some_and(|t| t.t == T::Op("{")) { let n = self.name()?; self.i += 1; let mut l = vec![]; while !self.eat("}") { let mut k = self.quals()?; k.row |= q.row; let t = self.typed(&k)?; self.vars(&mut l, t, k, false)?; } let mut dims = vec![]; let inst = if let T::Id(_) = self.peek() { let i = self.name()?; self.dims(&mut dims)?; Some(i) } else { None }; self.want(";")?; self.items.push(Item::Block(line, n, inst, l, dims, q.row)); continue; }
            let ty = self.typed(&q)?; if self.eat(";") { continue; }
            if matches!(self.peek(), T::Id(_)) && self.l.get(self.i + 1).is_some_and(|t| t.t == T::Op("(")) {
                let name = self.fresh()?; self.i += 1; let mut ps: Vec<Decl> = vec![]; if self.word("void") && self.l.get(self.i + 1).is_some_and(|t| t.t == T::Op(")")) { self.i += 1; }
                while !self.eat(")") { let q = self.quals()?; if self.word("struct") { return self.bad(); } let mut t = self.typed(&q)?; let n = if let T::Id(_) = self.peek() { self.fresh()? } else { "".into() }; if self.is("[") { self.dims(&mut t.dims)?; } ps.push(Decl { name: n, ty: t, init: None, q }); if !self.is(")") { self.want(",")?; } }
                if self.eat(";") { continue; } self.want("{")?; let body = self.block()?; let mut wr = HashSet::new(); self.funs.push(Rc::new(Fun { lib: self.lib, name, ret: ty, ps, early: early(&body), wr: { for s in &body { self.wrote(s, &mut wr); } wr }, body })); continue;
            }
            let mut l = vec![]; let (b, io, inv, start) = (ty.b, q.q, q.inv, io_start(self.frag, q.q)); self.vars(&mut l, ty, q, true)?;
            if self.firm && matches!(io, Q::In | Q::Out) && (matches!(b, B::Bool | B::Samp(..)) || !self.es3 && b != B::Float || start && (matches!(b, B::Struct(_)) || l.iter().any(|d| !d.ty.dims.is_empty()))) { return at_line(line, format!("'{}' : illegal type for an input or output", l[0].name)); }
            if inv || self.all && !self.es3 && !self.frag && io == Q::Out { if io != side && self.firm { return at_line(line, "'invariant' : cannot be applied here"); } self.inv.extend(l.iter().map(|d| d.name.clone())); } self.items.push(Item::Vars(line, l));
        } Ok(())
    }
    fn block(&mut self) -> Er<Vec<St>> { let (names, prec) = (self.names.clone(), self.prec); let mut l = vec![]; while !self.eat("}") { if *self.peek() == T::End { return self.bad(); } l.push(self.stat()?); } (self.names, self.prec) = (names, prec); Ok(l) }
    fn body(&mut self) -> Er<Vec<St>> { if self.eat("{") { self.block() } else { Ok(vec![self.stat()?]) } }
    fn stat(&mut self) -> Er<St> { self.deep += 1; if self.deep > 200 { return at_line(self.line(), "too complex"); } let r = self.stat_in(); self.deep -= 1; r }
    fn stat_in(&mut self) -> Er<St> {
        let line = self.line(); let st = |s| Ok(St { line, s }); if self.eat("{") { return st(S::Block(self.block()?)); } if self.eat(";") { return st(S::Block(vec![])); } let w: Name = if let T::Id(n) = self.peek() { n.clone() } else { "".into() };
        match &*w {
            "if" => { self.i += 1; self.want("(")?; let c = self.expr()?; self.want(")")?; let a = self.body()?; let b = if self.eat_word("else") { self.body()? } else { vec![] }; return st(S::If(c, a, b)); }
            "for" => { self.i += 1; self.want("(")?; let a = if self.eat(";") { vec![] } else { vec![self.stat()?] }; let c = if self.is(";") { None } else { Some(self.cond()?) }; self.want(";")?; let n = if self.is(")") { None } else { Some(self.expr()?) }; self.want(")")?; let b = self.body()?; return st(S::For(a, c, n, b, false)); }
            "while" => { self.i += 1; self.want("(")?; let c = self.cond()?; self.want(")")?; let b = self.body()?; return st(S::For(vec![], Some(c), None, b, false)); } "do" => { self.i += 1; let b = self.body()?; if !self.eat_word("while") { return self.bad(); } self.want("(")?; let c = self.expr()?; self.want(")")?; self.want(";")?; return st(S::For(vec![], Some(c), None, b, true)); }
            "switch" if self.es3 => { self.i += 1; self.want("(")?; let c = self.expr()?; self.want(")")?; self.want("{")?; let b = self.block()?; return st(S::Switch(c, b)); } "case" if self.es3 => { self.i += 1; let e = self.expr()?; self.want(":")?; return st(S::Case(Some(e))); } "default" if self.es3 => { self.i += 1; self.want(":")?; return st(S::Case(None)); }
            "return" => { self.i += 1; let e = if self.is(";") { None } else { Some(self.expr()?) }; self.want(";")?; return st(S::Ret(e)); } "break" => { self.i += 1; self.want(";")?; return st(S::Break); } "continue" => { self.i += 1; self.want(";")?; return st(S::Continue); } "discard" => { self.i += 1; self.want(";")?; return st(S::Discard); }
            "precision" => { self.i += 1; self.precision()?; return st(S::Block(vec![])); } _ => {}
        }
        // Es una declaración si empieza por un tipo y no lo que sigue no es una llamada.
        let decl = matches!(&*w, "const" | "highp" | "mediump" | "lowp" | "struct" | "invariant") || (self.known(self.peek()).is_some() && { let mut k = self.i + 1; while self.l.get(k).is_some_and(|t| t.t == T::Op("[")) { while self.l.get(k).is_some_and(|t| t.t != T::Op("]")) { k += 1; } k += 1; } matches!(self.l.get(k).map(|t| &t.t), Some(T::Id(_) | T::Op(";" | ","))) });
        if decl { let q = self.quals()?; let t = self.typed(&q)?; if self.eat(";") { return st(S::Block(vec![])); } let mut l = vec![]; self.vars(&mut l, t, q, true)?; return st(S::Decl(l)); } let e = self.expr()?; self.want(";")?; st(S::Ex(e))
    }
    /// La condición de un bucle, que puede declarar una variable.
    fn cond(&mut self) -> Er<E> { self.expr() }
    fn expr(&mut self) -> Er<E> { let mut e = self.assign()?; while self.eat(",") { let r = self.assign()?; e = E::Seq(Box::new(e), Box::new(r)); } Ok(e) }
    fn assign(&mut self) -> Er<E> {
        self.deep += 1; if self.deep > 200 { return at_line(self.line(), "expression too complex"); } let l = self.binary(0)?; let r = if self.eat("?") { let a = self.expr()?; self.want(":")?; let b = self.assign()?; E::If(Box::new([l, a, b])) } else if let T::Op(p @ ("=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=")) = *self.peek() { self.i += 1; let r = self.assign()?; E::Set(p, Box::new(l), Box::new(r)) } else { l }; self.deep -= 1; Ok(r)
    }
    fn binary(&mut self, min: u8) -> Er<E> { let mut l = self.unary()?; while let T::Op(p) = *self.peek() { let k = rank(p); if k == 0 || k <= min { break; } self.i += 1; let r = self.binary(k)?; l = E::Bin(p, Box::new(l), Box::new(r)); } Ok(l) }
    fn unary(&mut self) -> Er<E> { if let T::Op(p @ ("-" | "+" | "!" | "~" | "++" | "--")) = *self.peek() { self.i += 1; self.deep += 1; if self.deep > 200 { return self.bad(); } let e = self.unary()?; self.deep -= 1; return Ok(E::Un(p, Box::new(e))); } self.post() }
    fn args(&mut self) -> Er<Vec<E>> { let mut l = vec![]; if self.word("void") { self.i += 1; } while !self.eat(")") { l.push(self.assign()?); if !self.is(")") { self.want(",")?; } } Ok(l) }
    fn post(&mut self) -> Er<E> {
        let mut e = match self.peek().clone() {
            T::Int(v, u) => { self.i += 1; E::Lit(if u { B::Uint } else { B::Int }, v) } T::Flt(v) => { self.i += 1; E::Lit(B::Float, v.to_bits()) } T::Op("(") => { self.i += 1; let e = self.expr()?; self.want(")")?; e }
            T::Id(n) if &*n == "true" || &*n == "false" => { self.i += 1; E::Lit(B::Bool, if &*n == "true" { !0 } else { 0 }) } t @ T::Id(_) if self.known(&t).is_some() => { let r = self.ty()?; self.want("(")?; let a = self.args()?; E::Ctor(r, a) }
            T::Id(n) => { self.i += 1; if self.eat("(") { let a = self.args()?; E::Call(n, a) } else { E::Var(n) } } _ => return self.bad(),
        };
        loop { if self.eat("[") { let i = self.expr()?; self.want("]")?; e = E::Idx(Box::new(e), Box::new(i)); } else if self.eat(".") { let n = self.name()?; if &*n == "length" && self.eat("(") { self.want(")")?; e = E::Len(Box::new(e)); } else { e = E::Dot(Box::new(e), n); } } else if let T::Op(p @ ("++" | "--")) = *self.peek() { self.i += 1; e = E::Post(p, Box::new(e)); } else { return Ok(e); } }
    }
    /// Los nombres que cambia una frase.
    fn wrote(&self, s: &St, o: &mut HashSet<Name>) {
        let mut all = |l: &[&Vec<St>]| for v in l { for s in *v { self.wrote(s, o); } };
        match &s.s { S::If(e, a, b) => { all(&[a, b]); self.wrote_e(e, o); } S::For(a, c, n, b, _) => { all(&[a, b]); for e in [c, n].into_iter().flatten() { self.wrote_e(e, o); } } S::Switch(e, b) => { all(&[b]); self.wrote_e(e, o); } S::Block(b) => all(&[b]), S::Ex(e) | S::Ret(Some(e)) => self.wrote_e(e, o), S::Decl(l) => for d in l { if let Some(e) = &d.init { self.wrote_e(e, o); } }, _ => {} }
    }
    fn wrote_e(&self, e: &E, o: &mut HashSet<Name>) {
        fn root(e: &E, o: &mut HashSet<Name>) { match e { E::Var(n) => { o.insert(n.clone()); } E::Idx(a, _) | E::Dot(a, _) => root(a, o), _ => {} } }
        match e { E::Set(_, a, b) => { root(a, o); self.wrote_e(a, o); self.wrote_e(b, o); } E::Post(_, a) | E::Un("++" | "--", a) => { root(a, o); self.wrote_e(a, o); } E::Un(_, a) | E::Dot(a, _) | E::Len(a) => self.wrote_e(a, o), E::Bin(_, a, b) | E::Seq(a, b) | E::Idx(a, b) => { self.wrote_e(a, o); self.wrote_e(b, o); } E::If(l) => for e in l.iter() { self.wrote_e(e, o); }, E::Ctor(_, l) => for e in l { self.wrote_e(e, o); },
            E::Call(n, l) => for (i, e) in l.iter().enumerate() { if (&**n == "modf" && i == 1) || self.funs.iter().any(|f| f.name == *n && f.ps.get(i).is_some_and(|p| matches!(p.q.q, Q::Out | Q::InOut))) { root(e, o); } self.wrote_e(e, o); }, _ => {} }
    }
}
/// Pasa por una cuenta y por todas las que tiene dentro; `f` dice si hay que mirar dentro.
fn walk(e: &E, f: &mut dyn FnMut(&E) -> bool) { if !f(e) { return; } match e { E::Call(_, l) | E::Ctor(_, l) => for e in l { walk(e, f); }, E::If(l) => for e in l.iter() { walk(e, f); }, E::Un(_, a) | E::Dot(a, _) | E::Len(a) | E::Post(_, a) => walk(a, f), E::Bin(_, a, b) | E::Seq(a, b) | E::Idx(a, b) | E::Set(_, a, b) => { walk(a, f); walk(b, f); } E::Lit(..) | E::Var(_) => {} } }
/// Es de lo que le llega a cada vértice.
fn io_start(frag: bool, q: Q) -> bool { !frag && q == Q::In }
/// ¿Caben en `max` filas de cuatro números, colocados como manda la norma? De cada uno: columnas, números por columna y cuántos.
pub fn packs(max: usize, l: impl Iterator<Item = (u8, u8, u32)>) -> bool {
    let mut v: Vec<(u8, usize)> = l.map(|(c, r, n)| { let n = n.max(1) as usize; if (c, r) == (2, 2) { (4, n * 2) } else { (r, c as usize * n) } }).collect(); v.sort_by(|a, b| b.cmp(a)); let mut rows = vec![0u8; max]; let (mut top, mut low) = (0, max); let mut left = 0;
    for (w, n) in v { if w > 2 { if top + n > max { return false; } rows[top..top + n].fill(if w == 4 { 15 } else { 7 }); top += n; left = top; } else if w == 2 { if left + n <= max { for r in &mut rows[left..left + n] { *r |= 3; } left += n; } else if low >= top + n { for r in &mut rows[low - n..low] { *r |= 12; } low -= n; } else { return false; } } else {
        let mut best: Option<(usize, usize, u8)> = None; for c in 0..4 { let mut from = 0; for i in 0..=max { if i == max || rows[i] >> c & 1 != 0 { if i - from >= n && best.is_none_or(|b| i - from < b.0) { best = Some((i - from, from, c)); } from = i + 1; } } } let Some((_, at, c)) = best else { return false }; for r in &mut rows[at..at + n] { *r |= 1 << c; }
    } } true
}
/// Sale antes del final: algún `return` que no es la última frase.
fn early(l: &[St]) -> bool { fn any(s: &St) -> bool { match &s.s { S::Ret(_) => true, S::If(_, a, b) => a.iter().chain(b).any(any), S::For(_, _, _, b, _) | S::Switch(_, b) | S::Block(b) => b.iter().any(any), _ => false } } let n = l.len(); l.iter().enumerate().any(|(i, s)| any(s) && !(i + 1 == n && matches!(s.s, S::Ret(_)))) }

// ---------- traducción ----------
#[derive(Clone, Copy, PartialEq, Debug)] enum C { R(u32), /** lo manda la página */ U(u32), K(u32) }
#[derive(Clone, Debug)] struct Val { ty: Ty, c: Vec<C> }
#[derive(Clone)] struct Var { ty: Ty, c: Vec<C>, sid: u32, rw: bool, /** se ve desde fuera: quien ya no está no la cambia */ out: bool, /** 1 es `const`, 2 cuenta las vueltas de un bucle, 3 entra o sale del programa */ k: u8 }
/// Un sitio donde se puede escribir: uno fijo, o uno de varios según un índice.
struct Place { ty: Ty, opts: Vec<Vec<C>>, idx: Option<C>, sid: u32, rw: bool, out: bool }
#[derive(Clone, Copy, PartialEq)] enum F { Fun, If, Body, Loop, Switch }
#[derive(Clone, Copy)] struct Frame { m: Option<u32>, k: F, sid: u32 }
struct Call { at: usize, regs: Vec<C>, ty: Ty, val: Option<Val>, early: bool }
/// Lo que entra o sale de un programa. `loc`: el sitio que pide, o -1.
#[derive(Clone, Debug)] pub struct Io { pub name: String, pub ty: Ty, pub flat: bool, pub loc: i32, pub regs: Vec<u32>, /** el tipo por escrito: el de una estructura no se puede comparar entre dos programas */ pub sig: String }
/// Algo que manda la página: dónde empieza entre todos los números, cuántos hay si es una lista (0: no lo es) y, si va en un bloque, cuál y en qué byte.
#[derive(Clone, Debug, PartialEq)] pub struct Uniform { pub name: String, pub b: B, pub c: u8, pub r: u8, pub n: u32, pub off: u32, pub block: i32, pub byte: u32, pub step: u32, pub col: u32, pub row: bool }
#[derive(Clone, Debug, PartialEq)] pub struct Block { pub name: String, pub size: u32 }
impl Uniform { pub fn len(&self) -> u32 { self.c as u32 * self.r as u32 } }
#[derive(Clone, Debug, Default)]
pub struct Shader { pub es3: bool, /** lo que el propio programa ha encendido con `#extension` */ pub on: u32, pub code: Code, pub unis: Vec<Uniform>, pub nuni: u32, pub blocks: Vec<Block>, pub ins: Vec<Io>, pub outs: Vec<Io>, /** los que pone el sistema, por nombre */ pub sys: HashMap<&'static str, Vec<u32>>, /** quita puntos con `discard` */ pub kills: bool, /** el texto del que sale y cómo se ha leído */ pub src: std::sync::Arc<str>, pub mode: u32, /** lo que manda la página, por escrito y con su precisión: tiene que ser igual en las dos mitades */ pub sigs: Vec<(String, String)>, pub inv: HashSet<String> }

const NONE: u32 = u32::MAX;
struct Cg { p: Parser, es3: bool, fields: Vec<Option<Rc<Vec<(Name, Ty)>>>>, ops: Vec<Op>, n: u32, ks: HashMap<u32, u32>, us: HashMap<u32, u32>, soft: HashSet<u32>, texs: Vec<Tex>, tabs: Vec<Box<[u32]>>, arrs: Vec<Arr>, scopes: Vec<HashMap<Name, Var>>, frames: Vec<Frame>, sid: u32, labels: u32, calls: Vec<Call>, line: u32, out: Shader, kills: bool, alive: u32, wr: Rc<Fun>, folds: Vec<lanes::L>, /** lo trabajado hasta ahora: funciones dentro de funciones crecen sin fin en poco texto */ work: usize }
fn num(b: B, r: u8) -> Ty { Ty { b, c: 1, r, dims: vec![] } }
fn fk(v: f32) -> C { C::K(v.to_bits()) }

impl Cg {
    fn bad<X>(&self, m: impl std::fmt::Display) -> Er<X> { at_line(self.line, m) }
    // ---------- tipos ----------
    /// Qué partes de un valor llevan decimales, en orden.
    fn floats(&mut self, t: &Ty, o: &mut Vec<bool>) -> Er<()> { let n = t.dims.iter().product::<u32>(); if let B::Struct(i) = t.b { let l = self.fields(i)?; for _ in 0..n { for (_, t) in l.iter() { self.floats(t, o)?; } } } else { o.extend(vec![t.b == B::Float; n as usize * t.c as usize * t.r as usize]); } Ok(()) }
    fn ty(&mut self, r: &Raw) -> Er<Ty> { let mut dims = vec![]; for d in &r.dims { if let E::Lit(B::Void, _) = d { dims.push(0); continue; } if self.p.firm && !self.konst(d, false) { return self.bad("array size must be a constant integer expression"); } let v = self.expr(d)?; let C::K(n) = v.c[0] else { return self.bad("array size must be a constant integer expression") }; if v.ty.dims.len() + v.c.len() != 1 || !matches!(v.ty.b, B::Int | B::Uint) || n as i32 <= 0 || n > 1 << 16 { return self.bad("array size must be a positive integer"); } dims.push(n); } if let B::Struct(i) = r.b { self.fields(i)?; } let t = Ty { b: r.b, c: r.c, r: r.r, dims }; if self.size(&t) > 1 << 18 { return self.bad("array too large"); } Ok(t) }
    fn fields(&mut self, i: usize) -> Er<Rc<Vec<(Name, Ty)>>> { if let Some(Some(f)) = self.fields.get(i) { return Ok(f.clone()); } let l = self.p.structs[i].1.clone(); let mut o = vec![]; for d in &l { o.push((d.name.clone(), self.ty(&d.ty)?)); } if self.fields.len() <= i { self.fields.resize(i + 1, None); } let r = Rc::new(o); self.fields[i] = Some(r.clone()); if self.p.firm && self.nest(i) > 4 { return self.bad("struct nesting exceeds the maximum of 4"); } Ok(r) }
    /// Cuántas estructuras hay una dentro de otra.
    fn nest(&self, i: usize) -> usize { 1 + self.fields.get(i).and_then(|f| f.as_ref()).map_or(0, |f| f.iter().map(|f| if let B::Struct(k) = f.1.b { self.nest(k) } else { 0 }).max().unwrap_or(0)) }
    /// Es, o tiene dentro, una textura; o con `list`, una lista.
    fn holds(&self, t: &Ty, list: bool) -> bool { list && !t.dims.is_empty() || match t.b { B::Samp(..) => true, B::Struct(i) => self.fields.get(i).and_then(|f| f.as_ref()).is_some_and(|f| f.iter().any(|f| self.holds(&f.1, list))), _ => false } }
    /// Un tipo por escrito, con la precisión si se da.
    fn sig(&self, t: &Ty, p: Option<u8>) -> String { let s = if let B::Struct(i) = t.b { let (n, l) = &self.p.structs[i]; let f = self.fields.get(i).and_then(|f| f.as_ref()); format!("{n}{{{}}}", f.iter().flat_map(|f| f.iter()).zip(l).map(|(f, d)| self.sig(&f.1, p.map(|_| d.ty.p)) + " " + &f.0 + ";").collect::<String>()) } else { format!("{p:?}{:?}{}{}", t.b, t.c, t.r) }; format!("{s}{:?}", t.dims) }
    /// Lo que hay puesto con ese nombre, si no es del sistema.
    fn seen(&self, n: &str) -> Option<&Var> { self.scopes.iter().rev().find_map(|s| s.get(n)) }
    /// Pone algo nuevo donde estamos.
    fn hold(&mut self, n: &Name, v: Var) -> Er<()> { if self.scopes.last_mut().unwrap().insert(n.clone(), v).is_some() && self.p.firm && !n.is_empty() { return self.bad(format!("'{n}' : redefinition")); } Ok(()) }
    /// ¿Se sabe ya cuánto vale al leer el programa? Con `turn` valen también las cuentas de los bucles.
    fn konst(&self, e: &E, turn: bool) -> bool {
        let mut ok = true; walk(e, &mut |e| { match e {
            E::Var(n) => ok &= self.seen(n).map_or(n.starts_with("gl_Max") || n.starts_with("gl_Min"), |v| v.k == 1 || turn && v.k == 2), E::Call(n, _) if !turn => ok &= !self.asks(n), E::Set(..) | E::Post(..) | E::Un("++" | "--", _) => ok = false, E::Seq(..) => ok &= turn || !self.es3, E::Len(_) => return false, _ => {} } ok }); ok
    }
    /// Una función del programa, o que mira texturas o a los puntos de al lado.
    fn asks(&self, n: &str) -> bool { n.starts_with("texture") || n.starts_with("texel") || n.starts_with("shadow") || matches!(n, "dFdx" | "dFdy" | "fwidth") || self.p.funs.iter().any(|f| &*f.name == n && !f.lib) }
    /// ¿Es un bucle de los que admite la versión 1.00? `for (int i = 0; i < 9; i++)`, con números que se sepan ya. Da el nombre de lo que cuenta.
    fn tame(&self, a: &[St], c: &Option<E>, n: &Option<E>) -> Option<Name> {
        let ([St { s: S::Decl(d), .. }], Some(E::Bin("<" | ">" | "<=" | ">=" | "==" | "!=", x, y)), Some(n)) = (a, c, n) else { return None }; let ([Decl { name, init: Some(v), ty, .. }], E::Var(x)) = (&d[..], &**x) else { return None }; let me = |e: &E| matches!(e, E::Var(n) if n == name);
        (x == name && ty.dims.is_empty() && matches!(ty.b, B::Int | B::Float) && (ty.c, ty.r) == (1, 1) && self.konst(v, false) && self.konst(y, false) && match n { E::Un("++" | "--", e) | E::Post(_, e) => me(e), E::Set("+=" | "-=", e, k) => me(e) && self.konst(k, false), _ => false }).then(|| name.clone())
    }
    fn one(&self, t: &Ty) -> usize { match t.b { B::Struct(i) => self.fields.get(i).and_then(|f| f.as_ref()).map_or(0, |f| f.iter().map(|f| self.size(&f.1)).fold(0usize, |a, b| a.saturating_add(b))), B::Void => 0, _ => t.c as usize * t.r as usize } }
    fn size(&self, t: &Ty) -> usize { t.dims.iter().fold(self.one(t), |a, &d| a.saturating_mul(d as usize)) }
    // ---------- órdenes ----------
    fn reg(&mut self) -> u32 { self.n += 1; self.n - 1 }
    fn r(&mut self, c: C) -> u32 { match c { C::R(r) => r, C::K(v) => { if let Some(&r) = self.ks.get(&v) { return r; } let r = self.reg(); self.ks.insert(v, r); r } C::U(u) => { if let Some(&r) = self.us.get(&u) { return r; } let r = self.reg(); self.us.insert(u, r); r } } }
    fn push(&mut self, o: O, d: u32, a: u32, b: u32, c: u32, x: u32) { self.ops.push(Op { o, d, a, b, c, x }); }
    fn e(&mut self, o: O, l: &[C]) -> C {
        // cuentas que se saben ya
        if o.pure() && !matches!(o, O::Dx | O::Dy) && l.iter().all(|c| matches!(c, C::K(_))) { let mut f = std::mem::take(&mut self.folds); f.resize(4, [0; W]); for (i, c) in l.iter().enumerate() { if let C::K(v) = c { f[i + 1] = [*v; W]; } } let c = Code::default(); lanes::run(&c, &[Op { o, d: 0, a: 1, b: 2, c: 3, x: 0 }], &mut f, &Env { uni: &[], units: &[], until: Instant::now() }); let v = f[0][0]; self.folds = f; return C::K(v); }
        const ONE: C = C::K(0x3F80_0000); const NIL: C = C::K(0); match (o, l) { (O::Mul, [a, ONE]) | (O::Mul, [ONE, a]) | (O::Add, [a, NIL]) | (O::Add, [NIL, a]) | (O::Sub, [a, NIL]) | (O::Div, [a, ONE]) | (O::IAdd, [a, NIL]) | (O::IAdd, [NIL, a]) | (O::And, [a, C::K(NONE)]) | (O::And, [C::K(NONE), a]) | (O::Or, [a, NIL]) | (O::Or, [NIL, a]) => return *a, (O::Mad, [a, b, NIL]) => return self.e(O::Mul, &[*a, *b]), (O::Mad, [a, ONE, b]) | (O::Mad, [ONE, a, b]) => return self.e(O::Add, &[*a, *b]), (O::Sel, [C::K(NONE), a, _]) | (O::Sel, [NIL, _, a]) => return *a, (O::Div, [a, C::K(k)]) => { let k = 1. / f32::from_bits(*k); if k.is_normal() { return self.e(O::Mul, &[*a, fk(k)]); } } _ => {} }
        let mut g = [NONE; 3]; for (g, &c) in g.iter_mut().zip(l) { *g = self.r(c); } let d = self.reg(); self.push(o, d, g[0], g[1], g[2], 0); C::R(d)
    }
    fn mask(&self) -> Option<u32> { self.frames.last().and_then(|f| f.m) }
    fn sid(&mut self) -> u32 { self.sid += 1; self.sid }
    /// Lo que está en una variable, copiado, para que no cambie si ella cambia.
    fn fix(&mut self, v: &mut [C]) { for c in v { if let C::R(r) = *c { if self.soft.contains(&r) { let d = self.reg(); self.push(O::Mov, d, r, NONE, NONE, 0); *c = C::R(d); } } } }
    fn put(&mut self, to: &[C], from: &[C], sid: u32, out: bool) -> Er<()> {
        let mut f = from.to_vec(); if f.iter().zip(to).enumerate().any(|(i, (a, b))| a != b && to[..i].contains(a)) { self.fix(&mut f); } let m = self.mask().filter(|_| out || self.frames.last().is_some_and(|f| f.sid != sid));
        for (&t, &c) in to.iter().zip(&f) { let C::R(d) = t else { return self.bad("l-value required") }; if t == c { continue; } let s = self.r(c); match m { Some(m) => self.push(O::MovM, d, m, s, NONE, 0), None => self.push(O::Mov, d, s, NONE, NONE, 0) } } if self.ops.len() > 150_000 { return self.bad("program too complex"); } Ok(())
    }
    /// Una variable nueva que puede cambiar.
    fn fresh(&mut self, ty: Ty, out: bool, zero: bool) -> Var { let n = self.size(&ty); let mut c = Vec::with_capacity(n); let z = if zero { self.r(C::K(0)) } else { 0 }; for _ in 0..n { let r = self.reg(); self.soft.insert(r); if zero { self.push(O::Mov, r, z, NONE, NONE, 0); } c.push(C::R(r)); } Var { ty, c, sid: self.frames.last().map_or(0, |f| f.sid), rw: true, out, k: 0 } }
    fn copy_mask(&mut self, m: Option<u32>) -> u32 { let s = match m { Some(m) => m, None => self.r(C::K(!0)) }; let d = self.reg(); self.soft.insert(d); self.push(O::Mov, d, s, NONE, NONE, 0); d }
    fn label(&mut self) -> u32 { self.labels += 1; self.labels - 1 }
    fn here(&mut self, l: u32) { self.push(O::Label, NONE, NONE, NONE, NONE, l); }
    /// Los que estaban siguiendo dejan de seguir en este marco y en los de dentro.
    fn stop(&mut self, down: usize, all: bool) { let Some(m) = self.mask() else { return }; let t = self.copy_mask(Some(m)); let mut l: Vec<u32> = self.frames[down..].iter().filter_map(|f| f.m).collect(); l.sort(); l.dedup(); if all { l.push(self.alive); } for m in l { self.push(O::Drop, m, t, NONE, NONE, 0); } }

    // ---------- sitios ----------
    fn find(&mut self, n: &Name) -> Er<Var> { if let Some(v) = self.scopes.iter().rev().find_map(|s| s.get(n)) { return Ok(v.clone()); } self.system(n) }
    /// Las variables que pone el sistema se crean al usarlas.
    fn system(&mut self, n: &Name) -> Er<Var> {
        if self.p.firm && let Some(k) = match &**n { "gl_FragColor" => Some("data"), "gl_FragData" => Some("color"), _ => None } && self.out.sys.contains_key(k) { return self.bad("cannot use both gl_FragData and gl_FragColor"); } let es3 = self.es3;
        let (key, ty, out): (&'static str, Ty, bool) = match (&**n, self.p.frag) {
            ("gl_Position", false) => ("pos", num(B::Float, 4), true), ("gl_PointSize", false) => ("size", num(B::Float, 1), true), ("gl_VertexID", false) if es3 => ("vid", num(B::Int, 1), false), ("gl_InstanceID", false) if es3 => ("iid", num(B::Int, 1), false),
            ("gl_FragCoord", true) => ("coord", num(B::Float, 4), false), ("gl_FrontFacing", true) => ("front", num(B::Bool, 1), false), ("gl_PointCoord", true) => ("dot", num(B::Float, 2), false), ("gl_FragDepth", true) if es3 => ("depth", num(B::Float, 1), true), ("gl_FragDepthEXT", true) if !es3 && self.p.on & X_FDEPTH != 0 => ("depth", num(B::Float, 1), true),
            ("gl_FragColor", true) if !es3 => ("color", num(B::Float, 4), true), ("gl_FragData", true) if !es3 => ("data", Ty { b: B::Float, c: 1, r: 4, dims: vec![if self.p.on & X_BUFS != 0 { 4 } else { 1 }] }, true),
            _ => { let k = match &**n { "gl_MaxVertexAttribs" => 16, "gl_MaxVertexUniformVectors" => 1024, "gl_MaxVaryingVectors" if !es3 => 30, "gl_MaxVertexTextureImageUnits" | "gl_MaxTextureImageUnits" => 16, "gl_MaxCombinedTextureImageUnits" => 32, "gl_MaxFragmentUniformVectors" => 1024, "gl_MaxDrawBuffers" => if es3 || self.p.many { 4 } else { 1 }, "gl_MaxVertexOutputVectors" if es3 => 31, "gl_MaxFragmentInputVectors" if es3 => 31, "gl_MinProgramTexelOffset" if es3 => -8i32 as u32, "gl_MaxProgramTexelOffset" if es3 => 7, _ => return self.bad(format!("'{n}' : undeclared identifier")) }; return Ok(Var { ty: num(B::Int, 1), c: vec![C::K(k)], sid: 0, rw: false, out: false, k: 1 }); }
        };
        let mut v = self.fresh(ty, out, false); if out { let z = self.r(C::K(0)); let mut l = vec![]; for c in &v.c { if let C::R(r) = c { l.push(Op { o: O::Mov, d: *r, a: z, b: NONE, c: NONE, x: 0 }); } } self.ops.splice(0..0, l); } else { for c in &v.c { if let C::R(r) = c { self.soft.remove(r); } } }
        (v.sid, v.rw, v.k) = (0, out, 3); self.out.sys.insert(key, v.c.iter().map(|c| if let C::R(r) = c { *r } else { NONE }).collect()); self.scopes[0].insert(n.clone(), v.clone()); Ok(v)
    }
    fn place(&mut self, e: &E) -> Er<Place> {
        match e {
            E::Var(n) => { let v = self.find(n)?; Ok(Place { ty: v.ty, opts: vec![v.c], idx: None, sid: v.sid, rw: v.rw, out: v.out }) }
            E::Dot(b, n) => { let mut p = self.place(b)?; let (t, pick): (Ty, Vec<usize>) = self.dot(&p.ty, n)?; for o in &mut p.opts { *o = pick.iter().map(|&i| o[i]).collect(); } p.ty = t; Ok(p) }
            E::Idx(b, i) => {
                let mut p = self.place(b)?; let mut t = p.ty.clone(); let n = if !t.dims.is_empty() { t.dims.remove(0) as usize } else if t.c > 1 { let n = t.c as usize; t.c = 1; n } else if t.r > 1 { let n = t.r as usize; t.r = 1; n } else { return self.bad("'[]' : left of '[' is not of type array, matrix, or vector") }; let s = self.size(&t);
                if self.p.firm && !(if self.es3 { !matches!(t.b, B::Samp(..)) || self.konst(i, false) } else { self.konst(i, true) || !self.p.frag && p.opts.iter().flatten().all(|c| matches!(c, C::U(_))) }) { return self.bad("'[]' : Index expression must be constant"); }
                let mut i = self.expr(i)?; if i.c.len() != 1 || !matches!(i.ty.b, B::Int | B::Uint) { return self.bad("'[]' : integer expression required"); } p.ty = t;
                if let C::K(k) = i.c[0] { let k = k as usize; if k >= n { return self.bad(format!("'[]' : index out of range '{k}'")); } for o in &mut p.opts { *o = o[k * s..(k + 1) * s].to_vec(); } return Ok(p); }
                self.fix(&mut i.c); let i = self.e(O::UMin, &[i.c[0], C::K(n as u32 - 1)]); p.idx = Some(match p.idx { None => i, Some(j) => { let j = self.e(O::IMul, &[j, C::K(n as u32)]); self.e(O::IAdd, &[j, i]) } }); if p.opts.len() * n > 1 << 16 { return self.bad("array too large"); } p.opts = p.opts.iter().flat_map(|o| (0..n).map(move |k| o[k * s..(k + 1) * s].to_vec())).collect(); Ok(p)
            }
            _ => { let v = self.expr(e)?; Ok(Place { ty: v.ty, opts: vec![v.c], idx: None, sid: 0, rw: false, out: false }) }
        }
    }
    /// Un campo de una estructura, o unas letras de un vector.
    fn dot(&mut self, t: &Ty, n: &str) -> Er<(Ty, Vec<usize>)> {
        if t.dims.is_empty() { if let B::Struct(i) = t.b { let mut at = 0; for (k, f) in self.fields(i)?.iter() { let s = self.size(f); if **k == *n { return Ok((f.clone(), (at..at + s).collect())); } at += s; } return self.bad(format!("'{n}' : no such field in structure")); }
            if t.c == 1 && t.r > 1 && (1..=4).contains(&n.len()) { for set in ["xyzw", "rgba", "stpq"] { let l: Option<Vec<usize>> = n.chars().map(|c| set.find(c).filter(|&i| i < t.r as usize)).collect(); if let Some(l) = l { return Ok((num(t.b, l.len() as u8), l)); } } } }
        self.bad(format!("'{n}' : illegal vector field selection"))
    }
    fn load(&mut self, p: Place) -> Val { let c = match p.idx { None => p.opts.into_iter().next().unwrap_or_default(), Some(i) => (0..p.opts[0].len()).map(|j| { let l: Vec<C> = p.opts.iter().map(|o| o[j]).collect(); self.among(&l, i) }).collect() }; Val { ty: p.ty, c } }
    /// El que diga el índice.
    fn among(&mut self, l: &[C], i: C) -> C {
        if l.iter().all(|c| *c == l[0]) { return l[0]; } if let (C::U(a), C::U(b)) = (l[0], l[1]) { let s = b.wrapping_sub(a); if l.iter().enumerate().all(|(k, c)| *c == C::U(a.wrapping_add(s.wrapping_mul(k as u32)))) { let x = self.arrs.len() as u32; self.arrs.push(Arr { base: a, step: s, len: l.len() as u32 }); let i = self.r(i); let d = self.reg(); self.push(O::UIdx, d, i, NONE, NONE, x); return C::R(d); } }
        if l.len() <= 4 { let mut v = l[0]; for (k, &c) in l.iter().enumerate().skip(1) { let m = self.e(O::IEq, &[i, C::K(k as u32)]); v = self.e(O::Sel, &[m, c, v]); } return v; }
        let t: Box<[u32]> = l.iter().map(|&c| self.r(c)).collect(); let x = self.tabs.len() as u32; self.work += t.len(); self.tabs.push(t); let i = self.r(i); let d = self.reg(); self.push(O::Idx, d, i, NONE, NONE, x); C::R(d)
    }
    fn store(&mut self, p: &Place, v: &[C]) -> Er<()> {
        if !p.rw { return self.bad("l-value required (can't modify a constant, uniform or input)"); } let Some(i) = p.idx else { let o = p.opts[0].clone(); for (k, c) in o.iter().enumerate() { if o[..k].contains(c) { return self.bad("l-value of swizzle cannot have duplicate components"); } } return self.put(&o, v, p.sid, p.out) };
        let mut v = v.to_vec(); self.fix(&mut v); let m = self.mask().map_or(C::K(!0), C::R);
        if p.opts.len() <= 4 { for (k, o) in p.opts.iter().enumerate() { let w = self.e(O::IEq, &[i, C::K(k as u32)]); let w = self.e(O::And, &[w, m]); let w = self.r(w); for (t, &c) in o.iter().zip(&v) { let C::R(d) = *t else { return self.bad("l-value required") }; let s = self.r(c); self.push(O::MovM, d, w, s, NONE, 0); } } return Ok(()); }
        let (i, m) = (self.r(i), self.r(m)); for (j, &c) in v.iter().enumerate() { let mut t = vec![]; for o in &p.opts { let C::R(r) = o[j] else { return self.bad("l-value required") }; t.push(r); } let x = self.tabs.len() as u32; self.work += t.len(); self.tabs.push(t.into()); let s = self.r(c); self.push(O::IdxSt, NONE, i, m, s, x); } Ok(())
    }

    // ---------- cuentas ----------
    fn effects(&self, e: &E) -> bool { let mut s = HashSet::new(); self.p.wrote_e(e, &mut s); !s.is_empty() || { let mut y = false; walk(e, &mut |e| { y |= matches!(e, E::Call(n, _) if self.p.funs.iter().any(|f| f.name == *n)); !y }); y } }
    fn exprs(&mut self, l: &[E]) -> Er<Vec<Val>> { let mut o: Vec<Val> = vec![]; for (i, e) in l.iter().enumerate() { let mut v = self.expr(e)?; if l[i + 1..].iter().any(|e| self.effects(e)) { self.fix(&mut v.c); } o.push(v); } Ok(o) }
    fn expr(&mut self, e: &E) -> Er<Val> { let v = self.expr_in(e)?; self.toil(1 + v.c.len())?; Ok(v) }
    fn toil(&mut self, n: usize) -> Er<()> { self.work += n; if self.work > 4_000_000 || self.ops.len() > 150_000 || self.n > 400_000 { return self.bad("program too complex"); } Ok(()) }
    fn expr_in(&mut self, e: &E) -> Er<Val> {
        match e {
            E::Lit(b, v) => Ok(Val { ty: num(*b, 1), c: vec![C::K(*v)] }), E::Var(_) | E::Dot(..) | E::Idx(..) => { let p = self.place(e)?; Ok(self.load(p)) }
            E::Len(a) => { let p = self.place(a)?; match p.ty.dims.first() { Some(&n) => Ok(Val { ty: num(B::Int, 1), c: vec![C::K(n)] }), None => self.bad("'length' : not an array") } }
            E::Seq(a, b) => { let v = self.expr(a)?; let w = self.expr(b)?; if self.p.firm && self.es3 && [&v.ty, &w.ty].iter().any(|t| t.b == B::Void || self.holds(t, true)) { return self.bad("',' : sequence operator is not allowed for void, arrays, or structs containing arrays"); } Ok(w) }
            E::Ctor(t, l) => { let v = self.exprs(l)?; let mut t = self.ty(t)?; if t.dims.first() == Some(&0) { t.dims[0] = v.len() as u32; } self.build(t, v) }
            E::Un(p @ ("++" | "--"), a) | E::Post(p, a) => { let q = self.place(a)?; let (sid, rw, out, idx, opts, ty) = (q.sid, q.rw, q.out, q.idx, q.opts.clone(), q.ty.clone()); let mut v = self.load(q); self.fix(&mut v.c); let one = Val { ty: num(ty.b, 1), c: vec![if ty.b == B::Float { fk(1.) } else { C::K(1) }] }; let n = self.bin(if *p == "++" { "+" } else { "-" }, v.clone(), one)?; self.store(&Place { ty, opts, idx, sid, rw, out }, &n.c)?; Ok(if matches!(e, E::Post(..)) { v } else { n }) }
            E::Un(p, a) => { let v = self.expr(a)?; let o = match (*p, v.ty.b) { ("+", B::Float | B::Int | B::Uint) => return Ok(v), ("-", B::Float) => O::Neg, ("-", B::Int | B::Uint) => O::INeg, ("!", B::Bool) if v.c.len() == 1 => O::Not, ("~", B::Int | B::Uint) => O::Not, _ => return self.bad(format!("'{p}' : wrong operand type")) }; Ok(self.map(o, &v)) }
            E::Bin(p @ ("&&" | "||"), a, b) => {
                let mut v = self.expr(a)?; if let (C::K(k), true) = (v.c[0], v.ty == num(B::Bool, 1)) { if (k != 0) == (*p == "||") { return Ok(v); } return self.expr(b); } let w = if self.effects(b) { self.fix(&mut v.c); let c = if *p == "&&" { v.c[0] } else { self.e(O::Not, &v.c) }; let mut t = Val { ty: num(B::Bool, 1), c: v.c.clone() }; let r = self.branch(c, true, |s| { t = s.expr(b)?; s.fix(&mut t.c); Ok(()) }); r?; t } else { self.expr(b)? };
                if v.ty != num(B::Bool, 1) || w.ty != v.ty { return self.bad(format!("'{p}' : boolean expression expected")); } Ok(Val { ty: v.ty, c: vec![self.e(if *p == "&&" { O::And } else { O::Or }, &[v.c[0], w.c[0]])] })
            }
            E::Bin(p, a, b) => {
                // Una suma de miles de términos es un árbol igual de hondo: se baja sin llamarse a sí misma, que no hay pila para tanto.
                let (mut l, mut a) = (vec![(p, b)], a); while let E::Bin(q, x, y) = &**a { if matches!(*q, "&&" | "||") { break; } l.push((q, y)); a = x; }
                let mut v = self.expr(a)?; for (p, b) in l.into_iter().rev() { if self.effects(b) { self.fix(&mut v.c); } let w = self.expr(b)?; v = self.bin(p, v, w)?; } Ok(v)
            }
            E::Set(p, a, b) => {
                let mut v = self.expr(b)?; let q = self.place(a)?; let (sid, rw, out, idx, opts, ty) = (q.sid, q.rw, q.out, q.idx, q.opts.clone(), q.ty.clone()); if p.len() > 1 { let old = self.load(q); v = self.bin(&p[..p.len() - 1], old, v)?; }
                if self.p.firm && self.holds(&ty, !self.es3) { return self.bad(format!("'{p}' : cannot assign arrays or samplers")); } if v.ty != ty { return self.bad(format!("'{p}' : cannot convert from '{}' to '{}'", self.show(&v.ty), self.show(&ty))); } self.store(&Place { ty, opts, idx, sid, rw, out }, &v.c)?; Ok(v)
            }
            E::If(l) => {
                let c = self.expr(&l[0])?; if c.ty != num(B::Bool, 1) { return self.bad("'?:' : boolean expression expected"); } let heavy = |s: &Cg, t: &Ty| s.p.firm && (t.b == B::Void || s.holds(t, true)); let no = "'?:' : ternary operator is not allowed for void, arrays, or structs containing arrays";
                if let C::K(k) = c.c[0] { let (a, b) = if k != 0 { (&l[1], &l[2]) } else { (&l[2], &l[1]) }; let v = self.expr(a)?; if heavy(self, &v.ty) { return self.bad(no); } if self.p.firm && !self.effects(b) && self.expr(b)?.ty != v.ty { return self.bad("'?:' : different types"); } return Ok(v); } let mut c = c.c; self.fix(&mut c); let c = c[0];
                if self.effects(&l[1]) || self.effects(&l[2]) { let mut t: Option<Var> = None; for (k, e) in [&l[1], &l[2]].into_iter().enumerate() { let m = if k == 0 { c } else { self.e(O::Not, &[c]) }; self.branch(m, true, |s| { let v = s.expr(e)?; if t.is_none() { t = Some(s.fresh(v.ty.clone(), true, false)); } let w = t.clone().unwrap(); if w.ty != v.ty { return s.bad("'?:' : different types"); } s.put(&w.c, &v.c, 0, true) })?; } let t = t.unwrap(); if heavy(self, &t.ty) { return self.bad(no); } return Ok(Val { ty: t.ty, c: t.c }); }
                let (a, b) = (self.expr(&l[1])?, self.expr(&l[2])?); if a.ty != b.ty { return self.bad("'?:' : different types"); } if heavy(self, &a.ty) { return self.bad(no); } let v = a.c.iter().zip(&b.c).map(|(&x, &y)| if x == y { x } else { self.e(O::Sel, &[c, x, y]) }).collect(); Ok(Val { ty: a.ty, c: v })
            }
            E::Call(n, l) => self.call(n, l),
        }
    }
    fn show(&self, t: &Ty) -> String { let b = match t.b { B::Void => "void".into(), B::Struct(i) => self.p.structs[i].0.to_string(), B::Samp(..) => "sampler".into(), b if t.c > 1 => { let _ = b; if t.c == t.r { format!("mat{}", t.c) } else { format!("mat{}x{}", t.c, t.r) } } b => { let (one, many) = match b { B::Bool => ("bool", "bvec"), B::Int => ("int", "ivec"), B::Uint => ("uint", "uvec"), _ => ("float", "vec") }; if t.r == 1 { one.into() } else { format!("{many}{}", t.r) } } }; t.dims.iter().fold(b, |s, d| format!("{s}[{d}]")) }
    fn map(&mut self, o: O, v: &Val) -> Val { Val { ty: v.ty.clone(), c: v.c.iter().map(|&c| self.e(o, &[c])).collect() } }
    /// De dos en dos; un número suelto vale para todos.
    fn zip(&mut self, o: O, a: &Val, b: &Val) -> Val { let n = a.c.len().max(b.c.len()); let g = |v: &Val, i: usize| if v.c.len() == 1 { v.c[0] } else { v.c[i] }; let c = (0..n).map(|i| self.e(o, &[g(a, i), g(b, i)])).collect(); Val { ty: if a.c.len() >= b.c.len() { a.ty.clone() } else { b.ty.clone() }, c } }
    fn dotp(&mut self, a: &[C], b: &[C]) -> C { let mut s = self.e(O::Mul, &[a[0], b[0]]); for i in 1..a.len() { s = self.e(O::Mad, &[a[i], b[i], s]); } s }
    fn bin(&mut self, p: &str, a: Val, b: Val) -> Er<Val> {
        let (x, y) = (&a.ty, &b.ty); let wrong = |s: &Cg| s.bad(format!("'{p}' : wrong operand types - no operation '{p}' exists that takes a left-hand operand of type '{}' and a right operand of type '{}'", s.show(&a.ty), s.show(&b.ty)));
        if matches!(p, "==" | "!=") { if x != y || self.p.firm && self.holds(x, !self.es3) { return wrong(self); } let mut fl = vec![]; self.floats(x, &mut fl)?; let mut r = C::K(!0); for ((&i, &j), &f) in a.c.iter().zip(&b.c).zip(&fl) { let o = if f { O::Eq } else { O::IEq }; let e = self.e(o, &[i, j]); r = self.e(O::And, &[r, e]); } if p == "!=" { r = self.e(O::Not, &[r]); } return Ok(Val { ty: num(B::Bool, 1), c: vec![r] }); }
        if !x.dims.is_empty() || !y.dims.is_empty() { return wrong(self); } if p == "^^" { if *x != num(B::Bool, 1) || x != y { return wrong(self); } return Ok(Val { ty: x.clone(), c: vec![self.e(O::Xor, &[a.c[0], b.c[0]])] }); } let (one, two) = (a.c.len() == 1, b.c.len() == 1);
        if matches!(p, "<<" | ">>") { if !matches!(x.b, B::Int | B::Uint) || !matches!(y.b, B::Int | B::Uint) || !(two || x.r == y.r) { return wrong(self); } return Ok(self.zip(if p == "<<" { O::Shl } else if x.b == B::Int { O::Shr } else { O::UShr }, &a, &b)); }
        if x.b != y.b || !matches!(x.b, B::Float | B::Int | B::Uint) { return wrong(self); } let (fl, sg) = (x.b == B::Float, x.b == B::Int);
        if matches!(p, "<" | ">" | "<=" | ">=") { if !one || !two { return wrong(self); } let (i, j) = if p.starts_with('>') { (b.c[0], a.c[0]) } else { (a.c[0], b.c[0]) }; let o = match (p.len() == 2, fl, sg) { (false, true, _) => O::Lt, (true, true, _) => O::Le, (false, _, true) => O::ILt, (true, _, true) => O::ILe, (false, ..) => O::ULt, _ => O::ULe }; return Ok(Val { ty: num(B::Bool, 1), c: vec![self.e(o, &[i, j])] }); }
        if p == "*" && fl && (x.c > 1 || y.c > 1) && !one && !two {
            let (xc, xr, yc, yr) = (x.c as usize, x.r as usize, y.c as usize, y.r as usize); let mut o = vec![];
            if x.c == 1 { if xr != yr { return wrong(self); } for k in 0..yc { o.push(self.dotp(&a.c, &b.c[k * yr..][..yr])); } return Ok(Val { ty: num(B::Float, yc as u8), c: o }); } if xc != yr { return wrong(self); }
            for k in 0..yc { for r in 0..xr { let l: Vec<C> = (0..xc).map(|c| a.c[c * xr + r]).collect(); o.push(self.dotp(&l, &b.c[k * yr..][..yr])); } } return Ok(Val { ty: Ty { b: B::Float, c: yc as u8, r: xr as u8, dims: vec![] }, c: o });
        }
        if !one && !two && (x.c, x.r) != (y.c, y.r) { return wrong(self); } let o = match (p, fl, sg) { ("+", true, _) => O::Add, ("-", true, _) => O::Sub, ("*", true, _) => O::Mul, ("/", true, _) => O::Div, (_, true, _) => return wrong(self), ("+", ..) => O::IAdd, ("-", ..) => O::ISub, ("*", ..) => O::IMul, ("/", _, true) => O::IDiv, ("/", ..) => O::UDiv, ("%", _, true) => O::IRem, ("%", ..) => O::URem, ("&", ..) => O::And, ("|", ..) => O::Or, ("^", ..) => O::Xor, _ => return wrong(self) }; Ok(self.zip(o, &a, &b))
    }
    fn conv(&mut self, c: C, from: B, to: B) -> C { let o = match (from, to) { (B::Float, B::Int) => O::FtoI, (B::Float, B::Uint) => O::FtoU, (B::Float, B::Bool) => O::FtoB, (B::Int, B::Float) => O::ItoF, (B::Uint, B::Float) => O::UtoF, (B::Int | B::Uint, B::Bool) => O::ItoB, (B::Bool, B::Float) => O::BtoF, (B::Bool, B::Int | B::Uint) => O::BtoI, _ => return c }; self.e(o, &[c]) }
    /// `vec3(…)`, `mat4(…)`, una estructura o una lista.
    fn build(&mut self, t: Ty, l: Vec<Val>) -> Er<Val> {
        let wrong = |s: &Cg| s.bad(format!("'constructor' : wrong arguments for '{}'", s.show(&t)));
        if !t.dims.is_empty() { let mut e = t.clone(); let n = e.dims.remove(0) as usize; if l.len() != n || l.iter().any(|v| v.ty != e) { return wrong(self); } return Ok(Val { ty: t, c: l.into_iter().flat_map(|v| v.c).collect() }); } if let B::Struct(i) = t.b { let f = self.fields(i)?; if f.len() != l.len() || f.iter().zip(&l).any(|(f, v)| f.1 != v.ty) { return wrong(self); } return Ok(Val { ty: t, c: l.into_iter().flat_map(|v| v.c).collect() }); }
        if l.is_empty() || matches!(t.b, B::Void | B::Samp(..)) || t.c > 1 && l.len() > 1 && l.iter().any(|v| v.ty.c > 1) || l.iter().any(|v| !v.ty.dims.is_empty() || !matches!(v.ty.b, B::Float | B::Int | B::Uint | B::Bool)) { return wrong(self); } let n = t.c as usize * t.r as usize;
        if l.len() == 1 && l[0].c.len() == 1 { let v = self.conv(l[0].c[0], l[0].ty.b, t.b); let r = t.r as usize; let c = if t.c > 1 { (0..n).map(|i| if i / r == i % r { v } else { fk(0.) }).collect() } else { vec![v; n] }; return Ok(Val { ty: t, c }); }
        if t.c > 1 && l.len() == 1 && l[0].ty.c > 1 { let (mc, mr) = (l[0].ty.c as usize, l[0].ty.r as usize); let r = t.r as usize; let c = (0..n).map(|i| { let (x, y) = (i / r, i % r); if x < mc && y < mr { l[0].c[x * mr + y] } else if x == y { fk(1.) } else { fk(0.) } }).collect(); return Ok(Val { ty: t, c }); }
        let mut o = vec![]; for v in &l { if o.len() >= n { return wrong(self); } for &c in &v.c { if o.len() < n { o.push(self.conv(c, v.ty.b, t.b)); } } } if o.len() < n { return wrong(self); } Ok(Val { ty: t, c: o })
    }

    // ---------- llamadas ----------
    fn call(&mut self, n: &Name, l: &[E]) -> Er<Val> {
        let mut had = self.p.funs.iter().any(|f| f.name == *n); if !had { if let Some(s) = LIBRARY.iter().find(|s| s.0.split(' ').any(|w| w == &**n)) { let mut t = vec![]; lex(s.1, self.line, &mut t)?; let (l, i) = (std::mem::replace(&mut self.p.l, t), std::mem::take(&mut self.p.i)); let (prec, firm) = (self.p.prec, self.p.firm); (self.p.prec, self.p.firm, self.p.lib) = ([3; 26], false, true); let r = self.p.program(); (self.p.prec, self.p.firm, self.p.lib) = (prec, firm, false); self.p.l = l; self.p.i = i; r?; had = true; } }
        let mut vals = vec![]; let mut places: Vec<Option<Place>> = vec![]; let cand: Vec<Rc<Fun>> = self.p.funs.iter().filter(|f| f.name == *n && f.ps.len() == l.len()).cloned().collect();
        for (i, e) in l.iter().enumerate() { if cand.iter().any(|f| matches!(f.ps[i].q.q, Q::Out | Q::InOut)) || (&**n == "modf" && i == 1) { let p = self.place(e)?; let c = Place { ty: p.ty.clone(), opts: p.opts.clone(), idx: p.idx, sid: p.sid, rw: p.rw, out: p.out }; let v = self.load(p); vals.push(v); places.push(Some(c)); } else { let mut v = self.expr(e)?; if l[i + 1..].iter().any(|e| self.effects(e)) { self.fix(&mut v.c); } vals.push(v); places.push(None); } }
        let mut hit = None; for f in &cand { let mut ok = true; for (p, v) in f.ps.iter().zip(&vals) { ok &= self.ty(&p.ty)? == v.ty; } if ok { hit = Some(f.clone()); break; } }
        let Some(f) = hit else { if had && !BUILTIN.contains(&&**n) { return self.bad(format!("'{n}' : no matching overloaded function found")); }
            if self.p.firm && n.ends_with("Offset") { let k = if n.contains("Grad") { 4 } else if n.contains("Lod") || n.contains("Fetch") { 3 } else { 2 }; if !l.get(k).is_some_and(|e| self.konst(e, false)) { return self.bad(format!("'{n}' : Texture offset must be a constant expression")); } } return self.builtin(n, vals, places) };
        if self.calls.len() > 60 { return self.bad(format!("'{n}' : recursive function call")); } let ret = self.ty(&f.ret)?; let was = self.scopes.split_off(1); self.scopes.push(HashMap::new()); let m = self.mask(); let m = if f.early { Some(self.copy_mask(m)) } else { m }; let sid = self.sid(); self.frames.push(Frame { m, k: F::Fun, sid }); let wr = std::mem::replace(&mut self.wr, f.clone());
        let mut outs = vec![]; for (p, v) in f.ps.iter().zip(vals) { let out = matches!(p.q.q, Q::Out | Q::InOut); let var = if out || f.wr.contains(&p.name) { let w = self.fresh(v.ty.clone(), false, p.q.q == Q::Out); if p.q.q != Q::Out { for (d, &s) in w.c.iter().zip(&v.c) { let C::R(d) = *d else { continue }; let s = self.r(s); self.push(O::Mov, d, s, NONE, NONE, 0); } } w } else { let mut c = v.c; self.fix(&mut c); Var { ty: v.ty, c, sid, rw: false, out: false, k: 0 } }; if out { outs.push((outs.len(), Val { ty: var.ty.clone(), c: var.c.clone() })); } self.scopes[1].insert(p.name.clone(), var); }
        let regs = if f.early && ret.b != B::Void { self.fresh(ret.clone(), true, true).c } else { vec![] }; self.calls.push(Call { at: self.frames.len() - 1, regs, ty: ret.clone(), val: None, early: f.early }); let line = self.line; self.stats(&f.body)?; self.line = line;
        let c = self.calls.pop().unwrap(); self.frames.pop(); self.scopes.truncate(1); self.scopes.extend(was); self.wr = wr; let mut ps = places.into_iter().zip(&f.ps).filter(|(_, p)| matches!(p.q.q, Q::Out | Q::InOut)); for (_, v) in outs { if let Some((Some(p), _)) = ps.next() { self.store(&p, &v.c)?; } }
        if ret.b == B::Void { return Ok(Val { ty: ret, c: vec![] }); } if f.early { let mut c = c.regs; self.fix(&mut c); return Ok(Val { ty: ret, c }); } match c.val { Some(v) => Ok(v), None => { let n = self.size(&ret); Ok(Val { ty: ret, c: vec![C::K(0); n] }) } }
    }
    fn builtin(&mut self, n: &str, a: Vec<Val>, places: Vec<Option<Place>>) -> Er<Val> {
        let none = |s: &Cg| s.bad(format!("'{n}' : no matching overloaded function found")); if a.is_empty() || matches!(n, "dFdx" | "dFdy" | "fwidth") && !(self.p.frag && (self.es3 || self.p.on & X_SLOPE != 0)) { return none(self); } if let B::Samp(dim, shadow, k) = a[0].ty.b { return self.texture(n, dim, shadow, k, &a); }
        let fl = a[0].ty.b == B::Float; let sg = a[0].ty.b == B::Int; let ints = matches!(a[0].ty.b, B::Int | B::Uint); let last = a.last().unwrap(); let boo = |c: Vec<C>| Val { ty: num(B::Bool, c.len() as u8), c }; let bool_ = |c: C| Val { ty: num(B::Bool, 1), c: vec![c] }; let num1 = |c: C| Val { ty: num(B::Float, 1), c: vec![c] };
        if a.iter().any(|v| !v.ty.dims.is_empty() || matches!(v.ty.b, B::Struct(_) | B::Void | B::Samp(..))) { return none(self); } let len = a.iter().map(|v| v.c.len()).max().unwrap_or(1); if a.iter().any(|v| v.c.len() != 1 && v.c.len() != len) && !matches!(n, "outerProduct") { return none(self); } if a.iter().any(|v| v.ty.b != a[0].ty.b) && !matches!(n, "mix") { return none(self); }
        if fl && a.len() == 1 { let o = match n { "sin" => Some(O::Sin), "cos" => Some(O::Cos), "asin" => Some(O::Asin), "atan" => Some(O::Atan), "exp2" => Some(O::Exp2), "log2" => Some(O::Log2), "sqrt" => Some(O::Sqrt), "inversesqrt" => Some(O::Isqrt), "abs" => Some(O::Abs), "sign" => Some(O::Sign), "floor" => Some(O::Floor), "trunc" => Some(O::Trunc), "round" | "roundEven" => Some(O::Round), "ceil" => Some(O::Ceil), "fract" => Some(O::Fract), "dFdx" => Some(O::Dx), "dFdy" => Some(O::Dy), _ => None }; if let Some(o) = o { return Ok(self.map(o, &a[0])); } }
        Ok(match (n, a.len()) {
            ("radians", 1) if fl => { let k = num1(fk(std::f32::consts::PI / 180.)); self.zip(O::Mul, &a[0], &k) } ("degrees", 1) if fl => { let k = num1(fk(180. / std::f32::consts::PI)); self.zip(O::Mul, &a[0], &k) } ("tan", 1) if fl => { let (s, c) = (self.map(O::Sin, &a[0]), self.map(O::Cos, &a[0])); self.zip(O::Div, &s, &c) } ("acos", 1) if fl => { let s = self.map(O::Asin, &a[0]); let k = num1(fk(std::f32::consts::FRAC_PI_2)); let v = self.zip(O::Sub, &k, &s); Val { ty: a[0].ty.clone(), c: v.c } }
            ("exp", 1) if fl => { let k = num1(fk(std::f32::consts::LOG2_E)); let v = self.zip(O::Mul, &a[0], &k); self.map(O::Exp2, &v) } ("log", 1) if fl => { let v = self.map(O::Log2, &a[0]); let k = num1(fk(std::f32::consts::LN_2)); self.zip(O::Mul, &v, &k) } ("fwidth", 1) if fl => { let (x, y) = (self.map(O::Dx, &a[0]), self.map(O::Dy, &a[0])); let (x, y) = (self.map(O::Abs, &x), self.map(O::Abs, &y)); self.zip(O::Add, &x, &y) }
            ("abs", 1) if sg => self.map(O::IAbs, &a[0]), ("sign", 1) if sg => self.map(O::ISign, &a[0]), ("isnan", 1) if fl => boo(self.map(O::Nan, &a[0]).c), ("isinf", 1) if fl => boo(self.map(O::Inf, &a[0]).c),
            ("floatBitsToInt", 1) if fl => Val { ty: num(B::Int, len as u8), c: a[0].c.clone() }, ("floatBitsToUint", 1) if fl => Val { ty: num(B::Uint, len as u8), c: a[0].c.clone() }, ("intBitsToFloat" | "uintBitsToFloat", 1) if ints => Val { ty: num(B::Float, len as u8), c: a[0].c.clone() },
            ("atan", 2) if fl => self.zip(O::Atan2, &a[0], &a[1]), ("pow", 2) if fl => { if let (C::K(k), 1) = (a[1].c[0], a[1].c.len()) { if k == 2f32.to_bits() { return Ok(self.zip(O::Mul, &a[0], &a[0])); } } self.zip(O::Pow, &a[0], &a[1]) } ("mod", 2) if fl => self.zip(O::Mod, &a[0], &a[1]), ("step", 2) if fl => self.zip(O::Step, &a[0], &a[1]),
            ("min", 2) if fl || ints => self.zip(if fl { O::Min } else if sg { O::IMin } else { O::UMin }, &a[0], &a[1]), ("max", 2) if fl || ints => self.zip(if fl { O::Max } else if sg { O::IMax } else { O::UMax }, &a[0], &a[1]), ("clamp", 3) if fl || ints => { let (lo, hi) = if fl { (O::Max, O::Min) } else if sg { (O::IMax, O::IMin) } else { (O::UMax, O::UMin) }; let v = self.zip(lo, &a[0], &a[1]); self.zip(hi, &v, &a[2]) }
            ("mix", 3) if a[0].ty == a[1].ty => { let t = &a[2]; let o = if t.ty.b == B::Bool { O::Sel } else if fl && t.ty.b == B::Float { O::Mix } else { return none(self) }; let c = (0..a[0].c.len()).map(|i| { let k = if t.c.len() == 1 { t.c[0] } else { t.c[i] }; let (x, y) = (a[0].c[i], a[1].c[i]); if o == O::Sel { self.e(o, &[k, y, x]) } else { self.e(o, &[x, y, k]) } }).collect(); Val { ty: a[0].ty.clone(), c } }
            ("smoothstep", 3) if fl => { let d = self.zip(O::Sub, &a[1], &a[0]); let v = self.zip(O::Sub, &a[2], &a[0]); let t = self.zip(O::Div, &v, &d); let c = t.c.iter().map(|&t| { let t = self.e(O::Max, &[t, fk(0.)]); let t = self.e(O::Min, &[t, fk(1.)]); let s = self.e(O::Mad, &[t, fk(-2.), fk(3.)]); let q = self.e(O::Mul, &[t, t]); self.e(O::Mul, &[q, s]) }).collect(); Val { ty: a[2].ty.clone(), c } }
            ("dot", 2) if fl => num1(self.dotp(&a[0].c, &a[1].c)), ("length", 1) if fl => { let s = self.dotp(&a[0].c, &a[0].c); num1(self.e(O::Sqrt, &[s])) } ("distance", 2) if fl => { let d = self.zip(O::Sub, &a[0], &a[1]); let s = self.dotp(&d.c, &d.c); num1(self.e(O::Sqrt, &[s])) } ("normalize", 1) if fl => { let s = self.dotp(&a[0].c, &a[0].c); let k = num1(self.e(O::Isqrt, &[s])); self.zip(O::Mul, &a[0], &k) }
            ("cross", 2) if fl && len == 3 => { let (x, y) = (&a[0].c, &a[1].c); let mut c = vec![]; for (i, j) in [(1, 2), (2, 0), (0, 1)] { let p = self.e(O::Mul, &[x[j], y[i]]); let p = self.e(O::Neg, &[p]); c.push(self.e(O::Mad, &[x[i], y[j], p])); } Val { ty: num(B::Float, 3), c } } ("reflect", 2) if fl => { let d = self.dotp(&a[1].c, &a[0].c); let d = self.e(O::Mul, &[d, fk(-2.)]); let c = (0..len).map(|i| self.e(O::Mad, &[a[1].c[i], d, a[0].c[i]])).collect(); Val { ty: a[0].ty.clone(), c } }
            ("matrixCompMult", 2) if fl => self.zip(O::Mul, &a[0], &a[1]), ("transpose", 1) if fl => { let (c, r) = (a[0].ty.c as usize, a[0].ty.r as usize); Val { ty: Ty { b: B::Float, c: r as u8, r: c as u8, dims: vec![] }, c: (0..r).flat_map(|y| (0..c).map(move |x| (x, y))).map(|(x, y)| a[0].c[x * r + y]).collect() } } ("outerProduct", 2) if fl => { let mut c = vec![]; for &y in &a[1].c { for &x in &a[0].c { c.push(self.e(O::Mul, &[x, y])); } } Val { ty: Ty { b: B::Float, c: a[1].ty.r, r: a[0].ty.r, dims: vec![] }, c } }
            ("lessThan", 2) => boo(self.zip(if fl { O::Lt } else if sg { O::ILt } else { O::ULt }, &a[0], &a[1]).c), ("lessThanEqual", 2) => boo(self.zip(if fl { O::Le } else if sg { O::ILe } else { O::ULe }, &a[0], &a[1]).c), ("greaterThan", 2) => boo(self.zip(if fl { O::Lt } else if sg { O::ILt } else { O::ULt }, &a[1], &a[0]).c), ("greaterThanEqual", 2) => boo(self.zip(if fl { O::Le } else if sg { O::ILe } else { O::ULe }, &a[1], &a[0]).c), ("equal", 2) => boo(self.zip(if fl { O::Eq } else { O::IEq }, &a[0], &a[1]).c), ("notEqual", 2) => boo(self.zip(if fl { O::Ne } else { O::INe }, &a[0], &a[1]).c),
            ("any" | "all", 1) if a[0].ty.b == B::Bool => { let mut r = last.c[0]; for &c in &last.c[1..] { r = self.e(if n == "any" { O::Or } else { O::And }, &[r, c]); } bool_(r) } ("not", 1) if a[0].ty.b == B::Bool => self.map(O::Not, &a[0]),
            ("modf", 2) if fl => { let t = self.map(O::Trunc, &a[0]); let f = self.zip(O::Sub, &a[0], &t); if let Some(Some(p)) = places.get(1) { self.store(p, &t.c)?; } f }
            _ => return none(self),
        })
    }
    fn texture(&mut self, n: &str, dim: u8, shadow: bool, k: u8, a: &[Val]) -> Er<Val> {
        let none = |s: &Cg| s.bad(format!("'{n}' : no matching overloaded function found")); let old = n.starts_with("texture2D") || n.starts_with("textureCube") || n.starts_with("shadow"); let m = n.trim_end_matches("EXT").replace("texture2DRect", "?").replace("texture2D", "texture").replace("textureCube", "texture"); if old == self.es3 || a.len() < 2 && m != "textureSize" || self.p.firm && old && (if n.ends_with("EXT") { !self.p.frag || self.p.on & X_LOD == 0 } else { self.p.frag && n.contains("Lod") }) { return none(self); }
        if m == "textureSize" { let lod = match a.get(1) { Some(v) => self.r(v.c[0]), None => self.r(C::K(0)) }; let s = self.r(a[0].c[0]); let mut d = [NONE; 4]; let k = if dim >= 2 { 3 } else { 2 }; for d in &mut d[..k] { *d = self.reg(); } self.push(O::Tex, NONE, NONE, NONE, NONE, self.texs.len() as u32); self.texs.push(Tex { s, dim, kind: 5, l: vec![lod], d, cmp: NONE, ..Default::default() }); return Ok(Val { ty: num(B::Int, k as u8), c: d[..k].iter().map(|&r| C::R(r)).collect() }); }
        let (proj, off, lod, grad, fetch) = (m.contains("Proj"), m.contains("Offset"), m.contains("Lod"), m.contains("Grad"), m.starts_with("texelFetch")); if !matches!(m.replace("Proj", "").replace("Offset", "").replace("Lod", "").replace("Grad", "").as_str(), "texture" | "texelFetch") { return none(self); }
        let mut co = a[1].c.clone(); let want = if dim == 0 { 2 } else { 3 }; if a[1].ty.b != if fetch { B::Int } else { B::Float } { return none(self); } let mut cmp = NONE; if proj { let q = *co.last().unwrap(); if co.len() < want + 1 { return none(self); } let i = self.e(O::Rcp, &[q]); let k = co.len() - 1; for c in &mut co[..k] { *c = self.e(O::Mul, &[*c, i]); } co.truncate(k); }
        let mut rest = a[2..].iter(); if shadow { if co.len() > want { cmp = self.r(co[want]); } else if let Some(v) = rest.next() { cmp = self.r(v.c[0]); } else { return none(self); } } if co.len() < want { return none(self); } co.truncate(want); let mut l = vec![]; let mut kind = if self.p.frag { 0 } else { 2 };
        if fetch { kind = 4; l.push(match rest.next() { Some(v) => self.r(v.c[0]), None => self.r(C::K(0)) }); } else if lod { kind = 2; let Some(v) = rest.next() else { return none(self) }; l.push(self.r(v.c[0])); } else if grad { kind = 3; for _ in 0..2 { let Some(v) = rest.next() else { return none(self) }; for i in 0..3 { l.push(self.r(v.c.get(i).copied().unwrap_or(C::K(0)))); } } } let mut o = [0; 3]; if off { let Some(v) = rest.next() else { return none(self) }; for (o, c) in o.iter_mut().zip(&v.c) { let C::K(k) = c else { return self.bad("texture offset must be a constant expression") }; *o = *k as i32; if !(-8..=7).contains(o) { return self.bad("Texture offset value out of valid range"); } } }
        if let Some(v) = rest.next() { if kind == 0 { kind = 1; l.push(self.r(v.c[0])); } } if kind == 2 && l.is_empty() { l.push(self.r(C::K(0))); } let s = self.r(a[0].c[0]); let co = co.into_iter().map(|c| self.r(c)).collect(); let mut d = [NONE; 4]; let k_ = if shadow { 1 } else { 4 }; for d in &mut d[..k_] { *d = self.reg(); }
        self.push(O::Tex, NONE, NONE, NONE, NONE, self.texs.len() as u32); self.texs.push(Tex { s, dim, kind, shadow, co, cmp, l, off: o, d }); Ok(Val { ty: num([B::Float, B::Int, B::Uint][k as usize], k_ as u8), c: d[..k_].iter().map(|&r| C::R(r)).collect() })
    }

    // ---------- frases ----------
    /// Hace algo solo con los que cumplen `c`.
    fn branch(&mut self, c: C, dirty: bool, f: impl FnOnce(&mut Cg) -> Er<()>) -> Er<()> {
        let c = match self.mask() { Some(m) => self.e(O::And, &[C::R(m), c]), None => c }; let mut m = self.r(c); if dirty || self.soft.contains(&m) { m = self.copy_mask(Some(m)); } let sid = self.sid(); let end = self.label(); self.push(O::JNone, NONE, m, NONE, NONE, end); self.frames.push(Frame { m: Some(m), k: F::If, sid }); self.scopes.push(HashMap::new()); let r = f(self); self.scopes.pop(); self.frames.pop(); self.here(end); r
    }
    fn stats(&mut self, l: &[St]) -> Er<()> { for s in l { self.stat(s)?; } Ok(()) }
    fn stat(&mut self, s: &St) -> Er<()> {
        self.line = s.line; self.toil(1)?;
        match &s.s {
            S::Block(l) => { self.scopes.push(HashMap::new()); let r = self.stats(l); self.scopes.pop(); r } S::Ex(e) => self.expr(e).map(|_| ()), S::Decl(l) => { for d in l { self.local(d)?; } Ok(()) }
            S::If(c, a, b) => {
                let c = self.expr(c)?; if c.ty != num(B::Bool, 1) { return self.bad("boolean expression expected"); } if let C::K(k) = c.c[0] { let l = if k != 0 { a } else { b }; self.scopes.push(HashMap::new()); let r = self.stats(l); self.scopes.pop(); return r; }
                let mut c = c.c; self.fix(&mut c); let not = if b.is_empty() { C::K(0) } else { self.e(O::Not, &[c[0]]) }; if !a.is_empty() { self.branch(c[0], self.jumps(a), |s| s.stats(a))?; } if !b.is_empty() { self.branch(not, self.jumps(b), |s| s.stats(b))?; } Ok(())
            }
            S::For(a, c, n, b, last) => {
                self.scopes.push(HashMap::new()); let m = self.mask(); let ml = self.copy_mask(m); let sid = self.sid(); self.frames.push(Frame { m: Some(ml), k: F::Loop, sid }); let count = if self.p.firm && !self.es3 { match self.tame(a, c, n) { Some(n) if !last => Some(n), _ => return self.bad("'loop' : This type of loop is not allowed") } } else { None }; self.stats(a)?; if let Some(v) = count.and_then(|n| self.scopes.last_mut().unwrap().get_mut(&n)) { v.k = 2; }
                if self.p.firm { let own = |s: &St| if let S::Decl(l) = &s.s { l.iter().map(|d| d.name.clone()).collect() } else { vec![] }; let had: Vec<Name> = a.iter().flat_map(own).collect(); if !had.is_empty() && b.iter().flat_map(own).any(|n| had.contains(&n)) { return self.bad(format!("'{}' : redefinition", had[0])); } } let (top, end) = (self.label(), self.label()); self.here(top);
                let test = |s: &mut Cg| -> Er<()> { let Some(c) = c else { return Ok(()) }; let v = s.expr(c)?; if v.ty != num(B::Bool, 1) { return s.bad("boolean expression expected"); } let n = s.e(O::Not, &v.c); let n = s.r(n); s.push(O::Drop, ml, n, NONE, NONE, 0); Ok(()) }; if !last { test(self)?; } self.push(O::JNone, NONE, ml, NONE, NONE, end);
                let mb = self.copy_mask(Some(ml)); let sb = self.sid(); self.frames.push(Frame { m: Some(mb), k: F::Body, sid: sb }); self.scopes.push(HashMap::new()); let r = self.stats(b); self.scopes.pop(); self.frames.pop(); r?; if let Some(n) = n { self.expr(n)?; } if *last { test(self)?; } self.push(O::Jmp, NONE, NONE, NONE, NONE, top); self.here(end); self.frames.pop(); self.scopes.pop(); Ok(())
            }
            S::Switch(e, b) => {
                let mut v = self.expr(e)?; if v.c.len() != 1 || !matches!(v.ty.b, B::Int | B::Uint) { return self.bad("switch : integer expression expected"); } self.fix(&mut v.c); let v = v.c[0]; let out = self.mask().map_or(C::K(!0), C::R); let on = self.reg(); self.soft.insert(on); let z = self.r(C::K(0)); self.push(O::Mov, on, z, NONE, NONE, 0);
                let mut keys = vec![]; for s in b { if let S::Case(k) = &s.s { keys.push(match k { Some(k) => { let k = self.expr(k)?; Some(self.e(O::IEq, &[v, k.c[0]])) } None => None }); } } let mut other = C::K(!0); for k in keys.iter().flatten() { other = self.e(O::AndNot, &[other, *k]); }
                let sid = self.sid(); self.frames.push(Frame { m: Some(on), k: F::Switch, sid }); self.scopes.push(HashMap::new()); let mut i = 0; let mut skip = None; for s in b { if let S::Case(_) = s.s { if let Some(l) = skip.take() { self.here(l); } let k = keys[i].unwrap_or(other); i += 1; let (a, k) = (self.r(out), self.r(k)); self.push(O::Join, on, a, k, NONE, 0); } else { if skip.is_none() { let l = self.label(); self.push(O::JNone, NONE, on, NONE, NONE, l); skip = Some(l); } self.stat(s)?; } } if let Some(l) = skip { self.here(l); } self.scopes.pop(); self.frames.pop(); Ok(())
            }
            S::Case(_) => self.bad("case : label not within a switch statement"),
            S::Ret(e) => {
                let v = match e { Some(e) => { let mut v = self.expr(e)?; self.fix(&mut v.c); Some(v) } None => None }; let c = self.calls.last().unwrap(); let (at, regs, ty, soon) = (c.at, c.regs.clone(), c.ty.clone(), c.early); if v.as_ref().map_or(&num(B::Void, 1), |v| &v.ty) != &ty { return self.bad("function return is not matching type:"); }
                if !soon { self.calls.last_mut().unwrap().val = v; return Ok(()); } if let Some(v) = v { self.put(&regs, &v.c, 0, true)?; } self.stop(at, false); Ok(())
            }
            S::Break | S::Continue => { let brk = matches!(s.s, S::Break); let Some(k) = self.frames.iter().rposition(|f| if brk { matches!(f.k, F::Loop | F::Switch) } else { f.k == F::Body }).filter(|&k| k > self.calls.last().map_or(0, |c| c.at)) else { return self.bad("break or continue statement only allowed in loops") }; self.stop(k, false); Ok(()) }
            S::Discard => { if !self.p.frag { return self.bad("'discard' : only allowed in fragment shaders"); } self.stop(0, true); Ok(()) }
        }
    }
    /// ¿Puede que alguno deje de seguir aquí dentro?
    fn jumps(&self, l: &[St]) -> bool { self.kills || l.iter().any(|s| match &s.s { S::Ret(_) | S::Break | S::Continue | S::Discard => true, S::If(_, a, b) => self.jumps(a) || self.jumps(b), S::For(_, _, _, b, _) | S::Switch(_, b) | S::Block(b) => self.jumps(b), _ => false }) }
    fn local(&mut self, d: &Decl) -> Er<()> {
        let mut ty = self.ty(&d.ty)?; let init = match &d.init { Some(e) => Some(self.expr(e)?), None => None }; if let (Some(0), Some(v)) = (ty.dims.first(), &init) { ty.dims[0] = v.ty.dims.first().copied().unwrap_or(0); } if ty.b == B::Void || ty.dims.contains(&0) { return self.bad(format!("'{}' : illegal use of type", d.name)); } if let Some(v) = &init { if v.ty != ty { return self.bad(format!("'=' : cannot convert from '{}' to '{}'", self.show(&v.ty), self.show(&ty))); } } if d.q.q == Q::Const && init.is_none() { return self.bad(format!("'{}' : variables with qualifier 'const' must be initialized", d.name)); } if self.p.firm && d.q.q == Q::Const && !d.init.as_ref().is_some_and(|e| self.konst(e, false)) { return self.bad(format!("'{}' : assigning non-constant to 'const'", d.name)); } let k = (d.q.q == Q::Const) as u8;
        let var = match init { Some(mut v) if !self.wr.wr.contains(&d.name) || d.q.q == Q::Const => { self.fix(&mut v.c); Var { ty, c: v.c, sid: 0, rw: false, out: false, k } } Some(v) => { let w = self.fresh(ty, false, false); for (t, &c) in w.c.iter().zip(&v.c) { let C::R(t) = *t else { continue }; let s = self.r(c); self.push(O::Mov, t, s, NONE, NONE, 0); } w } None => self.fresh(ty, false, true) }; self.hold(&d.name, var)
    }

    // ---------- lo de fuera de las funciones ----------
    /// Reparte en trozos con nombre lo que manda la página.
    fn leaves(&mut self, name: String, ty: &Ty, o: &mut Vec<Uniform>, at: &mut u32, mem: &mut Option<(i32, u32, bool)>) -> Er<()> {
        if let B::Struct(i) = ty.b { let mut e = ty.clone(); if e.dims.is_empty() { if let Some(m) = mem { m.1 = m.1.next_multiple_of(16); } for (n, t) in self.fields(i)?.iter() { self.leaves(format!("{name}.{n}"), t, o, at, mem)?; } if let Some(m) = mem { m.1 = m.1.next_multiple_of(16); } return Ok(()); } let n = e.dims.remove(0); for k in 0..n { self.leaves(format!("{name}[{k}]"), &e, o, at, mem)?; } return Ok(()); }
        if ty.dims.len() > 1 { let mut e = ty.clone(); let n = e.dims.remove(0); for k in 0..n { self.leaves(format!("{name}[{k}]"), &e, o, at, mem)?; } return Ok(()); }
        if o.len() > 5000 { return self.bad("too many uniforms"); } let n = ty.dims.first().copied().unwrap_or(0); let mut u = Uniform { name: if n > 0 { format!("{name}[0]") } else { name }, b: ty.b, c: ty.c, r: ty.r, n, off: *at, block: -1, byte: 0, step: 0, col: 0, row: false };
        if let Some(m) = mem { // como manda la norma `std140`
            let (cols, rows) = if m.2 && ty.c > 1 { (ty.r, ty.c) } else { (ty.c, ty.r) }; let al = if ty.c > 1 || n > 0 { 16 } else { match rows { 1 => 4, 2 => 8, _ => 16 } }; m.1 = m.1.next_multiple_of(al); (u.block, u.byte, u.row, u.col) = (m.0, m.1, m.2 && ty.c > 1, 16); u.step = if ty.c > 1 { cols as u32 * 16 } else { 16 }; m.1 += if n > 0 { u.step * n } else if ty.c > 1 { u.step } else { rows as u32 * 4 }; }
        *at += u.len() * n.max(1); o.push(u); Ok(())
    }
    fn uniform(&mut self, name: &Name, ty: Ty, mem: &mut Option<(i32, u32, bool)>, show: Option<String>) -> Er<Var> { let from = self.out.nuni; let mut at = from; let mut l = std::mem::take(&mut self.out.unis); let r = self.leaves(show.unwrap_or(name.to_string()), &ty, &mut l, &mut at, mem); self.out.unis = l; r?; self.out.nuni = at; Ok(Var { ty, c: (from..at).map(C::U).collect(), sid: 0, rw: false, out: false, k: 0 }) }
    fn globals(&mut self) -> Er<()> {
        for it in std::mem::take(&mut self.p.items) { match it {
            Item::Block(line, name, inst, l, dims, _) => {
                self.line = line; let many = self.ty(&Raw { b: B::Int, c: 1, r: 1, dims, p: 0 })?.dims; if many.len() > 1 || many.contains(&0) || !many.is_empty() && inst.is_none() { return self.bad("invalid array of uniform blocks"); } let mut f = vec![]; let mut c = vec![]; let mut text = String::new();
                for k in 0..many.first().copied().unwrap_or(1) { let id = self.out.blocks.len() as i32; let mut mem = Some((id, 0, false)); f.clear(); text.clear(); for d in &l { let t = self.ty(&d.ty)?; text += &format!("{} {} {};", self.sig(&t, Some(d.ty.p)), d.name, d.q.row); if let Some(m) = &mut mem { m.2 = d.q.row; } let show = inst.as_ref().map(|_| if k > 0 { format!("{name}[{k}].{}", d.name) } else { format!("{name}.{}", d.name) }); let v = self.uniform(&d.name, t.clone(), &mut mem, show)?; if inst.is_some() { f.push((d.name.clone(), t)); c.extend(v.c); } else { self.hold(&d.name, v)?; } }
                let size = mem.map_or(0, |m| m.1).next_multiple_of(16); self.out.blocks.push(Block { name: if many.is_empty() { name.to_string() } else { format!("{name}[{k}]") }, size }); }
                self.out.sigs.push((format!("{{{name}"), text)); if let Some(i) = inst { let k = self.p.structs.len(); self.p.structs.push((name, vec![])); self.fields.resize(k + 1, None); self.fields[k] = Some(Rc::new(f)); self.hold(&i, Var { ty: Ty { dims: many, ..num(B::Struct(k), 1) }, c, sid: 0, rw: false, out: false, k: 0 })?; }
            }
            Item::Vars(line, l) => for d in l {
                self.line = line; if matches!(d.q.q, Q::No | Q::Const) {
                    if self.p.firm && let Some(e) = &d.init && !self.konst(e, false) { let mut ok = !self.es3; walk(e, &mut |e| { match e { E::Var(n) => ok &= self.seen(n).map_or(!n.starts_with("gl_") || n.starts_with("gl_Max"), |v| v.k != 3), E::Call(n, _) => ok &= !self.asks(n), E::Set(..) | E::Post(..) | E::Un("++" | "--", _) => ok = false, _ => {} } ok }); if !ok { return self.bad(format!("'{}' : global variable initializers must be constant expressions", d.name)); } }
                    let ty = self.ty(&d.ty)?; if d.q.q == Q::Const { self.local(&d)?; } else { let v = match &d.init { Some(e) => Some(self.expr(e)?), None => None }; let w = self.fresh(ty, true, true); if let Some(v) = v { if v.ty != w.ty { return self.bad("'=' : cannot convert"); } self.put(&w.c, &v.c, 0, true)?; } self.hold(&d.name, Var { sid: 0, ..w })?; } continue; }
                let ty = self.ty(&d.ty)?; if ty.dims.contains(&0) { return self.bad(format!("'{}' : array size required", d.name)); } if d.q.q == Q::Uniform { let s = ty.clone(); let v = self.uniform(&d.name, ty, &mut None, None)?; self.out.sigs.push((d.name.to_string(), self.sig(&s, Some(d.ty.p)))); self.hold(&d.name, v)?; continue; }
                let out = d.q.q == Q::Out; let mut v = self.fresh(ty.clone(), out, out); if !out { for c in &v.c { if let C::R(r) = c { self.soft.remove(r); } } } (v.sid, v.rw, v.k) = (0, out, 3); let io = Io { sig: self.sig(&ty, None), name: d.name.to_string(), flat: d.q.flat || ty.b != B::Float, ty, loc: d.q.loc, regs: v.c.iter().map(|c| if let C::R(r) = c { *r } else { NONE }).collect() }; if out { self.out.outs.push(io); } else { self.out.ins.push(io); } self.hold(&d.name, v)?;
            },
        } } Ok(())
    }

    // ---------- dejarlo en lo justo ----------
    fn finish(mut self) -> Er<Shader> {
        fn srcs(op: &Op, t: &[Tex], tabs: &[Box<[u32]>], f: &mut dyn FnMut(u32)) { let n = op.o.reads(); if n > 0 { f(op.a); } if n > 1 { f(op.b); } if n > 2 { f(op.c); } match op.o { O::Tex => { let t = &t[op.x as usize]; f(t.s); t.co.iter().chain(&t.l).for_each(|&r| f(r)); if t.cmp != NONE { f(t.cmp); } } O::Idx => tabs[op.x as usize].iter().for_each(|&r| f(r)), O::MovM | O::Drop | O::Join => f(op.d), _ => {} } }
        fn dsts(op: &Op, t: &[Tex], tabs: &[Box<[u32]>], f: &mut dyn FnMut(u32)) { match op.o { O::Tex => t[op.x as usize].d.iter().filter(|&&r| r != NONE).for_each(|&r| f(r)), O::IdxSt => tabs[op.x as usize].iter().for_each(|&r| f(r)), O::JNone | O::Jmp | O::Label => {} _ => f(op.d) } }
        let n = self.n as usize; let mut writes = vec![0u32; n]; let mut uses = vec![0u32; n]; for op in &self.ops { dsts(op, &self.texs, &self.tabs, &mut |r| writes[r as usize] += 1); srcs(op, &self.texs, &self.tabs, &mut |r| uses[r as usize] += 1); }
        // Una cuenta que solo sirve para guardarla en una variable se hace ya en ella.
        let given: HashSet<u32> = self.out.ins.iter().flat_map(|o| o.regs.iter().copied()).chain(self.out.sys.iter().filter(|s| matches!(*s.0, "vid" | "iid" | "coord" | "front" | "dot")).flat_map(|s| s.1.iter().copied())).collect(); let mut keep: HashSet<u32> = self.out.outs.iter().flat_map(|o| o.regs.iter().copied()).chain(self.out.sys.values().flatten().copied()).filter(|r| !given.contains(r)).collect(); let ks: HashSet<u32> = self.ks.values().chain(self.us.values()).copied().collect();
        for i in 1..self.ops.len() { let m = self.ops[i]; if m.o != O::Mov || uses[m.a as usize] != 1 || writes[m.a as usize] != 1 || keep.contains(&m.a) || ks.contains(&m.a) { continue; } for j in (i.saturating_sub(48)..i).rev() { let p = self.ops[j]; if matches!(p.o, O::Label | O::Jmp | O::JNone) { break; } if p.o.sets() && p.d == m.a { let mut own = false; srcs(&p, &self.texs, &self.tabs, &mut |r| own |= r == m.d); if !own { self.ops[j].d = m.d; self.ops[i].o = O::Label; self.ops[i].x = NONE; uses[m.a as usize] = 0; writes[m.a as usize] = 0; } break; } let mut hit = false; srcs(&p, &self.texs, &self.tabs, &mut |r| hit |= r == m.d); dsts(&p, &self.texs, &self.tabs, &mut |r| hit |= r == m.d); if hit { break; } } }
        // Un producto que solo se usa para sumarlo.
        let mut made: HashMap<u32, (usize, u32, u32)> = HashMap::new(); for i in 0..self.ops.len() { let p = self.ops[i]; if p.o == O::Label || p.o == O::Jmp || p.o == O::JNone { made.clear(); continue; } if p.o == O::Add { for (x, y) in [(p.a, p.b), (p.b, p.a)] { if let Some(&(j, a, b)) = made.get(&x) { if uses[x as usize] == 1 && !keep.contains(&x) && p.d != a && p.d != b && p.d != y { self.ops[i] = Op { o: O::Mad, d: p.d, a, b, c: y, x: 0 }; self.ops[j] = Op { o: O::Label, d: NONE, a: NONE, b: NONE, c: NONE, x: NONE }; made.remove(&x); break; } } } } let p = self.ops[i]; if p.o == O::Mul && writes[p.d as usize] == 1 && writes[p.a as usize] <= 1 && writes[p.b as usize] <= 1 { made.insert(p.d, (i, p.a, p.b)); } }
        // Lo que no sirve para nada, fuera.
        if self.out.kills { keep.insert(self.alive); } let mut need = vec![false; n]; let mut todo: Vec<u32> = keep.iter().copied().collect(); let mut defs: Vec<Vec<u32>> = vec![vec![]; n]; for (i, op) in self.ops.iter().enumerate() { dsts(op, &self.texs, &self.tabs, &mut |r| defs[r as usize].push(i as u32)); if op.o == O::JNone { todo.push(op.a); } }
        while let Some(r) = todo.pop() { if std::mem::replace(&mut need[r as usize], true) { continue; } for &i in &defs[r as usize] { srcs(&self.ops[i as usize], &self.texs, &self.tabs, &mut |r| if !need[r as usize] { todo.push(r) }); if self.ops[i as usize].o == O::IdxSt { let o = self.ops[i as usize]; todo.extend([o.a, o.b, o.c]); } } }
        let (texs, tabs) = (&mut self.texs, &self.tabs); let mut ops: Vec<Op> = vec![]; for op in &self.ops { if op.o == O::Label && op.x == NONE { continue; } let mut ok = matches!(op.o, O::Label | O::Jmp | O::JNone); dsts(op, texs, tabs, &mut |r| ok |= need[r as usize]); if ok { if op.o == O::Tex { for d in &mut texs[op.x as usize].d { if *d != NONE && !need[*d as usize] { *d = NONE; } } } ops.push(*op); } }
        // Lo que da lo mismo en todos los puntos se hace una vez.
        writes = vec![0; n]; for op in &ops { dsts(op, texs, tabs, &mut |r| writes[r as usize] += 1); } let mut flat = vec![false; n]; let mut pre: Vec<Op> = vec![]; for (&u, &r) in &self.us { flat[r as usize] = true; if need[r as usize] { pre.push(Op { o: O::Uni, d: r, a: NONE, b: NONE, c: NONE, x: u }); } } for &r in self.ks.values() { flat[r as usize] = true; }
        ops.retain(|op| { let mut ok = op.o.pure() && writes[op.d as usize] == 1 && !keep.contains(&op.d); if ok { srcs(op, texs, tabs, &mut |r| ok &= flat[r as usize]); } if ok { flat[op.d as usize] = true; pre.push(*op); } !ok });
        // Reparto de registros: cada uno se reutiliza cuando ya nadie lo mira.
        let mut span = vec![(u32::MAX, 0u32); n]; for (i, op) in ops.iter().enumerate() { let mut f = |r: u32| { let s = &mut span[r as usize]; s.0 = s.0.min(i as u32); s.1 = s.1.max(i as u32); }; srcs(op, texs, tabs, &mut f); dsts(op, texs, tabs, &mut f); } let last = ops.len() as u32;
        let mut mark: HashMap<u32, u32> = HashMap::new(); for (i, op) in ops.iter().enumerate() { if op.o == O::Label { mark.insert(op.x, i as u32); } } let mut loops: Vec<(u32, u32)> = ops.iter().enumerate().filter(|(_, o)| o.o == O::Jmp).map(|(i, o)| (mark[&o.x], i as u32)).collect(); loops.sort_by_key(|l| l.1 - l.0); if loops.len() * n > 200_000_000 { return at_line(0, "program too complex"); } for r in &keep { span[*r as usize] = (0, last); }
        for (a, b) in loops { for s in &mut span { if s.0 < a && s.1 >= a && s.1 < b { s.1 = b; } } } let mut map = vec![NONE; n]; let mut next = 0u32; let mut fixed: Vec<u32> = (0..n as u32).filter(|&r| need[r as usize] && (flat[r as usize] || given.contains(&r)) || keep.contains(&r)).collect(); fixed.sort(); let give = |m: &mut u32, next: &mut u32| { *m = *next; *next += 1; }; for r in fixed { give(&mut map[r as usize], &mut next); }
        let mut ends: Vec<Vec<u32>> = vec![vec![]; ops.len() + 1]; let mut starts: Vec<Vec<u32>> = vec![vec![]; ops.len() + 1]; for (r, s) in span.iter().enumerate() { if s.0 != u32::MAX && map[r] == NONE { starts[s.0 as usize].push(r as u32); ends[s.1 as usize].push(r as u32); } } let mut free: Vec<u32> = vec![]; for i in 0..ops.len() { for &r in &starts[i] { match free.pop() { Some(f) => map[r as usize] = f, None => give(&mut map[r as usize], &mut next) } } for &r in &ends[i] { free.push(map[r as usize]); } }
        if next > 20_000 { return self.bad("program too complex"); } let g = |r: u32| if r == NONE { NONE } else { map[r as usize] }; let fix = |op: &mut Op| { let n = op.o.reads(); if n > 0 { op.a = g(op.a); } if n > 1 { op.b = g(op.b); } if n > 2 { op.c = g(op.c); } op.d = g(op.d); }; for op in ops.iter_mut().chain(&mut pre) { fix(op); }
        for t in texs.iter_mut() { t.s = g(t.s); t.cmp = g(t.cmp); t.co.iter_mut().chain(&mut t.l).chain(&mut t.d).for_each(|r| *r = g(*r)); } let tabs = self.tabs.iter().map(|t| t.iter().map(|&r| g(r)).collect()).collect(); let mut at: HashMap<u32, u32> = HashMap::new(); let mut out: Vec<Op> = vec![]; for op in ops { if op.o == O::Label { at.insert(op.x, out.len() as u32); } else { out.push(op); } } for op in &mut out { if matches!(op.o, O::Jmp | O::JNone) { op.x = at[&op.x]; } }
        let mut s = self.out; for io in s.ins.iter_mut().chain(&mut s.outs) { for r in &mut io.regs { *r = g(*r); } } for l in s.sys.values_mut() { for r in l { *r = g(*r); } } if s.kills { s.sys.insert("alive", vec![g(self.alive)]); }
        // Lo que manda la página y no se usa no cuenta: hay páginas que se quejan si les falta por dar.
        let mut hit = vec![false; s.nuni as usize]; for o in &pre { if o.o == O::Uni && let Some(h) = hit.get_mut(o.x as usize) { *h = true; } } for a in &self.arrs { for k in 0..a.len { if let Some(h) = hit.get_mut(a.base.wrapping_add(a.step.wrapping_mul(k)) as usize) { *h = true; } } } s.unis.retain(|u| u.block >= 0 || hit[u.off as usize..((u.off + u.len() * u.n.max(1)) as usize).min(s.nuni as usize)].contains(&true));
        if !packs(1024, s.unis.iter().filter(|u| u.block < 0 && !matches!(u.b, B::Samp(..))).map(|u| (u.c, u.r, u.n))) { return at_line(0, "too many uniforms"); } let used: HashSet<&str> = s.unis.iter().filter_map(|u| u.name.split(['.', '[']).next()).collect(); s.sigs.retain(|x| x.0.starts_with('{') || used.contains(&*x.0));
        s.code = Code { pre, ops: out, nregs: next as usize, ks: self.ks.iter().filter(|(_, r)| map[**r as usize] != NONE).map(|(v, r)| (map[*r as usize], *v)).collect(), texs: std::mem::take(texs), tabs, arrs: self.arrs }; Ok(s)
    }
}
/// Nombres que el lenguaje ya tiene aunque una web defina otra función que se llame igual.
const BUILTIN: [&str; 6] = ["transpose", "min", "max", "mix", "mod", "abs"];
/// Funciones que casi nadie usa, escritas en el propio lenguaje.
const LIBRARY: [(&str, &str); 8] = [
    ("refract", "float refract(float i,float n,float e){float d=n*i,k=1.0-e*e*(1.0-d*d);return k<0.0?0.0:e*i-(e*d+sqrt(k))*n;}vec2 refract(vec2 i,vec2 n,float e){float d=dot(n,i),k=1.0-e*e*(1.0-d*d);return k<0.0?vec2(0.0):e*i-(e*d+sqrt(k))*n;}vec3 refract(vec3 i,vec3 n,float e){float d=dot(n,i),k=1.0-e*e*(1.0-d*d);return k<0.0?vec3(0.0):e*i-(e*d+sqrt(k))*n;}vec4 refract(vec4 i,vec4 n,float e){float d=dot(n,i),k=1.0-e*e*(1.0-d*d);return k<0.0?vec4(0.0):e*i-(e*d+sqrt(k))*n;}"),
    ("faceforward", "float faceforward(float n,float i,float r){return r*i<0.0?n:-n;}vec2 faceforward(vec2 n,vec2 i,vec2 r){return dot(r,i)<0.0?n:-n;}vec3 faceforward(vec3 n,vec3 i,vec3 r){return dot(r,i)<0.0?n:-n;}vec4 faceforward(vec4 n,vec4 i,vec4 r){return dot(r,i)<0.0?n:-n;}"),
    ("sinh cosh tanh", "float sinh(float x){return (exp(x)-exp(-x))*0.5;}vec2 sinh(vec2 x){return (exp(x)-exp(-x))*0.5;}vec3 sinh(vec3 x){return (exp(x)-exp(-x))*0.5;}vec4 sinh(vec4 x){return (exp(x)-exp(-x))*0.5;}float cosh(float x){return (exp(x)+exp(-x))*0.5;}vec2 cosh(vec2 x){return (exp(x)+exp(-x))*0.5;}vec3 cosh(vec3 x){return (exp(x)+exp(-x))*0.5;}vec4 cosh(vec4 x){return (exp(x)+exp(-x))*0.5;}float tanh(float x){x=clamp(x,-20.0,20.0);float a=exp(x),b=exp(-x);return (a-b)/(a+b);}vec2 tanh(vec2 x){return vec2(tanh(x.x),tanh(x.y));}vec3 tanh(vec3 x){return vec3(tanh(x.x),tanh(x.y),tanh(x.z));}vec4 tanh(vec4 x){return vec4(tanh(x.x),tanh(x.y),tanh(x.z),tanh(x.w));}"),
    ("asinh acosh atanh", "float asinh(float x){return sign(x)*log(abs(x)+sqrt(x*x+1.0));}vec2 asinh(vec2 x){return vec2(asinh(x.x),asinh(x.y));}vec3 asinh(vec3 x){return vec3(asinh(x.x),asinh(x.y),asinh(x.z));}vec4 asinh(vec4 x){return vec4(asinh(x.x),asinh(x.y),asinh(x.z),asinh(x.w));}float acosh(float x){return log(x+sqrt(x*x-1.0));}vec2 acosh(vec2 x){return vec2(acosh(x.x),acosh(x.y));}vec3 acosh(vec3 x){return vec3(acosh(x.x),acosh(x.y),acosh(x.z));}vec4 acosh(vec4 x){return vec4(acosh(x.x),acosh(x.y),acosh(x.z),acosh(x.w));}float atanh(float x){return 0.5*log((1.0+x)/(1.0-x));}vec2 atanh(vec2 x){return vec2(atanh(x.x),atanh(x.y));}vec3 atanh(vec3 x){return vec3(atanh(x.x),atanh(x.y),atanh(x.z));}vec4 atanh(vec4 x){return vec4(atanh(x.x),atanh(x.y),atanh(x.z),atanh(x.w));}"),
    ("determinant", "float determinant(mat2 m){return m[0][0]*m[1][1]-m[1][0]*m[0][1];}float determinant(mat3 m){return dot(m[0],cross(m[1],m[2]));}float determinant(mat4 m){float a=m[0][0]*m[1][1]-m[0][1]*m[1][0],b=m[0][0]*m[1][2]-m[0][2]*m[1][0],c=m[0][0]*m[1][3]-m[0][3]*m[1][0],d=m[0][1]*m[1][2]-m[0][2]*m[1][1],e=m[0][1]*m[1][3]-m[0][3]*m[1][1],f=m[0][2]*m[1][3]-m[0][3]*m[1][2],g=m[2][0]*m[3][1]-m[2][1]*m[3][0],h=m[2][0]*m[3][2]-m[2][2]*m[3][0],i=m[2][0]*m[3][3]-m[2][3]*m[3][0],j=m[2][1]*m[3][2]-m[2][2]*m[3][1],k=m[2][1]*m[3][3]-m[2][3]*m[3][1],l=m[2][2]*m[3][3]-m[2][3]*m[3][2];return a*l-b*k+c*j+d*i-e*h+f*g;}"),
    ("inverse", "mat2 inverse(mat2 m){return mat2(m[1][1],-m[0][1],-m[1][0],m[0][0])/(m[0][0]*m[1][1]-m[1][0]*m[0][1]);}mat3 inverse(mat3 m){vec3 a=cross(m[1],m[2]),b=cross(m[2],m[0]),c=cross(m[0],m[1]);return mat3(a.x,b.x,c.x,a.y,b.y,c.y,a.z,b.z,c.z)/dot(m[0],a);}mat4 inverse(mat4 m){float a=m[0][0]*m[1][1]-m[0][1]*m[1][0],b=m[0][0]*m[1][2]-m[0][2]*m[1][0],c=m[0][0]*m[1][3]-m[0][3]*m[1][0],d=m[0][1]*m[1][2]-m[0][2]*m[1][1],e=m[0][1]*m[1][3]-m[0][3]*m[1][1],f=m[0][2]*m[1][3]-m[0][3]*m[1][2],g=m[2][0]*m[3][1]-m[2][1]*m[3][0],h=m[2][0]*m[3][2]-m[2][2]*m[3][0],i=m[2][0]*m[3][3]-m[2][3]*m[3][0],j=m[2][1]*m[3][2]-m[2][2]*m[3][1],k=m[2][1]*m[3][3]-m[2][3]*m[3][1],l=m[2][2]*m[3][3]-m[2][3]*m[3][2];return mat4(m[1][1]*l-m[1][2]*k+m[1][3]*j,m[0][2]*k-m[0][1]*l-m[0][3]*j,m[3][1]*f-m[3][2]*e+m[3][3]*d,m[2][2]*e-m[2][1]*f-m[2][3]*d,m[1][2]*i-m[1][0]*l-m[1][3]*h,m[0][0]*l-m[0][2]*i+m[0][3]*h,m[3][2]*c-m[3][0]*f-m[3][3]*b,m[2][0]*f-m[2][2]*c+m[2][3]*b,m[1][0]*k-m[1][1]*i+m[1][3]*g,m[0][1]*i-m[0][0]*k-m[0][3]*g,m[3][0]*e-m[3][1]*c+m[3][3]*a,m[2][1]*c-m[2][0]*e-m[2][3]*a,m[1][1]*h-m[1][0]*j-m[1][2]*g,m[0][0]*j-m[0][1]*h+m[0][2]*g,m[3][1]*b-m[3][0]*d-m[3][2]*a,m[2][0]*d-m[2][1]*b+m[2][2]*a)/(a*l-b*k+c*j+d*i-e*h+f*g);}"),
    ("packSnorm2x16 unpackSnorm2x16 packUnorm2x16 unpackUnorm2x16", "uint packSnorm2x16(vec2 v){ivec2 i=ivec2(round(clamp(v,-1.0,1.0)*32767.0));return uint(i.x&65535)|(uint(i.y&65535)<<16);}vec2 unpackSnorm2x16(uint p){return clamp(vec2(float(int(p<<16)>>16),float(int(p)>>16))/32767.0,-1.0,1.0);}uint packUnorm2x16(vec2 v){uvec2 i=uvec2(round(clamp(v,0.0,1.0)*65535.0));return i.x|(i.y<<16);}vec2 unpackUnorm2x16(uint p){return vec2(float(p&65535u),float(p>>16))/65535.0;}"),
    ("packHalf2x16 unpackHalf2x16", "uint pack_1(float v){uint b=floatBitsToUint(v),s=(b>>16)&32768u;int e=int((b>>23)&255u)-112;if(e<=0)return s|uint(abs(v)*16777216.0+0.5);if(e>=31)return s|31744u;return s|(uint(e)<<10)|((b>>13)&1023u);}uint packHalf2x16(vec2 v){return pack_1(v.x)|(pack_1(v.y)<<16);}float unpack_1(uint h){uint s=(h&32768u)<<16,e=(h>>10)&31u,m=h&1023u;if(e==0u)return (s!=0u?-1.0:1.0)*float(m)/16777216.0;if(e==31u)return uintBitsToFloat(s|2139095040u|(m<<13));return uintBitsToFloat(s|((e+112u)<<23)|(m<<13));}vec2 unpackHalf2x16(uint p){return vec2(unpack_1(p&65535u),unpack_1(p>>16));}"),
];
/// Traduce un programa. El error va con el formato que esperan las webs.
pub fn compile(src: &str, frag: bool) -> Result<Shader, String> { build(src, frag, !FIRM) }
/// `mode`: lo que ha pedido la página, como en `gl::EXTS`, y `TWO` y `FIRM`.
pub fn build(src: &str, frag: bool, mode: u32) -> Result<Shader, String> {
    if src.len() > 4 << 20 { return Err("ERROR: 0:1: program too long".into()); } let mode = if mode & TWO != 0 { mode & !(X_SLOPE | X_FDEPTH | X_LOD | X_BUFS) } else { mode }; let Prep { l, es3, on, all } = prepare(src, mode)?; let firm = mode & FIRM != 0; let mut prec = [3; 26]; if firm { prec[2..].fill(0); prec[2..4].fill(1); if frag { prec[..2].copy_from_slice(&[0, 2]); if all && es3 { return Err("ERROR: 0:1: '#pragma STDGL invariant(all)' can not be used in fragment shader".into()); } } }
    let mut p = Parser { l, i: 0, frag, es3, firm, on, names: HashMap::new(), structs: vec![], items: vec![], funs: vec![], deep: 0, prec, inner: false, lib: false, all, many: mode & (X_BUFS | TWO) != 0, inv: HashSet::new() }; if all && !frag { p.inv.extend(["gl_Position".into(), "gl_PointSize".into()]); } p.program()?;
    let Some(main) = p.funs.iter().find(|f| &*f.name == "main" && f.ps.is_empty()).cloned() else { return Err("ERROR: 0:1: 'main' : function not defined".into()) }; fn drops(l: &[St]) -> bool { l.iter().any(|s| match &s.s { S::Discard => true, S::If(_, a, b) => drops(a) || drops(b), S::For(_, _, _, b, _) | S::Switch(_, b) | S::Block(b) => drops(b), _ => false }) } let kills = p.funs.iter().any(|f| drops(&f.body));
    let inv = p.inv.iter().map(|n| n.to_string()).collect(); let mut g = Cg { p, es3, fields: vec![], ops: vec![], n: 0, ks: HashMap::new(), us: HashMap::new(), soft: HashSet::new(), texs: vec![], tabs: vec![], arrs: vec![], scopes: vec![HashMap::new()], frames: vec![], sid: 1, labels: 0, calls: vec![], line: 1, out: Shader { es3, on, kills, mode, inv, ..Default::default() }, kills, alive: 0, wr: main.clone(), folds: vec![], work: 0 };
    g.globals()?; if kills { g.alive = g.copy_mask(None); } let m = if kills || main.early { Some(g.copy_mask(None)) } else { None }; g.frames.push(Frame { m, k: F::Fun, sid: 1 }); g.scopes.push(HashMap::new()); g.calls.push(Call { at: 0, regs: vec![], ty: num(B::Void, 1), val: None, early: main.early }); g.stats(&main.body)?; g.finish().map(|s| Shader { src: src.into(), ..s })
}
