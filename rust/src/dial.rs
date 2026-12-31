//! Deslizadores (`<input type=range>`): qué valores admiten, dónde van sus piezas y qué valor toca en cada punto.
use crate::app::Key;
use crate::css::{Display, Pos, Style};
use crate::html::Dom;
use crate::js::num::to_str;
use crate::page::Page;
use crate::util::*;
use crate::{a, is};

pub fn is(d: &Dom, n: Id) -> bool { n != NONE && is!(d.n[n].tag, "input") && ieq(d.attr(n, a!("type")), b"range") }
pub fn off(d: &Dom, n: Id) -> bool { d.has(n, a!("disabled")) || d.up(n).any(|p| is!(d.n[p].tag, "fieldset") && d.has(p, a!("disabled"))) }

/// Un número tal como lo admite un formulario.
pub fn num(s: &[u8]) -> Option<f64> { let s = std::str::from_utf8(s).ok()?; if s.len() > 400 || s.starts_with('+') || s.ends_with('.') || !s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'-' | b'+' | b'e' | b'E')) { return None; } s.parse().ok().filter(|v: &f64| v.is_finite()) }
/// Con cuántos decimales se escribe.
fn places(v: f64) -> Option<usize> { let s = to_str(v, 10); if s.contains('e') { None } else { Some(s.split_once('.').map_or(0, |x| x.1.len())) } }

pub struct Dial { min: f64, max: f64, /** 0: vale cualquiera */ step: f64, base: f64, places: Option<usize> }
impl Dial {
    pub fn of(d: &Dom, n: Id) -> Dial {
        let at = |k: Atom| num(d.attr(n, k)); let min = at(a!("min")).unwrap_or(0.); let step = if ieq(d.attr(n, a!("step")), b"any") { 0. } else { at(a!("step")).filter(|&v| v > 0.).unwrap_or(1.) };
        let base = at(a!("min")).or(at(a!("value"))).unwrap_or(0.); Dial { min, max: at(a!("max")).unwrap_or(100.).max(min), step, base, places: places(step).zip(places(base)).map(|(a, b)| a.max(b)) }
    }
    /// El valor permitido más cercano.
    fn fit(&self, v: f64) -> f64 {
        if v.is_nan() { return self.min; } let v = v.clamp(self.min, self.max); if self.step == 0. { return v; } let tiny = self.step * 1e-9;
        let mut r = self.base + ((v - self.base) / self.step + 0.5).floor() * self.step; if r > self.max + tiny { r -= self.step; } if r < self.min - tiny { r += self.step; }
        if !r.is_finite() || r > self.max + tiny { return v; } self.places.filter(|&p| p < 30).and_then(|p| format!("{r:.p$}").parse().ok()).unwrap_or(r)
    }
    /// Lo que se guarda al ponerle ese texto: si no vale, el centro.
    pub fn clean(&self, s: &str) -> String { to_str(self.fit(num(s.as_bytes()).unwrap_or(self.min + (self.max - self.min) / 2.)), 10) }
    /// Por dónde va, de 0 a 1.
    pub fn part(&self, s: &str) -> f32 { let v = num(s.as_bytes()).unwrap_or(self.min); (((v - self.min) / (self.max - self.min)) as f32).max(0.).min(1.) }   // `max` y `min` se quedan con el número si lo otro no lo es
}

/// Las piezas, contando desde la esquina de lo de dentro: x, y, ancho y alto.
pub struct Parts { pub rail: [f32; 4], pub thumb: [f32; 4], /** de arriba abajo, y si empieza por el final */ pub tall: bool, pub back: bool, /** lo que mide de través, con márgenes */ wide: f32, from: f32, run: f32 }
/// `l`: el estilo del carril y el del tirador, si la página los da. `at`: por dónde va. `sc`: puntos por píxel de CSS.
pub fn parts(s: &Style, [rail, thumb]: [Option<&Style>; 2], at: f32, [w, h]: [f32; 2], sc: f32) -> Parts {
    // a lo largo y de través: así solo se piensa una vez
    let (tall, back) = (s.up & 5 != 0, s.up & 6 != 0); let turn = |l: [f32; 2]| if tall { [l[1], l[0]] } else { l }; let e = if tall { [0, 2, 3, 1] } else { [3, 1, 0, 2] }; let [long, wide] = turn([w, h]);
    let own = if thumb.is_some_and(|t| t.plain) { 0. } else { 16. * sc }; let thumb = thumb.filter(|t| t.display != Display::None); let [tl, tw] = thumb.map_or([16. * sc; 2], |t| turn([if t.w.set() { t.w.at(w) } else { own }, if t.h.set() { t.h.at(h) } else { own }]));
    let tm = |k: usize| thumb.map_or(0., |t| t.m[e[k]].at(long)); let rm = |k: usize| rail.map_or(0., |r| r.m[e[k]].at(long)); let re = |k: usize| rail.map_or(0., |r| r.bw[e[k]] + r.p[e[k]].at(long));
    let [rl, rw] = rail.map_or([None; 2], |r| { let l = [r.w, r.h]; let f = |i: usize, b: f32| Some(l[i]).filter(|l| l.set()).map(|l| l.at(b)); if tall { [f(1, h), f(0, w)] } else { [f(0, w), f(1, h)] } });
    let rl = rl.unwrap_or(long - rm(0) - rm(1)).max(0.); let rw = rw.unwrap_or(tw + tm(2) + tm(3) + re(2) + re(3)).max(0.); let all = rw + rm(2) + rm(3); let (x, y) = (rm(0), (wide - all) / 2. + rm(2));
    let from = x + re(0) + tm(0) + tl / 2.; let run = (rl - re(0) - re(1) - tm(0) - tm(1) - tl).max(0.); let c = from + run * if back { 1. - at } else { at };
    let ty = y + re(2) + tm(2) + thumb.map_or(0., |t| if t.pos == Pos::Relative && t.inset[e[2]].set() { t.inset[e[2]].at(rw) } else { 0. });
    let out = |x: f32, y: f32, l: f32, w: f32| if tall { [y, x, w, l] } else { [x, y, l, w] }; Parts { rail: out(x, y, rl, rw), thumb: out(c - tl / 2., ty, tl, tw), tall, back, wide: all, from, run }
}
/// Lo que ocupa si nadie dice otra cosa.
pub fn natural(s: &Style, l: [Option<&Style>; 2], sc: f32) -> (f32, f32) { let p = parts(s, l, 0., [0.; 2], sc); let long = 129. * sc; if p.tall { (p.wide, long) } else { (long, p.wide) } }

/// Lo que hace la persona con él.
impl Page {
    fn dial(&self, n: Id, (x, y): (f32, f32), from: [f32; 2]) -> Option<(Parts, [f32; 2])> {
        if !is(&self.dom, n) || off(&self.dom, n) { return None; } let (at, size) = self.lay.local(&self.sty.v, n, x, y, from, self.env.vh)?; let st = |k: usize| self.sty.v.get(self.sty.of[n as usize][k] as usize);
        Some((parts(st(0)?, [st(1), st(2)], Dial::of(&self.dom, n).part(&self.ctls.get(&n)?.value), size, self.env.s), at))
    }
    /// A cuánto del centro del tirador lo han cogido. Fuera de él, da un salto hasta ahí.
    pub fn hold(&self, n: Id, at: (f32, f32), from: [f32; 2]) -> Option<f32> { let (p, l) = self.dial(n, at, from)?; let [x, y, w, h] = p.thumb; let k = p.tall as usize; Some(if l[0] >= x && l[0] < x + w && l[1] >= y && l[1] < y + h { l[k] - [x + w / 2., y + h / 2.][k] } else { 0. }) }
    /// Lo lleva hasta ese punto de la página; dice si ha cambiado de valor.
    pub fn slide(&mut self, n: Id, at: (f32, f32), from: [f32; 2], off: f32) -> bool {
        let Some((p, l)) = self.dial(n, at, from) else { return false }; let k = ((l[p.tall as usize] - off - p.from) / p.run.max(1e-3)).clamp(0., 1.); let d = Dial::of(&self.dom, n); self.dial_to(n, d.min + (if p.back { 1. - k } else { k }) as f64 * (d.max - d.min))
    }
    fn dial_to(&mut self, n: Id, v: f64) -> bool { let s = to_str(Dial::of(&self.dom, n).fit(v), 10); if self.ctl(n).value == s { return false; } self.touch(n); self.write(n, s); self.ctl(n).dirty = true; true }
    /// Una tecla con el deslizador elegido. Nada, si no es para él.
    pub fn dial_key(&mut self, n: Id, k: Key) -> Option<bool> {
        if !is(&self.dom, n) || off(&self.dom, n) || !self.dom.attached(n) { return None; } let d = Dial::of(&self.dom, n); let v = num(self.ctl(n).value.as_bytes()).unwrap_or(d.min); let one = if d.step > 0. { d.step } else { (d.max - d.min) / 100. }; let ten = one.max((d.max - d.min) / 10.);
        let to = match k { Key::Left | Key::Down => v - one, Key::Right | Key::Up => v + one, Key::PageDown => v - ten, Key::PageUp => v + ten, Key::Home => d.min, Key::End => d.max, _ => return None }; Some(self.dial_to(n, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Los valores que da un navegador corriente a cada combinación de atributos.
    #[test] fn valores() {
        for (attrs, set, want) in [("", "", "50"), ("", "30", "30"), ("", "30.4", "30"), ("", "30.5", "31"), ("", "500", "100"), ("", "-3", "0"), ("", "hola", "50"), ("", "+5", "50"), ("min=0 max=1 step=0.1", "0.3", "0.3"), ("min=0 max=1 step=0.1", "0.68", "0.7"), ("min=0 max=1 step=any", "0.123456", "0.123456"), ("min=-10 max=10", "", "0"),
            ("min=10 max=5", "7", "10"), ("min=1 max=10 step=4", "10", "9"), ("min=1 max=10 step=4", "", "5"), ("step=0", "7.2", "7"), ("step=-1", "7.2", "7"), ("value=0.5", "3", "3.5"), ("min=0 max=100 step=1000", "70", "0"), ("min=0 max=1e300 step=1e-300", "5", "5"), ("min=-1e308 max=1e308 step=any", "3", "3"), ("min=nan max=inf", "", "50"), ("min=0 max=5 step=0.25", "1.3", "1.25"), ("min=5 max=5", "9", "5")] {
            let p = Page::new("https://p.test/", format!("<input id=a type=range {attrs}>").into_bytes(), crate::css::Env { s: 1., vw: 800., vh: 600., rem: 0., paper: false, cq: [0.; 2] }); assert_eq!(Dial::of(&p.dom, crate::html::by_id(&p.dom, "a")).clean(set), want, "{attrs} = {set}");
        }
    }
}
