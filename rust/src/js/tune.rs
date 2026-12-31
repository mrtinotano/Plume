//! El sonido que calcula una página (Web Audio) visto desde los guiones: las clases están en `pagina.js`, y aquí lo que piden a `mix.rs`, que es quien mezcla.
use super::dom::{dex, id, pg, text};
use super::heap::*;
use super::{A, Vm};
use crate::mix::{self, Shared};
use crate::tone::Clip;
use std::sync::{Arc, Weak};

/// Un mezclador, una de sus piezas o un sonido ya leído.
pub enum Snd { Ctx(Ctx), Node(Piece), Clip(Arc<Clip>) }
/// Al soltarlo la página, el mezclador acaba lo que esté sonando y se cierra.
pub struct Ctx(Arc<Shared>); impl Drop for Ctx { fn drop(&mut self) { self.0.close(false); } }
pub struct Piece(Arc<Shared>, u32); impl Drop for Piece { fn drop(&mut self) { self.0.lock().drop_node(self.1); } }
/// Los mezcladores de una página: al irse ella, se callan.
#[derive(Default)] pub struct Tunes(Vec<Weak<Shared>>);
impl Drop for Tunes { fn drop(&mut self) { for s in self.0.iter().filter_map(Weak::upgrade) { s.close(true); } } }
impl Tunes { pub fn loud(&self) -> bool { self.0.iter().filter_map(Weak::upgrade).any(|s| s.loud()) } }

impl Snd { pub fn bytes(&self) -> usize { match self { Snd::Clip(c) => 48 + c.bytes() / 4, Snd::Node(_) => 1200, Snd::Ctx(_) => 4000 } } }
fn snd(vm: &Vm, v: V) -> Option<&Snd> { if let V::Obj(o) = v { if let Kind::Snd(s) = vm.h.k(o) { return Some(s); } } None }
fn wrap(vm: &mut Vm, s: Snd) -> V { let p = vm.p.object; V::Obj(vm.h.alloc(Kind::Snd(Box::new(s)), Some(p))) }
fn piece(vm: &Vm, v: V) -> Option<(Arc<Shared>, u32)> { if let Some(Snd::Node(p)) = snd(vm, v) { Some((p.0.clone(), p.1)) } else { None } }
fn floats(vm: &Vm, v: V) -> Vec<f32> { super::base::as_bytes(vm, v).unwrap_or_default().chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }
fn give(vm: &mut Vm, l: &[f32]) -> R { vm.room(l.len() * 4)?; Ok(super::base::bytes_of(vm, FLOATS, &l.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())) }
/// El número de `Float32Array` entre las listas con tipo.
const FLOATS: u8 = 7;
fn call(vm: &mut Vm, _: V, a: A) -> R {
    let op = text(vm, a, 0)?; let at = |vm: &Vm, i: usize| match vm.a(a, i) { V::Num(x) => x, V::Bool(b) => b as u8 as f64, _ => f64::NAN }; let some = |vm: &Vm, i: usize| Some(at(vm, i)).filter(|v| !v.is_nan()); let u = V::Undef;
    match &op[..] {
        "new" => { let rate = at(vm, 1) as f32; let len = some(vm, 2).unwrap_or(0.).clamp(0., 3e7) as usize; vm.room(len * 8)?; let on = vm.truthy(vm.a(a, 3)); let Some(s) = Shared::new(rate, on, len) else { return vm.rg("Out of memory") }; vm.d.tunes.0.retain(|w| w.strong_count() > 0); vm.d.tunes.0.push(Arc::downgrade(&s)); vm.h.bytes += 8000; return Ok(wrap(vm, Snd::Ctx(Ctx(s)))); }
        // un archivo entero: el sonido, y su frecuencia, canales y muestras
        "open" => { let v = vm.a(a, 1); let Some(b) = super::base::as_bytes(vm, v) else { return Ok(u) }; let Ok(c) = Clip::open(b) else { return Ok(u) }; let c = Snd::Clip(Arc::new(c)); vm.h.bytes += c.bytes(); let Snd::Clip(k) = &c else { return Ok(u) }; let l = [k.rate as f64, k.chans as f64, k.len as f64]; let c = wrap(vm, c); return Ok(vm.array([c, V::Num(l[0]), V::Num(l[1]), V::Num(l[2])].to_vec())); }
        // uno calculado: (el de la última vez, frecuencia, canales…). Si no ha cambiado, sirve el mismo
        "clip" => { let rate = at(vm, 2).clamp(1000., 768_000.) as u32; let l: Vec<Vec<f32>> = (3..5).map(|i| floats(vm, vm.a(a, i))).filter(|l| !l.is_empty()).collect(); if let Some(Snd::Clip(c)) = snd(vm, vm.a(a, 1)) { if c.same(rate, &l) { return Ok(vm.a(a, 1)); } } let Some(c) = Clip::loose(rate, l) else { return Ok(u) }; vm.h.bytes += c.bytes() / 4; return Ok(wrap(vm, Snd::Clip(Arc::new(c)))); }
        "wave" => { let (i, len, rate) = (at(vm, 2) as usize, at(vm, 3) as usize, at(vm, 4)); vm.room(len.saturating_mul(4))?; let Some(Snd::Clip(c)) = snd(vm, vm.a(a, 1)) else { return Ok(u) }; let l = c.clone().channel(i, len, rate); return give(vm, &l); }
        "round" => { let (re, im) = (floats(vm, vm.a(a, 1)), floats(vm, vm.a(a, 2))); let plain = vm.truthy(vm.a(a, 3)); return give(vm, &mix::wave(&re, &im, plain)); } _ => {}
    }
    if let Some(Snd::Ctx(Ctx(s))) = snd(vm, vm.a(a, 1)) {
        let s = s.clone(); return match &op[..] {
            "now" => Ok(V::Num(s.lock().time())), "state" => { match at(vm, 2) as u8 { 0 => s.state(false), 1 => s.state(true), _ => s.close(true) } Ok(u) }
            "end" => Ok(wrap(vm, Snd::Node(Piece(s, at(vm, 2) as u32)))), "add" => { let k = text(vm, a, 2)?; let l = vm.list(vm.a(a, 3))?.into_iter().map(|v| if let V::Num(n) = v { n as f32 } else { 0. }).collect(); let i = s.lock().add(&k, l).unwrap_or(u32::MAX); vm.h.bytes += 1500; Ok(wrap(vm, Snd::Node(Piece(s, i)))) }
            "bake" => { let t = std::time::Instant::now(); let r = s.lock().bake(12); vm.d.spent += t.elapsed(); Ok(V::Bool(r)) } "baked" => { let l = std::mem::take(&mut s.lock().baked); let l: Vec<[f32; 2]> = if at(vm, 3) == 1. { l.iter().map(|v| [(v[0] + v[1]) / 2.; 2]).collect() } else { l }; let i = l.iter().map(|v| v[0]).collect(); let d = l.iter().map(|v| v[1]).collect(); let Some(c) = Clip::loose(at(vm, 2) as u32, vec![i, d]) else { return Ok(u) }; vm.h.bytes += c.bytes() / 4; Ok(wrap(vm, Snd::Clip(Arc::new(c)))) } _ => Ok(u) };
    }
    let Some((s, n)) = piece(vm, vm.a(a, 1)) else { return vm.te("Illegal invocation") };
    match &op[..] {
        "opt" => s.lock().opt(n, at(vm, 2) as usize, at(vm, 3)), "wire" => { let Some((o, to)) = piece(vm, vm.a(a, 3)) else { return Ok(u) }; if Arc::ptr_eq(&s, &o) { s.lock().wire(n, at(vm, 2) as u8, to, at(vm, 4) as i32); s.poke(); } }
        "cut" => { let to = piece(vm, vm.a(a, 3)).map(|p| p.1); s.lock().unwire(n, some(vm, 2).map(|v| v as u8), to, some(vm, 4).map(|v| v as i32)); }
        "knob" => { let k = at(vm, 2) as usize; let what = text(vm, a, 3)?; let curve = if what == "curve" { floats(vm, vm.a(a, 7)) } else { vec![] }; let r = s.lock().knob(n, k, &what, at(vm, 4) as f32, some(vm, 5).unwrap_or(0.), some(vm, 6).unwrap_or(0.), curve); return Ok(V::Num(r as f64)); }
        "load" => { let c = if let Some(Snd::Clip(c)) = snd(vm, vm.a(a, 2)) { Some(c.clone()) } else { None }; let plain = vm.truthy(vm.a(a, 3)); s.lock().load(n, c, plain); } "curve" => { let l = floats(vm, vm.a(a, 2)); s.lock().curve(n, l); }
        "start" => { s.lock().start(n, at(vm, 2), at(vm, 3), some(vm, 4).unwrap_or(f64::INFINITY)); s.poke(); } "stop" => { s.lock().stop(n, at(vm, 2)); s.poke(); } "left" => return Ok(V::Num(s.lock().left(n))), "down" => return Ok(V::Num(s.lock().reduction(n))),
        // lo que se ve en un analizador: (tamaño, qué, entre qué decibelios, suavizado)
        "look" => { let (size, what, min, max, smooth) = (at(vm, 2) as usize, at(vm, 3) as u8, at(vm, 4) as f32, at(vm, 5) as f32, at(vm, 6) as f32); let l = s.lock().look(n, size, what > 1, smooth); return match what { 0 | 2 => give(vm, &l), _ => { let b: Vec<u8> = l.iter().map(|v| if what == 1 { 128. * (1. + v) } else { 255. / (max - min) * (v - min) }.clamp(0., 255.) as u8).collect(); Ok(super::base::bytes(vm, &b)) } }; }
        "reply" => { let l = floats(vm, vm.a(a, 2)); let l = s.lock().reply(n, &l); return give(vm, &l); }
        // lo de un `<audio>` sale por aquí. Lo de otro sitio que no lo permita, en silencio
        "take" => { let e = id(vm, vm.a(a, 2))?; pg!(vm).player(e).divert(&s, n); }
        _ => return dex(vm, "NotSupportedError", "Not supported"),
    } Ok(u)
}
pub const NATIVE: &[(&str, u8, Nf)] = &[("snd", 8, call), ("acted", 0, |vm, _, _| Ok(V::Bool(pg!(vm).acted)))];
