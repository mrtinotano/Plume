//! El mezclador de las webs (Web Audio): sonidos, osciladores, filtros y efectos unidos por cables, calculados de 128 en 128 muestras por un hilo aparte que va un poco por delante del altavoz.
//! Cuando no suena nada el hilo duerme, y si dura, se va: la hora la da entonces el reloj del equipo.
// límite: todo a uno o dos canales; lo que pida más se junta en dos
use crate::aac::Fft;
use crate::media::Voice;
use crate::sound;
use crate::tone::{Clip, Reader, Room};
use crate::wire::Out;
use std::collections::{HashMap, VecDeque};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

pub const Q: usize = 128;
type Row = [f32; Q];
/// Lo que sale de una pieza. `n`: 0 callada, 1 un canal, 2 dos.
#[derive(Clone)] struct Bus { n: u8, d: [Row; 2] }
const OFF: Bus = Bus { n: 0, d: [[0.; Q]; 2] };
impl Bus {
    fn add(&mut self, o: &Bus) { match (self.n, o.n) { (_, 0) => {} (0, _) => *self = o.clone(), (1, 2) => { self.n = 2; self.d[1] = self.d[0]; for c in 0..2 { sum(&mut self.d[c], &o.d[c]); } } (2, 1) => for c in 0..2 { sum(&mut self.d[c], &o.d[0]); }, _ => for c in 0..self.n as usize { sum(&mut self.d[c], &o.d[c]); } } }
    fn two(&mut self) { if self.n == 1 { self.d[1] = self.d[0]; self.n = 2; } }
    fn peak(&self) -> f32 { self.d[..self.n as usize].iter().flatten().fold(0., |m, v| m.max(v.abs())) }
}
fn sum(a: &mut Row, b: &Row) { for (a, b) in a.iter_mut().zip(b) { *a += b; } }
#[derive(Clone, Copy, PartialEq)] struct Edge { from: u32, out: u8, to: u8 }

/// Lo que se ha programado para un mando, con su hora en segundos.
enum Ev { Set(f64, f32), Line(f64, f32), Exp(f64, f32), /** hacia ese valor, tan rápido */ Aim(f64, f32, f32), Curve(f64, Vec<f32>, f64), Stop(f64) }
impl Ev { fn at(&self) -> f64 { match self { Ev::Set(t, _) | Ev::Line(t, _) | Ev::Exp(t, _) | Ev::Aim(t, ..) | Ev::Curve(t, ..) | Ev::Stop(t) => *t } } }
enum Mode { Hold, Aim(f64, f32, f32, f32), Curve(f64, Vec<f32>, f64) }
/// Un mando (`AudioParam`): su valor, lo programado y lo que le llega por cable.
struct Knob { v: f32, was: (f64, f32), mode: Mode, ev: VecDeque<Ev>, ins: Vec<Edge> }
impl Knob {
    fn new(v: f32) -> Knob { Knob { v, was: (0., v), mode: Mode::Hold, ev: VecDeque::new(), ins: vec![] } }
    fn still(&self) -> bool { self.ev.is_empty() && matches!(self.mode, Mode::Hold) }
    /// Su valor a esa hora. Solo va hacia delante.
    fn at(&mut self, t: f64) -> f32 {
        if self.still() { return self.v; } while self.ev.front().is_some_and(|e| e.at() <= t) { let e = self.ev.pop_front().unwrap(); let at = e.at(); match e { Ev::Set(_, v) | Ev::Line(_, v) | Ev::Exp(_, v) => { self.v = v; self.mode = Mode::Hold; } Ev::Aim(_, v, k) => { self.v = self.glide(at); self.mode = Mode::Aim(at, self.v, v, k); } Ev::Curve(_, l, d) => self.mode = Mode::Curve(at, l, d), Ev::Stop(_) => { self.v = self.glide(at); self.mode = Mode::Hold; } } self.was = (at, self.v); }
        self.v = self.glide(t); if let Mode::Curve(a, _, d) = &self.mode { if t >= a + d { self.was = (a + d, self.v); self.mode = Mode::Hold; } }
        if let Some(&(Ev::Line(end, to) | Ev::Exp(end, to))) = self.ev.front() { if matches!(self.mode, Mode::Aim(..)) { self.mode = Mode::Hold; self.was = (t, self.v); } if let Mode::Hold = self.mode { let (t0, v0) = self.was; let k = ((t - t0) / (end - t0).max(1e-9)).clamp(0., 1.) as f32; self.v = if let Some(Ev::Exp(..)) = self.ev.front() { if v0 * to > 0. { v0 * (to / v0).powf(k) } else { v0 } } else { v0 + (to - v0) * k }; } } self.v
    }
    fn glide(&self, t: f64) -> f32 { match &self.mode { Mode::Hold => self.v, Mode::Aim(t0, v0, to, k) => if *k <= 0. { *to } else { to + (v0 - to) * (-((t - t0).max(0.) as f32) / k).exp() }, Mode::Curve(t0, l, d) => { let x = ((t - t0) / d).clamp(0., 1.) * (l.len() - 1) as f64; let i = x as usize; let (a, b) = (l[i], l[(i + 1).min(l.len() - 1)]); a + (b - a) * (x - i as f64) as f32 } } }
    fn plan(&mut self, e: Ev, now: f64) { if self.ev.is_empty() && matches!(self.mode, Mode::Hold) { self.was = (now, self.v); } if self.ev.len() > 20_000 { return; } let t = e.at(); let i = self.ev.partition_point(|x| x.at() <= t); self.ev.insert(i, e); }
    fn cancel(&mut self, t: f64) { self.ev.retain(|e| e.at() < t); if let Mode::Curve(a, _, d) = &self.mode { if a + d > t { self.mode = Mode::Hold; } } }
    fn hold(&mut self, t: f64, now: f64) { let i = self.ev.partition_point(|x| x.at() < t); let ramp = match self.ev.get(i) { Some(&Ev::Line(e, v)) => Some((e, v, false)), Some(&Ev::Exp(e, v)) => Some((e, v, true)), _ => None }; let from = if i > 0 { match &self.ev[i - 1] { Ev::Set(t, v) | Ev::Line(t, v) | Ev::Exp(t, v) => (*t, *v), e => (e.at(), self.v) } } else if let Mode::Hold = self.mode { self.was } else { (now, self.v) }; self.cancel(t); match ramp { Some((e, v, x)) => { let k = ((t - from.0) / (e - from.0).max(1e-9)).clamp(0., 1.) as f32; let m = if x { if from.1 * v > 0. { from.1 * (v / from.1).powf(k) } else { from.1 } } else { from.1 + (v - from.1) * k }; self.plan(if x { Ev::Exp(t, m) } else { Ev::Line(t, m) }, now); } None => self.plan(Ev::Stop(t), now) } }
}
/// Cuándo empieza y acaba lo que suena por sí mismo.
#[derive(Clone, Copy)] struct Run { on: Option<f64>, off: f64, done: bool }
struct Play { read: Option<Reader>, at: f64, /** cuánto le queda, si se pidió solo un trozo */ left: f64, begun: bool }
/// Reverberación: el sonido de una sala, aplicado a trozos de 512 por su espectro.
struct Hall { parts: Vec<[Vec<f32>; 4]>, _room: Option<Room>, past: VecDeque<[Vec<f32>; 4]>, inp: Vec<(f32, f32)>, tail: Vec<(f32, f32)>, out: VecDeque<(f32, f32)> }
enum Kind { Sum, Osc(f64, Option<Arc<Vec<f32>>>), Const, Play(Box<Play>), Gain, Filter([[f32; 4]; 2]), Squash { ring: Vec<[f32; 2]>, at: usize, cut: f32 }, Pan, Place, Delay { ring: Vec<[f32; 2]>, at: usize, max: usize, room: Option<Room> }, Hall(Option<Box<Hall>>), Shape(Vec<f32>), Look(Box<Look>), Merge, Split, /** lo que suena en un `<audio>`: muestras que esperan, su frecuencia, tanda, las gastadas y volumen */ Media { no: u32, wait: VecDeque<[f32; 2]>, rate: u32, turn: u32, eaten: f64, vol: f32, mute: bool } }
struct Look { ring: Vec<f32>, at: usize, smooth: Vec<f32>, seen: u64, room: Option<Room> }
struct Node { kind: Kind, knobs: Vec<Knob>, /** los ajustes que no son mandos, en el orden de `SOUND` (`pagina.js`) */ opts: [f64; 10], ins: Vec<Edge>, out: Bus, run: Option<Run>, /** hasta qué muestra puede seguir saliendo algo aunque ya no entre nada */ until: u64, /** la página ya no lo tiene en la mano */ loose: bool, mark: u8 }

pub struct Mix {
    pub rate: f32, /** muestras calculadas, y si el hilo está calculando */ pos: u64, hot: bool, /** desde cuándo cuenta el reloj del equipo */ mark: Instant, on: bool, dead: bool, thread: bool, offline: bool, nodes: Vec<Option<Box<Node>>>, free: Vec<u32>, count: usize, order: Vec<u32>, dirty: bool, /** hasta cuándo queda cola */ until: u64, pub baked: Vec<[f32; 2]>, len: usize, _room: Option<Room>, /** lo más fuerte que ha sonado hace poco */ loud: Option<Instant>,
}
pub struct Shared { m: Mutex<Mix>, c: Condvar, pub no: u32, /** se coge al crearlo: solo el hilo de la página sabe por dónde se sale */ out: Voice }
/// Mezcladores con hilo en este proceso, y cuántos como mucho.
static LIVE: AtomicU32 = AtomicU32::new(0); const MOST: u32 = 24; const NODES: usize = 20_000;
/// Cuánto se va por delante del altavoz: menos se cortaría, más llegaría tarde.
const LEAD: f64 = 0.055;
/// Solo calcula uno a la vez en cada proceso: una página, ponga lo que ponga, no gasta más de un núcleo en sonido.
static TURN: Mutex<()> = Mutex::new(());
impl Shared {
    /// `len`: cuántas muestras calcular de golpe, sin altavoz (0: uno normal).
    pub fn new(rate: f32, on: bool, len: usize) -> Option<Arc<Shared>> { let mut m = Mix { _room: if len > 0 { Some(Room::take(len * 8)?) } else { None }, rate, pos: 0, hot: false, mark: Instant::now(), on: on || len > 0, dead: false, thread: false, offline: len > 0, nodes: vec![], free: vec![], count: 0, order: vec![], dirty: true, until: 0, baked: vec![], len, loud: None }; m.add("Destination", vec![]); m.add("Listener", vec![0., 0., 0., 0., 0., -1., 0., 1., 0.]); for i in 0..2 { m.nodes[i].as_mut().unwrap().loose = false; } Some(Arc::new(Shared { m: Mutex::new(m), c: Condvar::new(), no: crate::media::number(), out: Voice::new() })) }
    pub fn lock(&self) -> MutexGuard<'_, Mix> { self.m.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Hay algo nuevo: despierta al hilo, o lo pone en marcha si hace falta.
    pub fn poke(self: &Arc<Self>) { let mut g = self.lock(); if g.offline || g.dead { return; } if g.thread { drop(g); self.c.notify_all(); return; } if !g.on || !g.wants() { return; } if LIVE.fetch_add(1, Ordering::Relaxed) >= MOST { LIVE.fetch_sub(1, Ordering::Relaxed); return; } let s = self.clone(); g.thread = std::thread::Builder::new().stack_size(512 << 10).spawn(move || { let c = s.clone(); if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&c))).is_err() { #[cfg(test)] crate::media::BROKE.fetch_add(1, Ordering::Relaxed); let mut g = c.lock(); g.dead = true; bye(&c, &mut g); } LIVE.fetch_sub(1, Ordering::Relaxed); }).is_ok(); if !g.thread { LIVE.fetch_sub(1, Ordering::Relaxed); } }
    pub fn state(self: &Arc<Self>, on: bool) { { let mut g = self.lock(); if g.on == on { return; } let p = g.now(); g.pos = p; g.hot = false; g.on = on; g.mark = Instant::now(); } self.poke(); self.c.notify_all(); }
    /// `now`: se cierra ya; si no, cuando acabe lo que suena.
    pub fn close(&self, now: bool) { let mut g = self.lock(); if now { let p = g.now(); g.pos = p; g.on = false; g.nodes.truncate(2); g.free.clear(); g.count = 2; g.order.clear(); g.dirty = true; for n in g.nodes.iter_mut().flatten() { n.ins.clear(); n.knobs.iter_mut().for_each(|k| k.ins.clear()); } } g.dead = true; drop(g); self.c.notify_all(); }
    /// Suena, o ha sonado hace un momento.
    pub fn loud(&self) -> bool { self.lock().loud.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) }
}
fn bye(s: &Shared, g: &mut Mix) { s.out.say(Out::Hush(s.no)); sound::forget(s.no); g.thread = false; }
fn run(s: &Arc<Shared>) {
    // `from`: cuándo empezó este rato de sonido, y cuánto se había mandado ya: desde ahí no puede haber sonado más que lo que da el tiempo.
    let (mut turn, mut sent, mut from, mut idle, mut kept) = (0u32, 0u64, (Instant::now(), 0u64), None::<Instant>, Instant::now()); let mut spoke = false;
    loop {
        let mut g = s.lock(); let rate = g.rate as f64; if g.dead && !(g.on && g.wants()) { return bye(s, &mut g); }
        // Cuánto ha sonado ya de lo mandado. Si nadie lo dice, se cuenta que el altavoz va a su hora.
        let heard = match sound::heard(s.no) { Some((t, n, at)) if t == turn => n + (at.elapsed().as_secs_f64() * rate) as u64, _ if from.0.elapsed() > Duration::from_secs(1) => u64::MAX, _ => 0 }.min(from.1 + (from.0.elapsed().as_secs_f64() * rate) as u64).min(sent); let ahead = (sent - heard) as f64 / rate;
        if !g.on || !g.busy() {
            if g.hot { g.hot = false; g.mark = Instant::now() + Duration::from_secs_f64(ahead); } let t = *idle.get_or_insert_with(Instant::now); if t.elapsed() > Duration::from_secs(60) || t.elapsed() > Duration::from_secs(3) && !spoke { return bye(s, &mut g); }
            let next = if g.on { g.next().map(|n| (n - g.now() as f64).max(0.) / rate) } else { None }; let wait = next.map_or(1.5, |n| (n - 0.01).clamp(0.001, 1.5)); if spoke && kept.elapsed() > Duration::from_secs(2) { kept = Instant::now(); drop(g); s.out.say(Out::Sound((s.no, turn, rate as u32, vec![]))); g = s.lock(); if g.on && g.busy() { continue; } }   // que no se cierre el altavoz entre un golpe y el siguiente
            drop(s.c.wait_timeout(g, Duration::from_secs_f64(wait))); continue;
        }
        idle = None; if !g.hot { g.pos = g.now().div_ceil(Q as u64) * Q as u64; g.hot = true; if spoke && kept.elapsed() > Duration::from_secs(4) { turn += 1; sent = 0; } from = (Instant::now(), sent); continue; }
        if spoke && ahead > LEAD { drop(s.c.wait_timeout(g, Duration::from_secs_f64((ahead - LEAD).clamp(0.002, 0.02)))); continue; }
        drop(g); let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner()); let mut g = s.lock(); if !g.hot { continue; } spoke = true; let t = Instant::now(); let mut b = Vec::with_capacity(4 * Q * 4); let mut top = 0f32; for _ in 0..4 { g.step(); let o = &g.nodes[0].as_ref().unwrap().out; for i in 0..Q { for c in 0..2 { let v = if o.n == 0 { 0. } else { o.d[c.min(o.n as usize - 1)][i] }; top = top.max(v.abs()); b.extend(((v * 32767.).clamp(-32768., 32767.) as i16).to_le_bytes()); } } }
        if top > 1e-4 { g.loud = Some(Instant::now()); } drop(g); sent += 4 * Q as u64; kept = Instant::now(); s.out.say(Out::Sound((s.no, turn, rate as u32, b)));
        let took = t.elapsed().as_secs_f64(); if took * rate > 3.6 * Q as f64 { std::thread::sleep(Duration::from_secs_f64(took.min(0.1))); }   // no da abasto: que no se quede con todo
    }
}
impl Mix {
    /// La hora, en muestras.
    fn now(&self) -> u64 { if self.on && !self.hot && !self.offline && !self.dead { self.pos + (Instant::now().saturating_duration_since(self.mark).as_secs_f64() * self.rate as f64) as u64 } else { self.pos } }
    pub fn time(&self) -> f64 { self.now() as f64 / self.rate as f64 }
    pub fn add(&mut self, kind: &str, knobs: Vec<f32>) -> Option<u32> {
        if self.count >= NODES || self.dead { return None; } let mut run = Some(Run { on: None, off: f64::INFINITY, done: false }); let k = match kind { "Oscillator" => Kind::Osc(0., None), "ConstantSource" => Kind::Const, "AudioBufferSource" => Kind::Play(Box::new(Play { read: None, at: 0., left: f64::INFINITY, begun: false })), k => { run = None; match k { "Gain" => Kind::Gain, "BiquadFilter" => Kind::Filter([[0.; 4]; 2]), "DynamicsCompressor" => Kind::Squash { ring: vec![], at: 0, cut: 0. }, "StereoPanner" => Kind::Pan, "Panner" => Kind::Place, "Delay" => Kind::Delay { ring: vec![], at: 0, max: self.rate as usize, room: None }, "Convolver" => Kind::Hall(None), "WaveShaper" => Kind::Shape(vec![]), "Analyser" => Kind::Look(Box::new(Look { ring: vec![], at: 0, smooth: vec![], seen: u64::MAX, room: None })), "ChannelMerger" => Kind::Merge, "ChannelSplitter" => Kind::Split, "MediaElementAudioSource" => Kind::Media { no: 0, wait: VecDeque::new(), rate: 44100, turn: 0, eaten: 0., vol: 1., mute: false }, _ => Kind::Sum } } };
        let n = Box::new(Node { kind: k, knobs: knobs.into_iter().map(Knob::new).collect(), opts: [0.; 10], ins: vec![], out: OFF, run, until: 0, loose: false, mark: 0 }); self.count += 1; self.dirty = true; Some(if let Some(i) = self.free.pop() { self.nodes[i as usize] = Some(n); i } else { self.nodes.push(Some(n)); self.nodes.len() as u32 - 1 })
    }
    fn node(&mut self, i: u32) -> Option<&mut Node> { self.nodes.get_mut(i as usize)?.as_deref_mut() }
    pub fn opt(&mut self, i: u32, k: usize, v: f64) { let rate = self.rate; if let Some(n) = self.node(i) { if let Some(o) = n.opts.get_mut(k) { *o = v; } if let (Kind::Delay { max, .. }, 0) = (&mut n.kind, k) { *max = (v.clamp(0., 180.) * rate as f64) as usize; } } }
    pub fn wire(&mut self, a: u32, out: u8, b: u32, to: i32) { if a == b && to >= 0 { return; } self.dirty = true; if let Some(n) = self.node(b) { let e = Edge { from: a, out, to: to.max(0) as u8 }; let l = if to < 0 { match n.knobs.get_mut((-1 - to) as usize) { Some(k) => &mut k.ins, None => return } } else { &mut n.ins }; if !l.contains(&e) && l.len() < 5000 { l.push(e); } } }
    /// Suelta los cables que salen de `a`: por esa salida, hacia esa pieza y a esa entrada, si se dicen.
    pub fn unwire(&mut self, a: u32, out: Option<u8>, b: Option<u32>, to: Option<i32>) { self.dirty = true; for (i, n) in self.nodes.iter_mut().enumerate() { let Some(n) = n else { continue }; if b.is_some_and(|b| b as usize != i) { continue; } let gone = |e: &Edge| e.from == a && out.is_none_or(|o| o == e.out); if to.is_none_or(|t| t >= 0) { n.ins.retain(|e| !(gone(e) && to.is_none_or(|t| t as u8 == e.to))); } for (k, q) in n.knobs.iter_mut().enumerate() { if to.is_none_or(|t| t == -1 - k as i32) { q.ins.retain(|e| !gone(e)); } } } }
    /// La página lo ha soltado: se quita en cuanto no pueda sonar.
    pub fn drop_node(&mut self, i: u32) { if let Some(n) = self.node(i) { n.loose = true; self.dirty = true; } }
    pub fn knob(&mut self, i: u32, k: usize, what: &str, v: f32, t: f64, x: f64, curve: Vec<f32>) -> f32 {
        let now = self.time(); let Some(q) = self.node(i).and_then(|n| n.knobs.get_mut(k)) else { return 0. }; let t = t.max(now); match what { "set" => { q.at(now); q.v = v; q.mode = Mode::Hold; q.was = (now, v); } "at" => q.plan(Ev::Set(t, v), now), "line" => q.plan(Ev::Line(t, v), now), "exp" => q.plan(Ev::Exp(t, v), now), "aim" => q.plan(Ev::Aim(t, v, x as f32), now), "curve" if curve.len() > 1 && x > 0. => q.plan(Ev::Curve(t, curve, x), now), "cancel" => q.cancel(t), "hold" => q.hold(t, now), _ => return q.at(now) } 0.
    }
    /// Le pone un sonido: a quien lo toca, o a la sala que lo imita.
    pub fn load(&mut self, i: u32, c: Option<Arc<Clip>>, plain: bool) { let rate = self.rate; if let Some(n) = self.node(i) { match &mut n.kind { Kind::Play(p) => p.read = c.map(Reader::new), Kind::Hall(h) => { *h = c.map(|c| Box::new(Hall::new(c, rate, plain))); n.until = 0; } _ => {} } } }
    pub fn curve(&mut self, i: u32, l: Vec<f32>) { if let Some(n) = self.node(i) { match &mut n.kind { Kind::Shape(s) => *s = l, Kind::Osc(_, w) => *w = Some(Arc::new(l)), _ => {} } } }
    pub fn start(&mut self, i: u32, at: f64, from: f64, len: f64) { let now = self.time(); if let Some(n) = self.node(i) { if let Some(r) = &mut n.run { if r.on.is_none() { r.on = Some(at.max(now)); if let Kind::Play(p) = &mut n.kind { if let Some(c) = &p.read { p.at = from.max(0.) * c.clip.rate as f64; p.left = len.max(0.) * c.clip.rate as f64; } } self.dirty = true; } } } }
    pub fn stop(&mut self, i: u32, at: f64) { let now = self.time(); if let Some(r) = self.node(i).and_then(|n| n.run.as_mut()) { r.off = at.max(now); } }
    /// Segundos que le quedan sonando; infinito si no se sabe.
    pub fn left(&mut self, i: u32) -> f64 { let (now, rate) = (self.time(), self.rate as f64); let Some(n) = self.node(i) else { return 0. }; let Some(r) = n.run else { return f64::INFINITY }; if r.done { return 0. } let Some(on) = r.on else { return f64::INFINITY }; let wait = (on - now).max(0.); let end = if let Kind::Play(p) = &n.kind { match &p.read { None => 0., Some(c) => { let v = pace(&mut n.knobs, now) as f64; let whole = if n.opts[0] != 0. { p.left } else { (c.clip.len as f64 - p.at).min(p.left) }; if v.abs() < 1e-6 { f64::INFINITY } else { wait + whole / c.clip.rate as f64 / v.abs() } } } } else { f64::INFINITY }; end.min(r.off - now).max(1. / rate) }
    fn live(n: &Node) -> bool { n.run.is_some_and(|r| r.on.is_some() && !r.done) }
    /// Hay algo que calcular ahora mismo.
    fn busy(&self) -> bool { let soon = (self.now() + Q as u64) as f64 / self.rate as f64 + 0.012; self.until > self.pos || self.nodes.iter().flatten().any(|n| n.run.is_some_and(|r| !r.done && r.on.is_some_and(|t| t <= soon)) || matches!(&n.kind, Kind::Media { wait, .. } if !wait.is_empty())) }
    /// Hay algo que suena o sonará.
    fn wants(&self) -> bool { self.until > self.pos || self.nodes.iter().flatten().any(|n| Self::live(n) || matches!(&n.kind, Kind::Media { wait, .. } if !wait.is_empty())) }
    fn next(&self) -> Option<f64> { self.nodes.iter().flatten().filter(|n| Self::live(n)).filter_map(|n| n.run?.on).reduce(f64::min).map(|t| t * self.rate as f64) }
    /// En qué orden se calculan: cada una después de las que le llegan. Lo que cierra un círculo coge lo de la vuelta anterior.
    fn sort(&mut self) {
        self.dirty = false; self.sweep(); self.order.clear(); let mut root = vec![0u32, 1]; for (i, n) in self.nodes.iter_mut().enumerate() { if let Some(n) = n { n.mark = 0; if matches!(n.kind, Kind::Look(_) | Kind::Media { .. }) || Self::live(n) { root.push(i as u32); } } }
        let mut stack: Vec<(u32, usize)> = vec![]; for r in root { if self.nodes[r as usize].as_ref().is_none_or(|n| n.mark != 0) { continue; } self.nodes[r as usize].as_mut().unwrap().mark = 1; stack.push((r, 0));
            while let Some((i, k)) = stack.last_mut() { let n = self.nodes[*i as usize].as_ref().unwrap(); let mut at = *k; let mut next = None; if at < n.ins.len() { next = Some(n.ins[at].from); } else { at -= n.ins.len(); for q in &n.knobs { if at < q.ins.len() { next = Some(q.ins[at].from); break; } at -= q.ins.len(); } } *k += 1; match next { Some(j) => if let Some(m) = self.nodes.get_mut(j as usize).and_then(|n| n.as_mut()) { if m.mark == 0 { m.mark = 1; stack.push((j, 0)); } }, None => { let i = *i; self.order.push(i); stack.pop(); } } } }
    }
    /// Quita las que la página soltó y ya no pueden sonar.
    fn sweep(&mut self) {
        loop { let gone: Vec<u32> = self.nodes.iter().enumerate().filter_map(|(i, n)| { let n = n.as_ref()?; (n.loose && i > 1 && match n.run { Some(r) => r.done || r.on.is_none(), None => n.ins.is_empty() && n.until <= self.pos && !matches!(n.kind, Kind::Media { .. }) }).then_some(i as u32) }).collect(); if gone.is_empty() { return; }
            for &i in &gone { self.nodes[i as usize] = None; self.free.push(i); self.count -= 1; } let ok: Vec<bool> = self.nodes.iter().map(|n| n.is_some()).collect(); for n in self.nodes.iter_mut().flatten() { n.ins.retain(|e| ok[e.from as usize]); for k in &mut n.knobs { k.ins.retain(|e| ok[e.from as usize]); } } }
    }
    fn gather(&self, l: &[Edge], to: u8) -> Bus { let mut o = OFF; for e in l.iter().filter(|e| e.to == to) { let Some(n) = &self.nodes[e.from as usize] else { continue }; if let Kind::Split = n.kind { if n.out.n > 0 && (e.out < n.out.n) { let mut b = Bus { n: 1, d: [[0.; Q]; 2] }; b.d[0] = n.out.d[e.out as usize]; o.add(&b); } } else { o.add(&n.out); } } o }
    /// Lo que vale un mando durante estas muestras. `Err`: siempre lo mismo.
    fn dial(&self, k: &mut Knob, t: f64) -> Result<Row, f32> { if k.ins.is_empty() && k.still() { return Err(k.v); } let step = 1. / self.rate as f64; let mut r = [0.; Q]; if k.still() { r = [k.v; Q]; } else { for (i, r) in r.iter_mut().enumerate() { *r = k.at(t + i as f64 * step); } } if !k.ins.is_empty() { let b = self.gather(&k.ins, 0); match b.n { 1 => sum(&mut r, &b.d[0]), 2 => for i in 0..Q { r[i] += (b.d[0][i] + b.d[1][i]) * 0.5; }, _ => {} } } Ok(r) }
    /// Calcula las 128 muestras siguientes.
    fn step(&mut self) {
        if self.dirty { self.sort(); } let t = self.pos as f64 / self.rate as f64; let order = std::mem::take(&mut self.order); let mut until = 0; let mut over = false; for &i in &order { let Some(mut n) = self.nodes[i as usize].take() else { continue }; let was = n.out.n; self.work(&mut n, t); if was > 0 && n.out.n == 0 && n.run.is_some_and(|r| r.done) { over = true; if let Kind::Play(p) = &mut n.kind { p.read = None; } } until = until.max(n.until); self.nodes[i as usize] = Some(n); }
        self.order = order; self.dirty |= over; self.until = until; self.pos += Q as u64;
    }
    fn work(&self, n: &mut Node, t: f64) {
        let rate = self.rate; let pos = self.pos; let Node { kind, knobs, opts, ins, out, run, until, .. } = n;
        // Lo que suena por sí mismo: de qué muestra a cuál.
        let mut span = (0, Q); if let Some(r) = run { let Some(on) = r.on.filter(|_| !r.done) else { *out = OFF; return }; let f = |x: f64| (((x - t) * rate as f64).round().clamp(0., Q as f64)) as usize; span = (f(on), f(r.off)); if r.off <= on { span.1 = 0; } if span.1 < Q { r.done = true; } if span.0 >= span.1 { *out = OFF; return; } *out = Bus { n: 1, d: [[0.; Q]; 2] }; }
        match kind {
            Kind::Osc(phase, wave) => {
                let (f, d) = (self.dial(&mut knobs[0], t), self.dial(&mut knobs[1], t)); let ty = opts[0] as u8; let flat = match (&f, &d) { (Err(f), Err(d)) => Some(f * (d / 1200.).exp2()), _ => None }; let at = |r: &Result<Row, f32>, i: usize| match r { Ok(r) => r[i], Err(v) => *v };
                for i in span.0..span.1 { let hz = flat.unwrap_or_else(|| at(&f, i) * (at(&d, i) / 1200.).exp2()); let step = (hz / rate) as f64; let p = *phase as f32; let s = (step.abs() as f32).min(0.5); let blep = |p: f32| if p < s { let x = p / s; x + x - x * x - 1. } else if p > 1. - s { let x = (p - 1.) / s; x * x + x + x + 1. } else { 0. };
                    out.d[0][i] = if s >= 0.5 { 0. } else { match ty { 0 => (p * 2. * PI).sin(), 1 => (if p < 0.5 { 1. } else { -1. }) + blep(p) - blep((p + 0.5).fract()), 2 => { let q = (p + 0.5).fract(); 2. * q - 1. - blep(q) } 3 => { let q = (p + 0.25).fract(); 1. - 4. * (q - 0.5).abs() } _ => wave.as_ref().map_or(0., |w| { let x = p * (w.len() - 1) as f32; let k = x as usize; let a = w[k]; a + (w[(k + 1).min(w.len() - 1)] - a) * x.fract() }) } }; *phase = (*phase + step).rem_euclid(1.); if !phase.is_finite() { *phase = 0.; } }
            }
            Kind::Const => { let v = self.dial(&mut knobs[0], t); for i in span.0..span.1 { out.d[0][i] = match &v { Ok(r) => r[i], Err(v) => *v }; } }
            Kind::Play(p) => { let r = run.as_mut().unwrap(); if !p.play(knobs, opts, t, rate, span, out, self) { r.done = true; } }
            Kind::Media { no, wait, rate: hz, turn, eaten, vol, mute } => { let k = *hz as f64 / rate as f64; *out = OFF; if !wait.is_empty() { out.n = 2; for i in 0..Q { let x = eaten.fract() + i as f64 * k; let j = x as usize; let (Some(a), f) = (wait.get(j), x.fract() as f32) else { break }; let b = wait.get(j + 1).unwrap_or(a); let g = if *mute { 0. } else { *vol }; for c in 0..2 { out.d[c][i] = (a[c] + (b[c] - a[c]) * f) * g; } } let end = eaten.fract() + Q as f64 * k; let m = (end as usize).min(wait.len()); wait.drain(..m); *eaten += (Q as f64 * k).min(m as f64 + 1.); sound::note(*no, *turn, (*eaten as u64).saturating_sub((LEAD * *hz as f64) as u64)); } }
            Kind::Split => { *out = self.gather(ins, 0); }
            Kind::Merge => { let (mut a, mut b) = (self.gather(ins, 0), self.gather(ins, 1)); *out = OFF; if a.n + b.n > 0 { for x in [&mut a, &mut b] { if x.n == 2 { let (l, r) = x.d.split_at_mut(1); for (l, r) in l[0].iter_mut().zip(&r[0]) { *l = (*l + r) * 0.5; } } } out.n = 2; out.d = [a.d[0], b.d[0]]; } }
            k => {
                let mut b = self.gather(ins, 0); let quiet = b.n == 0; if quiet && *until <= pos { if out.n > 0 { *out = OFF; } if let Kind::Look(l) = k { l.put(&OFF); } if self.dirty_knobs(knobs) { for k in knobs { k.at(t); } } return; }
                match k {
                    Kind::Gain => match self.dial(&mut knobs[0], t) { Ok(g) => for c in 0..b.n as usize { for (v, g) in b.d[c].iter_mut().zip(&g) { *v *= g; } }, Err(g) => if g == 0. { b.n = 0; } else if g != 1. { for c in 0..b.n as usize { for v in &mut b.d[c] { *v *= g; } } } },
                    Kind::Filter(z) => { let get = |k: &mut Knob| match self.dial(k, t) { Ok(r) => r[Q / 2], Err(v) => v }; let v = [get(&mut knobs[0]), get(&mut knobs[1]), get(&mut knobs[2]), get(&mut knobs[3])]; let c = biquad(opts[0] as u8, v, rate); if quiet { b.n = if out.n > 0 { out.n } else { 1 }; } if !quiet { *until = pos + rate as u64; } let mut top = 0f32; for (z, d) in z.iter_mut().zip(&mut b.d).take(b.n as usize) { for v in d.iter_mut() { let x = *v; let y = c[0] * x + c[1] * z[0] + c[2] * z[1] - c[3] * z[2] - c[4] * z[3]; let y = if y.is_finite() { y } else { 0. }; *z = [x, z[0], y, z[2]]; top = top.max(y.abs()); *v = y; } } if quiet && top < 1e-5 { *z = [[0.; 4]; 2]; *until = 0; } }
                    Kind::Squash { ring, at, cut } => {
                        let v: Vec<f32> = knobs.iter_mut().map(|k| match self.dial(k, t) { Ok(r) => r[0], Err(v) => v }).collect(); let (th, knee, ratio) = (v[0].clamp(-100., 0.), v[1].clamp(0., 40.), v[2].clamp(1., 20.)); let curve = |x: f32| if x <= th { x } else if x < th + knee { x + (1. / ratio - 1.) * (x - th) * (x - th) / (2. * knee) } else { th + knee + (1. / ratio - 1.) * knee / 2. + (x - th - knee) / ratio }; let make = -curve(0.) * 0.6; let (up, down) = ((-1. / (v[3].clamp(0.0001, 1.) * rate)).exp(), (-1. / (v[4].clamp(0.001, 1.) * rate)).exp());
                        let ahead = (rate * 0.006) as usize; if ring.is_empty() { *ring = vec![[0.; 2]; ahead.max(1)]; } b.two(); if quiet { b.n = 2; } else { *until = pos + (rate * 0.3) as u64; } for i in 0..Q { let x = [b.d[0][i], b.d[1][i]]; let top = x[0].abs().max(x[1].abs()); let db = if top > 1e-5 { 20. * top.log10() } else { -100. }; let want = curve(db) - db; let k = if want < *cut { up } else { down }; *cut = want + (*cut - want) * k; let g = 10f32.powf((*cut + make) / 20.); let o = std::mem::replace(&mut ring[*at], x); *at = (*at + 1) % ring.len(); b.d[0][i] = o[0] * g; b.d[1][i] = o[1] * g; } opts[0] = *cut as f64;
                    }
                    Kind::Pan => match self.dial(&mut knobs[0], t) { Err(p) => pan(&mut b, |_| p), Ok(r) => pan(&mut b, |i| r[i]) },
                    Kind::Place => { let v: [f32; 6] = std::array::from_fn(|i| match self.dial(&mut knobs[i], t) { Ok(r) => r[0], Err(v) => v }); let l: [f32; 9] = match &self.nodes[1] { Some(l) => std::array::from_fn(|i| l.knobs[i].v), None => [0.; 9] }; let (az, g) = place(&v, &l, opts); let old = std::mem::replace(&mut opts[9], g as f64) as f32; pan(&mut b, |_| az / 90.); let old = if *until == 0 { g } else { old }; *until = 1; for c in 0..2 { for (i, v) in b.d[c].iter_mut().enumerate() { *v *= old + (g - old) * i as f32 / Q as f32; } } }
                    Kind::Delay { ring, at, max, room } => { let n = *max + Q + 2; if ring.len() != n { *room = None; *room = Room::take(n * 8); if room.is_none() { *out = OFF; return; } ring.resize(n, [0.; 2]); *at %= n; } if !quiet { *until = pos + n as u64 + Q as u64; } let d = self.dial(&mut knobs[0], t); let c = b.n.max(if quiet { 2 } else { 1 }); for i in 0..Q { ring[*at] = if quiet { [0.; 2] } else { [b.d[0][i], b.d[b.n as usize - 1][i]] }; let s = (match &d { Ok(r) => r[i], Err(v) => *v } * rate).clamp(0., *max as f32); let k = s as usize; let f = s - k as f32; let (x, y) = (ring[(*at + n - k) % n], ring[(*at + n - k - 1) % n]); for c in 0..2 { b.d[c][i] = x[c] + (y[c] - x[c]) * f; } *at = (*at + 1) % n; } b.n = if c > 1 || out.n > 1 { 2 } else { 1 }; if b.n > c { b.d[1] = b.d[0]; } }
                    Kind::Hall(h) => match h { None => b.n = 0, Some(h) => { b.two(); if !quiet { *until = pos + ((h.parts.len() + 2) * PART) as u64; } b.n = 2; h.run(&mut b); } },
                    Kind::Shape(l) => if l.len() > 1 { for c in 0..b.n as usize { for v in &mut b.d[c] { let x = ((v.clamp(-1., 1.) + 1.) * 0.5) * (l.len() - 1) as f32; let k = x as usize; let a = l[k]; *v = a + (l[(k + 1).min(l.len() - 1)] - a) * x.fract(); } } },
                    Kind::Look(l) => l.put(&b), _ => {}
                }
                if b.n > 0 && !matches!(k, Kind::Look(_)) && b.peak() < 1e-7 { b.n = 0; } *out = b;
            }
        }
    }
    fn dirty_knobs(&self, l: &[Knob]) -> bool { l.iter().any(|k| !k.still()) }
    // ---------- de un tirón ----------
    /// Calcula durante ese rato lo que no va al altavoz. Dice si ha acabado.
    pub fn bake(&mut self, ms: u64) -> bool { let t = Instant::now(); while self.baked.len() < self.len { self.step(); let o = &self.nodes[0].as_ref().unwrap().out; let n = (self.len - self.baked.len()).min(Q); let o = if o.n == 0 { &OFF } else { o }; let r = (o.n.max(1) - 1) as usize; for i in 0..n { self.baked.push([o.d[0][i], o.d[r][i]]); } if t.elapsed() > Duration::from_millis(ms) { return self.baked.len() >= self.len; } } true }
    // ---------- lo que se mira ----------
    /// Las últimas `n` muestras de un analizador, o su espectro en decibelios.
    pub fn look(&mut self, i: u32, n: usize, bands: bool, smooth: f32) -> Vec<f32> {
        let pos = self.now(); let n = n.next_power_of_two().clamp(32, 32768); let idle = !self.hot && !self.offline; let Some(Kind::Look(l)) = self.node(i).map(|n| &mut n.kind) else { return vec![] }; let get = |k: usize| if idle || l.ring.is_empty() { 0. } else { l.ring[(l.at + l.ring.len() - n + k) % l.ring.len()] }; if !bands { return (0..n).map(get).collect(); }
        if l.smooth.len() != n / 2 { l.smooth = vec![0.; n / 2]; l.seen = u64::MAX; } if l.seen != pos { let f = Fft::new(n); let mut z = vec![(0., 0.); n]; for k in 0..n { let w = 2. * PI * k as f32 / n as f32; z[f.rev[k] as usize].0 = get(k) * (0.42 - 0.5 * w.cos() + 0.08 * (2. * w).cos()); } f.run(&mut z); l.seen = pos; for (s, z) in l.smooth.iter_mut().zip(&z) { let m = (z.0 * z.0 + z.1 * z.1).sqrt() / n as f32; *s = *s * smooth + m * (1. - smooth); } } l.smooth.iter().map(|v| if *v > 0. { 20. * v.log10() } else { f32::NEG_INFINITY }).collect()
    }
    pub fn reduction(&mut self, i: u32) -> f64 { self.node(i).map_or(0., |n| n.opts[0]) }
    /// Cuánto deja pasar un filtro de cada frecuencia, y cuánto la retrasa.
    pub fn reply(&mut self, i: u32, l: &[f32]) -> Vec<f32> { let (t, rate) = (self.time(), self.rate); let Some(n) = self.node(i) else { return vec![] }; let v: [f32; 4] = std::array::from_fn(|k| n.knobs.get_mut(k).map_or(0., |k| k.at(t))); let c = biquad(n.opts[0] as u8, v, rate).map(|v| v as f64); let f = |hz: f32| { let w = -2. * std::f64::consts::PI * hz as f64 / rate as f64; let at = |a: f64, b: f64, c: f64| (a + b * w.cos() + c * (2. * w).cos(), b * w.sin() + c * (2. * w).sin()); let (p, q) = (at(c[0], c[1], c[2]), at(1., c[3], c[4])); if !(hz >= 0. && hz <= rate / 2.) { return (f32::NAN, f32::NAN); } ((((p.0 * p.0 + p.1 * p.1) / (q.0 * q.0 + q.1 * q.1)).sqrt()) as f32, (p.1.atan2(p.0) - q.1.atan2(q.0)) as f32) }; let r: Vec<_> = l.iter().map(|h| f(*h)).collect(); r.iter().map(|v| v.0).chain(r.iter().map(|v| v.1)).collect() }
    /// Las piezas que hay.
    #[cfg(test)] pub fn many(&self) -> usize { self.count }
}
fn pace(k: &mut [Knob], t: f64) -> f32 { let (r, d) = (k[0].at(t), k[1].at(t)); let v = r * (d / 1200.).exp2(); if v.is_finite() { v.clamp(-1024., 1024.) } else { 0. } }
impl Play {
    /// Dice si le queda algo.
    fn play(&mut self, knobs: &mut [Knob], opts: &[f64; 10], t: f64, rate: f32, span: (usize, usize), out: &mut Bus, m: &Mix) -> bool {
        let Some(r) = &mut self.read else { *out = OFF; return false }; let (len, hz) = (r.clip.len as f64, r.clip.rate as f64); let mut v = pace(knobs, t); if !knobs[0].ins.is_empty() { if let Ok(x) = m.dial(&mut knobs[0], t) { v = x[Q / 2]; } } let step = v as f64 * hz / rate as f64; let stereo = r.clip.chans > 1; out.n = if stereo { 2 } else { 1 };
        let looped = opts[0] != 0.; let (mut a, mut z) = (opts[1] * hz, opts[2] * hz); if !(a >= 0. && z > 0. && a < z) { (a, z) = (0., len); } z = z.min(len); if a >= z { (a, z) = (0., len); } if !self.begun { self.begun = true; if looped { if self.at >= z { self.at = a; } } else if self.at >= len { *out = OFF; return false; } }
        let whole = step == 1. && self.at.fract() == 0. && a.fract() == 0. && z.fract() == 0.; for i in span.0..span.1 {
            if looped { if step >= 0. && self.at >= z { self.at = a + (self.at - z).rem_euclid(z - a); } else if step < 0. && self.at < a { self.at = z - (a - self.at).rem_euclid(z - a); } } else if self.at >= len || self.at < 0. { return false; } if self.left <= 0. { return false; }
            let k = self.at.floor(); let s = if whole { r.get(k as i64) } else { let f = (self.at - k) as f32; let k = k as i64; let mut at = |d: i64| { let mut j = k + d; if looped { if d > 0 && j as f64 >= z { j -= (z - a) as i64; } else if d < 0 && (j as f64) < a && self.left.is_finite() { j = k; } } r.get(if j < 0 { 0 } else { j }) }; let (p, q, s, u) = (at(-1), at(0), at(1), at(2)); std::array::from_fn(|c| { let (p, q, s, u) = (p[c], q[c], s[c], u[c]); q + 0.5 * f * (s - p + f * (2. * p - 5. * q + 4. * s - u + f * (3. * (q - s) + u - p))) }) };
            out.d[0][i] = s[0]; if stereo { out.d[1][i] = s[1]; } self.at += step; self.left -= step.abs(); } true
    }
}
/// Reparte entre los dos lados: -1 todo a la izquierda, 1 todo a la derecha.
fn pan(b: &mut Bus, p: impl Fn(usize) -> f32) { let one = b.n < 2; b.two(); b.n = 2; for i in 0..Q { let p = p(i).clamp(-1., 1.); let x = if one { (p + 1.) / 2. } else if p <= 0. { p + 1. } else { p }; let (r, l) = (x * PI / 2.).sin_cos(); let (a, z) = (b.d[0][i], b.d[1][i]); (b.d[0][i], b.d[1][i]) = if one { (a * l, a * r) } else if p <= 0. { (a + z * l, z * r) } else { (a * l, z + a * r) }; } }
/// De qué lado llega algo puesto en un sitio, en grados, y con cuánta fuerza.
fn place(v: &[f32; 6], l: &[f32; 9], o: &[f64; 10]) -> (f32, f32) {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; let unit = |a: [f32; 3]| { let n = dot(a, a).sqrt(); if n > 0. { a.map(|v| v / n) } else { [0.; 3] } }; let to = [v[0] - l[0], v[1] - l[1], v[2] - l[2]]; let d = dot(to, to).sqrt();
    let s = unit(to); let f = [l[3], l[4], l[5]]; let right = unit(cross(f, [l[6], l[7], l[8]])); let f = unit(f); let up = cross(right, f); let k = dot(s, up); let flat = unit([s[0] - k * up[0], s[1] - k * up[1], s[2] - k * up[2]]); let mut az = if d == 0. || right == [0.; 3] || flat == [0.; 3] { 0. } else { let a = dot(flat, right).clamp(-1., 1.).acos().to_degrees(); let a = if dot(flat, f) < 0. { 360. - a } else { a }; if a <= 270. { 90. - a } else { 450. - a } }; if az < -90. { az = -180. - az; } else if az > 90. { az = 180. - az; }
    let (min, max, roll) = (o[2] as f32, o[3] as f32, o[4] as f32); let g = match o[1] as u8 { 1 => { let (a, z) = (min.min(max), min.max(max)); if a == z { 1. - roll.clamp(0., 1.) } else { 1. - roll.clamp(0., 1.) * (d.clamp(a, z) - a) / (z - a) } } 0 => if min > 0. { min / (min + roll * (d.max(min) - min)) } else { 0. }, _ => if min > 0. { (d.max(min) / min).powf(-roll) } else { 0. } };
    let (inner, outer, low) = (o[5].abs() as f32 / 2., o[6].abs() as f32 / 2., o[7] as f32); let aim = unit([v[3], v[4], v[5]]); let cone = if aim == [0.; 3] || inner >= 180. && outer >= 180. { 1. } else { let a = dot(aim, s.map(|v| -v)).clamp(-1., 1.).acos().to_degrees(); if a <= inner { 1. } else if a >= outer { low } else { let x = (a - inner) / (outer - inner); 1. - x + low * x } }; let g = g * cone; (az, if g.is_finite() { g } else { 0. })
}
/// Los números de un filtro: los que multiplican a lo que entra y a lo que ya salió.
fn biquad(ty: u8, [f, detune, q, gain]: [f32; 4], rate: f32) -> [f32; 5] {
    let f = (f * (detune / 1200.).exp2()).clamp(0., rate / 2.) as f64; let f = if f.is_finite() { f } else { 0. }; let n = f / (rate as f64 / 2.); let (q, gain) = (q as f64, gain as f64); let a = 10f64.powf(gain / 40.); if n >= 1. || n <= 0. { let pass = match ty { 0 => n >= 1., 1 => n <= 0., 2 => return [0.; 5], 3 => return [if n >= 1. { a * a } else { 1. } as f32, 0., 0., 0., 0.], 4 => return [if n <= 0. { a * a } else { 1. } as f32, 0., 0., 0., 0.], _ => true }; return [pass as u8 as f32, 0., 0., 0., 0.]; }
    let (s, c) = (n * std::f64::consts::PI).sin_cos(); let al = s / (2. * if ty < 2 { 10f64.powf(q / 20.) } else { q.max(1e-4) }); let sh = s / 2. * std::f64::consts::SQRT_2; let r = 2. * a.sqrt() * sh;
    let (b0, b1, b2, a0, a1, a2) = match ty { 0 => ((1. - c) / 2., 1. - c, (1. - c) / 2., 1. + al, -2. * c, 1. - al), 1 => ((1. + c) / 2., -1. - c, (1. + c) / 2., 1. + al, -2. * c, 1. - al), 2 => (al, 0., -al, 1. + al, -2. * c, 1. - al), 3 => (a * (a + 1. - (a - 1.) * c + r), 2. * a * (a - 1. - (a + 1.) * c), a * (a + 1. - (a - 1.) * c - r), a + 1. + (a - 1.) * c + r, -2. * (a - 1. + (a + 1.) * c), a + 1. + (a - 1.) * c - r), 4 => (a * (a + 1. + (a - 1.) * c + r), -2. * a * (a - 1. + (a + 1.) * c), a * (a + 1. + (a - 1.) * c - r), a + 1. - (a - 1.) * c + r, 2. * (a - 1. - (a + 1.) * c), a + 1. - (a - 1.) * c - r), 5 => (1. + al * a, -2. * c, 1. - al * a, 1. + al / a, -2. * c, 1. - al / a), 6 => (1., -2. * c, 1., 1. + al, -2. * c, 1. - al), _ => (1. - al, -2. * c, 1. + al, 1. + al, -2. * c, 1. - al) }; [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0].map(|v| if v.is_finite() { v as f32 } else { 0. })
}
impl Look { fn put(&mut self, b: &Bus) { if self.ring.is_empty() { if b.n == 0 { return; } self.room = Room::take(32768 * 4); if self.room.is_none() { return; } self.ring = vec![0.; 32768]; } let r = (b.n.max(1) - 1) as usize; for i in 0..Q { self.ring[self.at] = (b.d[0][i] + b.d[r][i]) * 0.5; self.at = (self.at + 1) % self.ring.len(); } } }
const PART: usize = 512;
fn fft() -> &'static Fft { static F: std::sync::OnceLock<Fft> = std::sync::OnceLock::new(); F.get_or_init(|| Fft::new(PART * 2)) }
impl Hall {
    fn new(c: Arc<Clip>, rate: f32, plain: bool) -> Hall {
        let k = c.rate as f64 / rate as f64; let n = ((c.len as f64 / k) as usize).min(rate as usize * 12); let room = Room::take(n * 32); let n = if room.is_some() { n } else { 0 }; let mut r = Reader::new(c.clone()); let mut l: Vec<[f32; 2]> = (0..n).map(|i| r.get((i as f64 * k) as i64)).collect(); let two = c.chans > 1; if !plain && n > 0 { let e: f64 = l.iter().map(|s| s[0] as f64 * s[0] as f64 + if two { s[1] as f64 * s[1] as f64 } else { 0. }).sum(); let p = (e / (n * if two { 2 } else { 1 }) as f64).sqrt().max(0.000125); let g = (0.00125 / p * 44100. / rate as f64) as f32; for s in &mut l { s[0] *= g; s[1] *= g; } }
        let parts = l.chunks(PART).map(|p| { let mut z = vec![(0., 0.); PART * 2]; for (i, s) in p.iter().enumerate() { z[fft().rev[i] as usize] = (s[0], s[1]); } fft().run(&mut z); halves(&z) }).collect(); Hall { parts, _room: room, past: VecDeque::new(), inp: vec![], tail: vec![(0., 0.); PART], out: VecDeque::from(vec![(0., 0.); PART]) }
    }
    fn run(&mut self, b: &mut Bus) {
        for i in 0..Q { self.inp.push((b.d[0][i], b.d[1][i])); } if self.inp.len() == PART {
            let f = fft(); const N: usize = PART * 2; let mut z = vec![(0., 0.); N]; for (i, s) in self.inp.drain(..).enumerate() { z[f.rev[i] as usize] = s; } f.run(&mut z); self.past.push_front(halves(&z)); self.past.truncate(self.parts.len().max(1)); let mut y = [vec![0f32; PART + 1], vec![0f32; PART + 1], vec![0f32; PART + 1], vec![0f32; PART + 1]];
            for (x, h) in self.past.iter().zip(&self.parts) { for c in [0, 2] { let (re, im) = y[c..c + 2].split_at_mut(1); for ((((re, im), (a, b)), p), q) in re[0].iter_mut().zip(im[0].iter_mut()).zip(x[c].iter().zip(&x[c + 1])).zip(&h[c]).zip(&h[c + 1]) { *re += a * p - b * q; *im += a * q + b * p; } } }
            // De vuelta: izquierda en la parte real, derecha en la otra. Conjugando a la entrada y a la salida, sirve la misma transformada.
            let mut z = vec![(0., 0.); N]; for k in 0..N { let (j, s) = if k <= PART { (k, 1.) } else { (N - k, -1.) }; let (lr, li, rr, ri) = (y[0][j], y[1][j] * s, y[2][j], y[3][j] * s); z[f.rev[k] as usize] = (lr - ri, -(li + rr)); } f.run(&mut z); let g = 1. / N as f32; for i in 0..PART { let v = (z[i].0 * g, -z[i].1 * g); self.out.push_back((v.0 + self.tail[i].0, v.1 + self.tail[i].1)); self.tail[i] = (z[PART + i].0 * g, -z[PART + i].1 * g); }
        }
        for i in 0..Q { let v = self.out.pop_front().unwrap_or((0., 0.)); b.d[0][i] = v.0; b.d[1][i] = v.1; }
    }
}
/// Los dos canales iban juntos, uno en cada parte del número: los separa. Parte real y la otra del izquierdo, y las del derecho.
fn halves(z: &[(f32, f32)]) -> [Vec<f32>; 4] { let n = z.len(); let mut o = [vec![], vec![], vec![], vec![]]; for k in 0..=n / 2 { let (a, b) = (z[k], z[(n - k) % n]); o[0].push((a.0 + b.0) / 2.); o[1].push((a.1 - b.1) / 2.); o[2].push((a.1 + b.1) / 2.); o[3].push((b.0 - a.0) / 2.); } o }
/// La onda de un oscilador a medida: 2048 puntos de una vuelta, de cuánto lleva de cada múltiplo.
pub fn wave(re: &[f32], im: &[f32], plain: bool) -> Vec<f32> { const N: usize = 2048; let f = Fft::new(N); let mut z = vec![(0., 0.); N]; for k in 1..re.len().min(im.len()).min(N / 2) { z[f.rev[k] as usize] = (re[k], -im[k]); } f.run(&mut z); let mut l: Vec<f32> = z.iter().map(|v| if v.0.is_finite() { v.0 } else { 0. }).collect(); let top = l.iter().fold(0f32, |m, v| m.max(v.abs())); if !plain && top > 0. { for v in &mut l { *v /= top; } } l.push(l[0]); l }

// ---------- el sonido de un `<audio>` que pasa por aquí ----------
static ROADS: Mutex<Option<HashMap<u32, (Weak<Shared>, u32)>>> = Mutex::new(None);
/// Desde ahora, lo que suene en el reproductor `no` sale por esa pieza.
pub fn road(no: u32, s: &Arc<Shared>, i: u32, v: f32, hide: bool) { if let Some(Kind::Media { no: n, mute, vol, .. }) = s.lock().node(i).map(|n| &mut n.kind) { (*n, *mute, *vol) = (no, hide, v); } ROADS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(no, (Arc::downgrade(s), i)); }
/// La página no puede oír lo de ese reproductor, o ya sí.
pub fn veil(no: u32, hide: bool) { let r = ROADS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|r| r.get(&no).cloned()); if let Some((s, i)) = r && let Some(s) = s.upgrade() && let Some(Kind::Media { mute, .. }) = s.lock().node(i).map(|n| &mut n.kind) { *mute = hide; } }
/// ¿Va por aquí lo de este reproductor? Si es así, se queda con ello.
pub fn took(m: &Out) -> bool {
    let no = match m { Out::Sound((n, ..)) | Out::Level((n, _)) | Out::Hush(n) => *n, _ => return false }; let r = ROADS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|r| r.get(&no).cloned()); let Some((s, i)) = r else { return false }; let Some(s) = s.upgrade() else { return true };
    { let mut g = s.lock(); let Some(Kind::Media { wait, rate, turn, eaten, vol, .. }) = g.node(i).map(|n| &mut n.kind) else { return true }; match m { Out::Sound((_, t, r, pcm)) => { if *t != *turn { wait.clear(); (*turn, *eaten) = (*t, 0.); } *rate = *r; if wait.len() < *r as usize * 3 { wait.extend(pcm.chunks_exact(4).map(|c| [i16::from_le_bytes([c[0], c[1]]) as f32 / 32768., i16::from_le_bytes([c[2], c[3]]) as f32 / 32768.])); } } Out::Level((_, v)) => if *v >= 0. { *vol = *v; } else if let Some(r) = &mut *ROADS.lock().unwrap_or_else(|e| e.into_inner()) { r.remove(&no); }, _ => { wait.clear(); *eaten = 0.; } } } s.poke(); true
}
