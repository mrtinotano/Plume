//! Reproductor de vídeo y sonido. La página dice qué quiere (`Player`); un hilo por reproductor descifra y prepara las imágenes, y el sonido, cuando lo hay, marca la hora.
use crate::h264::{self, Pic};
use crate::mix;
use crate::mp4::{self, Code, Feed, Got, Sample};
use crate::sound::{self, Say};
use crate::wire::Out;
use crate::{tone, wire};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Alto de la barra de mandos, y dónde empieza y acaba en ella la línea del tiempo.
pub const BAR: f32 = 40.; pub fn track(w: f32, s: f32) -> (f32, f32) { (128. * s, w - 44. * s) }
/// Qué sabemos reproducir. Lo que no, se dice, y las webs buscan otro formato. `fast`: también si es demasiado para este equipo.
pub fn can(mime: &str, fast: bool) -> u8 {
    let mut p = mime.split(';'); let t = p.next().unwrap_or("").trim().to_ascii_lowercase(); let has = |c: &str| mime.split_once("codecs").is_none_or(|x| { let l: Vec<_> = x.1.trim_start_matches([' ', '=']).trim_matches(['"', '\'', ' ']).split(',').map(|s| s.trim().to_ascii_lowercase()).collect(); l.iter().all(|x| x == c) }); let sure = 1 + mime.contains("codecs") as u8;
    match &t[..] { "audio/mpeg" | "audio/mp3" | "audio/x-mp3" => return if has("mp3") { 2 } else { 0 }, "audio/ogg" | "application/ogg" => return if has("vorbis") { sure } else { 0 }, "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/x-pn-wav" => return if has("1") { sure } else { 0 }, _ => {} } if !matches!(&t[..], "video/mp4" | "audio/mp4" | "audio/x-m4a" | "video/x-m4v" | "audio/m4a" | "video/quicktime") { return 0; } let (mut sure, mut dot) = (1, 1.); let mut n = [0f64; 3];
    for a in p { let Some((k, v)) = a.split_once('=') else { continue }; let v = v.trim().trim_matches(['"', '\'']); match k.trim().to_ascii_lowercase().as_str() {
        "codecs" => for c in v.split(',').map(str::trim) { let l = c.to_ascii_lowercase(); let h = |i: usize| l.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0); let ok = match l.split('.').next().unwrap_or("") { "avc1" | "avc3" => l.len() < 11 || matches!(h(5), 66 | 77 | 88 | 100) && h(9) <= 52, "mp4a" => matches!(&l[..], "mp4a" | "mp4a.40.2" | "mp4a.40.5" | "mp4a.40.29" | "mp4a.40.02" | "mp4a.40.05" | "mp4a.67"), _ => false }; if !ok { return 0; } sure = 2; },
        "width" => n[0] = v.parse().unwrap_or(0.), "height" => n[1] = v.parse().unwrap_or(0.), "framerate" => n[2] = v.split_once('/').map_or(v.parse().ok(), |(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).unwrap_or(0.), "eotf" if v != "bt709" => return 0, "cryptoblockformat" => return 0, "channels" => dot = v.parse().unwrap_or(1.), _ => {} } }
    if fast && (n[0] * n[1] * n[2].max(24.) > 1920. * 1088. * 31. || n[0] > 1920. || n[1] > 1920. || n[2] > 61.) || dot > 8. { 0 } else { sure }
}
/// Una imagen lista para enseñar.
pub struct Frame { pts: f64, end: f64, w: i32, h: i32, pub px: Vec<u32>, pic: Arc<Pic> }
type Kind = (Arc<Code>, (u32, u32));
/// Lo que hay guardado de la imagen (0) o del sonido (1), en el orden en que se descifra.
#[derive(Default)] struct Lane { on: bool, /** cuartos de vuelta con los que se enseña */ turn: u8, list: Vec<Sample>, codes: Vec<Kind> }
#[cfg(test)] pub static BROKE: AtomicU32 = AtomicU32::new(0);
const NEAR: f64 = 0.1; const MB: u64 = 1 << 20;
impl Lane {
    fn put(&mut self, new: Vec<Sample>, video: bool) {
        let (Some(a), Some(z)) = (new.first(), new.last()) else { return }; let (a, z) = (a.dts - 0.001, z.dts + z.dur as f64 - 0.001); let i = self.list.partition_point(|s| s.dts < a); let mut j = i + self.list[i..].partition_point(|s| s.dts < z);
        if j > i && video { while self.list.get(j).is_some_and(|s| !s.key) { j += 1; } } self.list.splice(i..j, new);   // lo que se apoyaba en una imagen sustituida ya no se puede descifrar
    }
    fn cut(&mut self, a: f64, b: f64, video: bool) { let mut lost = false; self.list.retain(|s| { let gone = s.pts() >= a - 0.001 && s.pts() < b; if s.key { lost = gone; } else if gone && video { lost = true; } !(gone || lost && video) }); }
    /// El trozo que toca a esa hora.
    fn find(&self, t: f64) -> Option<usize> { let i = self.list.partition_point(|s| s.dts <= t + 0.001); if i > 0 && t < self.list[i - 1].dts + self.list[i - 1].dur as f64 + NEAR { Some(i - 1) } else if self.list.get(i).is_some_and(|s| s.dts < t + 0.25) { Some(i) } else { None } }
    fn last(&self) -> f64 { self.list.iter().rev().take(8).map(|s| s.end()).fold(0., f64::max) }
    fn bytes(&self) -> usize { self.list.iter().map(|s| s.len as usize).sum() }
}
/// Un archivo de vídeo que se va pidiendo por trozos de un mega, solo los que hacen falta.
#[derive(Default)] struct File { size: u64, parts: HashMap<u64, Arc<Vec<u8>>>, asked: bool, at: u64, known: bool, feed: Option<(tone::Any, u64)>, bad: u8 }
impl File {
    fn read(&self, at: u64, n: usize) -> Result<Vec<u8>, u64> { let mut o = Vec::with_capacity(n.min(1 << 24)); let mut p = at; let end = at + n as u64; while p < end { let k = p / MB; let Some(c) = self.parts.get(&k) else { return Err(k) }; let i = (p % MB) as usize; let s = c.get(i..c.len().min(i + (end - p) as usize)).filter(|s| !s.is_empty()).ok_or(u64::MAX)?; o.extend_from_slice(s); p += s.len() as u64; } Ok(o) }
    fn has(&self, s: &Sample) -> bool { (s.at / MB..=(s.at + (s.len as u64).max(1) - 1) / MB).all(|k| self.parts.contains_key(&k)) }
}
#[derive(Default)] pub struct State {
    lanes: [Lane; 2], play: bool, base: f64, since: Option<Instant>, rate: f64, seen: bool, fit: (i32, i32), /** cambia al saltar a otro sitio: lo anterior ya no vale */ turn: u32, /** lo mismo, solo para el sonido, que también se corta al parar */ tone: u32, /** ya hay una imagen de donde se ha saltado */ fresh: bool, picked: bool,
    shown: Option<Frame>, queue: VecDeque<Frame>, spare: Vec<Vec<u32>>, dur: f64, done: bool, err: u8, dead: bool, /** se ha quedado sin nada que poner */ dry: bool, file: Option<File>, ver: u32, count: [u32; 2],
}
type Core = (Mutex<State>, Condvar);
/// Reproductores en marcha en este proceso; a partir de 75 no se pone ninguno más.
static LIVE: AtomicU32 = AtomicU32::new(0);
/// Un turno para descifrar imagen: solo unos pocos a la vez, para que una página llena de vídeos no se quede con todo el equipo.
struct Turn; static BUSY: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
impl Turn { fn take() -> Turn { let most = std::thread::available_parallelism().map_or(1, |n| (n.get() / 4).clamp(1, 3)); let mut n = BUSY.0.lock().unwrap_or_else(|e| e.into_inner()); while *n >= most { n = BUSY.1.wait(n).unwrap_or_else(|e| e.into_inner()); } *n += 1; Turn } }
impl Drop for Turn { fn drop(&mut self) { *BUSY.0.lock().unwrap_or_else(|e| e.into_inner()) -= 1; BUSY.1.notify_one(); } }
fn lock(c: &Core) -> MutexGuard<'_, State> { c.0.lock().unwrap_or_else(|e| e.into_inner()) }
impl State {
    fn last(&self) -> f64 { if self.done { self.lanes.iter().filter(|l| l.on).map(Lane::last).fold(0., f64::max) } else if self.dur.is_finite() && self.dur > 0. { self.dur } else { f64::INFINITY } }
    fn now(&self) -> f64 { match self.since { Some(s) => (self.base + s.elapsed().as_secs_f64() * self.rate).min(self.last()), None => self.base } }
    fn here(&self, s: &Sample) -> bool { s.data.is_some() || self.file.as_ref().is_some_and(|f| f.has(s)) }
    fn read(&self, s: &Sample) -> Option<Vec<u8>> { match &s.data { Some(_) => s.bytes().map(Into::into), None => self.file.as_ref()?.read(s.at, s.len as usize).ok() } }
    /// Hasta qué hora hay de todo sin saltos (como mucho, hasta `far`). Infinito: hasta el final.
    fn reach(&self, k: usize, t: f64, far: f64) -> f64 {
        let l = &self.lanes[k]; if !l.on || self.done && l.list.last().is_none_or(|s| t >= s.dts) { return f64::INFINITY; } let Some(mut i) = l.find(t) else { return t }; let mut e = t;
        loop { let s = &l.list[i]; if !self.here(s) { return e; } e = e.max(s.dts + s.dur as f64); if e > far { return e; } i += 1; match l.list.get(i) { None => return if self.done { f64::INFINITY } else { e }, Some(s) if s.dts > e + NEAR => return e, _ => {} } }
    }
    fn ahead(&self, t: f64, far: f64) -> f64 { (0..2).map(|k| self.reach(k, t, t + far)).fold(f64::INFINITY, f64::min) - t }
    fn ranges(&self, k: usize) -> Vec<(f64, f64)> { let mut o: Vec<(f64, f64)> = vec![]; let mut e = f64::MIN; for s in &self.lanes[k].list { if !self.here(s) { e = f64::MIN; continue; } match o.last_mut().filter(|_| s.dts <= e + NEAR) { Some(r) => r.1 = r.1.max(s.end()), None => o.push((s.pts().max(0.), s.end())) } e = s.dts + s.dur as f64; } o }
    fn stop(&mut self) { self.base = self.now(); self.since = None; self.tone += 1; }
    fn jump(&mut self, t: f64) { self.stop(); self.base = t; self.turn += 1; self.fresh = false; self.picked = false; self.dry = false; for f in self.queue.drain(..) { if self.spare.len() < 3 { self.spare.push(f.px); } } }
}

/// Por dónde sale el sonido: hacia la ventana, o al altavoz si esto ya es la ventana.
#[derive(Clone)] pub struct Voice(Option<wire::Way>);
impl Voice { pub fn new() -> Voice { Voice(wire::way()) } /** salvo lo que se lleva el mezclador de la página */ pub fn say(&self, m: Out) { if !mix::took(&m) { self.raw(m); } } fn raw(&self, m: Out) { match &self.0 { Some(w) => w.say(m), None => sound::say(Say::Word(0, m)) } } }
/// Quien descifra las imágenes: qué toca ahora, y las que esperan su turno, porque se descifran en otro orden del que se enseñan.
#[derive(Default)] struct Eye { dec: h264::Dec, nal: usize, code: Option<u16>, next: Option<f64>, hold: Vec<(f64, f64, Arc<Pic>)>, sour: u32 }
#[derive(Default)] struct Ear { dec: Option<tone::Dec>, code: Option<u16>, next: Option<f64>, tone: u32, /** hora de la primera muestra de esta tanda, y hasta dónde se ha mandado */ zero: f64, sent: f64, skip: f64, /** trozos que solo se descifran para que salga bien el que viene */ prime: usize, slow: Slow }
enum Job { Rest(Option<Duration>), Eye(Vec<u8>, f64, f64, Option<Arc<Code>>, bool), Ear(Vec<u8>, f64, f64, Option<Arc<Code>>) }
const LEAD: f64 = 0.4;
fn work(core: Arc<Core>, no: u32, out: Voice) {
    let (mut eye, mut ear, mut turn, mut seen, mut last) = (Eye::default(), Ear { tone: u32::MAX, ..Default::default() }, u32::MAX, false, (0, 0)); let mut g = lock(&core);
    loop {
        if g.dead { drop(g); out.say(Out::Hush(no)); out.say(Out::Level((no, -1.))); sound::forget(no); return; } if g.turn != turn { turn = g.turn; eye.next = None; seen = g.seen; } if g.tone != ear.tone { ear.tone = g.tone; ear.next = None; drop(g); out.say(Out::Hush(no)); g = lock(&core); continue; } if g.seen != seen { seen = g.seen; eye.next = None; if seen { g.queue.clear(); g.fresh = false; g.picked = false; } }
        if let Some((t, n, at)) = sound::heard(no).filter(|h| h.0 == ear.tone && (h.0, h.1) != last) { last = (t, n); if g.since.is_some() && ear.dec.is_some() { let r = ear.dec.as_ref().unwrap().rate as f64; let real = ear.zero + n as f64 / r * g.rate + at.elapsed().as_secs_f64() * g.rate; let off = real - g.now(); let step = if off.abs() > 0.05 { off } else { off * 0.1 }; g.base += step; } }
        // El reloj solo corre si hay de todo.
        let now = g.now(); let end = now >= g.last() - 0.001; if g.since.is_some() && (!g.play || !end && g.ahead(now, 0.1) < 0.02) { g.stop(); g.dry = g.play; } let on = [g.lanes[0].on, g.lanes[1].on];
        if g.play && g.since.is_none() && (on[0] || on[1]) && !end && g.ahead(now, 1.) >= if g.dry { 0.6 } else { 0.1 } && (!g.seen || !on[0] || g.fresh || g.reach(0, now, now) == f64::INFINITY) { g.since = Some(Instant::now()); g.dry = false; }
        match step(&mut g, &mut eye, &mut ear, now) {
            Job::Rest(d) => g = match d { Some(d) => core.1.wait_timeout(g, d).unwrap_or_else(|e| e.into_inner()).0, None => core.1.wait(g).unwrap_or_else(|e| e.into_inner()) },
            Job::Ear(b, dts, end, code) => {
                let speed = g.rate; drop(g); if let Some(c) = code { ear.dec = tone::Dec::new(&c); ear.slow = Slow::default(); }
                ear.sent = ear.sent.max(end); if let Some(d) = &mut ear.dec { let r = d.rate as f64; let mut v = d.frame(&b).unwrap_or_else(|_| vec![[0.; 2]; ((end - dts) * r).round().clamp(0., 1e5) as usize]); let from = ((ear.skip - dts) * r).round().clamp(0., v.len() as f64) as usize; v.drain(..from); if ear.prime > 0 { v.clear(); ear.prime -= 1; } let rate = d.rate;  if speed != 1. { v = ear.slow.push(&v, rate, speed as f32); } if !v.is_empty() { out.say(Out::Sound((no, ear.tone, rate, v.iter().flatten().flat_map(|x| ((x * 32767.).clamp(-32768., 32767.) as i16).to_le_bytes()).collect()))); } } g = lock(&core);
            }
            Job::Eye(b, pts, end, code, skim) => {
                let (fit, px, k) = (g.fit, g.spare.pop(), g.lanes[0].turn); drop(g); if let Some(c) = code { eye.dec.finish(); eye.dec.reset(); eye.dec.out.clear(); if let Code::Avc(n, sets) = &*c { for s in sets { let _ = eye.dec.nal(s); } eye.nal = *n; } }
                let (mut at, mut ok) = (0, true); let n = eye.nal; if !skim { let _turn = Turn::take(); while let Some(h) = b.get(at..at + n) { let l = h.iter().fold(0usize, |a, x| a << 8 | *x as usize); at += n; let Some(x) = at.checked_add(l).and_then(|e| b.get(at..e)) else { break }; at += l; ok &= eye.dec.nal(x).is_ok(); } eye.dec.finish(); let l = std::mem::take(&mut eye.dec.out); ok &= !l.is_empty(); if let Some(p) = l.into_iter().last() { eye.hold.push((pts, end, if k > 0 { Arc::new(p.turned(k)) } else { p })); } }
                g = lock(&core); if g.turn != turn { continue; } if !skim { g.count[0] += 1; eye.sour = if ok { 0 } else { eye.sour + 1 }; if eye.sour > 90 { g.err = 3; } } else { g.count[0] += 1; g.count[1] += 1; } if let Some(p) = px { g.spare.push(p); }
                // Se puede enseñar una imagen cuando ninguna de las que faltan va antes.
                let next = eye.next.unwrap_or(f64::MAX); let i = g.lanes[0].list.partition_point(|s| s.dts < next - 0.0005); let bound = g.lanes[0].list[i..].iter().take(20).take_while(|s| s.dts < next + 1.).map(|s| s.pts()).fold(f64::INFINITY, f64::min);
                loop {
                    let Some(k) = (0..eye.hold.len()).min_by(|a, b| eye.hold[*a].0.total_cmp(&eye.hold[*b].0)).filter(|&k| eye.hold[k].0 < bound - 0.0005) else { break }; let (pts, end, pic) = eye.hold.swap_remove(k); let now = g.now(); if end <= now + 0.001 && !(bound == f64::INFINITY && eye.hold.is_empty()) { if g.fresh { g.count[1] += 1; } continue; }
                    let mut px = g.spare.pop().unwrap_or_default(); drop(g); { let _turn = Turn::take(); paint(&pic, fit.0, fit.1, &mut px); } g = lock(&core); if g.turn != turn { break; } g.queue.push_back(Frame { pts, end, w: fit.0, h: fit.1, px, pic }); g.fresh = true;
                }
            }
        }
    }
}
/// Qué hacer ahora: el sonido va primero, porque un corte se nota más que una imagen de menos.
fn step(g: &mut State, eye: &mut Eye, ear: &mut Ear, now: f64) -> Job {
    let mut rest = if g.play { Some(Duration::from_millis(15)) } else { None };
    if g.lanes[1].on && g.play && g.since.is_some() {
        if ear.next.is_none() { if let Some(i) = g.lanes[1].find(now) { let l = &g.lanes[1].list; let most = g.lanes[1].codes.get(l[i].code as usize).map_or(1, |c| tone::lead(&c.0)); let mut j = i; while j > 0 && i - j < most && l[j - 1].end() > l[j].dts - 0.01 && g.here(&l[j - 1]) { j -= 1; } (ear.next, ear.prime, ear.skip, ear.zero, ear.sent) = (Some(l[j].dts), i - j, now, now.max(l[i].dts), now); ear.code = None; } }
        if let Some(n) = ear.next.filter(|_| ear.sent < now + LEAD * g.rate) { let l = &g.lanes[1]; let i = l.list.partition_point(|s| s.dts + (s.dur as f64 * 0.5).min(0.002) < n); if let Some(s) = l.list.get(i) { if s.dts > n + 0.3 { if s.dts < now + 0.3 { ear.next = None; g.tone += 1; } } else if let Some(b) = g.read(s) { let code = (ear.code != Some(s.code)).then(|| l.codes.get(s.code as usize).map(|c| c.0.clone())).flatten(); ear.code = Some(s.code); let (dts, end) = (s.dts, s.dts + s.dur as f64); ear.next = Some(end); return Job::Ear(b, dts, end, code); } } }
    }
    if g.lanes[0].on && g.seen && g.queue.len() < 3 {
        let l = &g.lanes[0]; if eye.next.is_none() { if let Some(i) = l.find(now) { if let Some(k) = (0..=i).rev().find(|&k| l.list[k].key && l.list[k].pts() <= now + 0.02).or_else(|| (0..l.list.len()).skip(i.saturating_sub(32)).take(64).find(|&k| l.list[k].key)) { eye.next = Some(l.list[k].dts); eye.hold.clear(); eye.code = None; } } else if g.done && !l.list.is_empty() && now >= l.last() - 0.01 { eye.next = l.list.iter().rev().find(|s| s.key).map(|s| s.dts); eye.hold.clear(); eye.code = None; } }
        if let Some(n) = eye.next { let mut i = l.list.partition_point(|s| s.dts < n - 0.0005); let hole = l.list.get(i).is_some_and(|s| s.dts > n + 0.05);
            if hole { i = (i..l.list.len()).find(|&k| l.list[k].key).unwrap_or(usize::MAX); } else if g.since.is_some() && l.list.get(i).is_some_and(|s| s.end() < now - 0.7) { i = (i..l.list.len()).take_while(|&k| l.list[k].dts < now).filter(|&k| l.list[k].key).last().unwrap_or(i); }   // va muy tarde: salta a la última imagen que se vale sola
            if let Some(s) = l.list.get(i).filter(|s| s.dts < now + 5.) { if let Some(b) = g.read(s) { let code = (eye.code != Some(s.code)).then(|| l.codes.get(s.code as usize).map(|c| c.0.clone())).flatten(); eye.code = Some(s.code); let (pts, end) = (s.pts(), s.end()); let late = g.since.is_some() && end < now - 0.12 && !s.key && b.get(eye.nal).is_some_and(|x| x & 0x60 == 0); eye.next = Some(s.dts + s.dur as f64); return Job::Eye(b, pts, end, code, late); } } }
        if !g.fresh && rest.is_none() { rest = Some(Duration::from_millis(100)); }
    } Job::Rest(rest)
}

/// Sonido más rápido o más lento sin cambiar la voz: se parte en trocitos y se empalman por donde más se parecen.
#[derive(Default)] struct Slow { inp: Vec<[f32; 2]>, prev: Vec<[f32; 2]>, pos: f64 }
impl Slow {
    fn push(&mut self, v: &[[f32; 2]], rate: u32, speed: f32) -> Vec<[f32; 2]> {
        self.inp.extend_from_slice(v); let h = rate as usize / 60; let near = rate as usize / 120; let mut o = vec![]; if self.prev.is_empty() { self.prev = vec![[0.; 2]; h]; }
        while self.inp.len() >= self.pos as usize + near + 2 * h { let p = self.pos as usize; let like = |d: usize| { let (mut s, mut e) = (0f32, 1e-6f32); for i in (0..h).step_by(4) { let (a, b) = (self.prev[i], self.inp[p + d + i]); let (a, b) = (a[0] + a[1], b[0] + b[1]); s += a * b; e += b * b; } s / e.sqrt() }; let d = (0..near).step_by(4).max_by(|a, b| like(*a).total_cmp(&like(*b))).unwrap_or(0);
            for i in 0..h { let w = i as f32 / h as f32; o.push([0, 1].map(|c| self.prev[i][c] * (1. - w) + self.inp[p + d + i][c] * w)); } self.prev.copy_from_slice(&self.inp[p + d + h..p + d + 2 * h]); self.pos += h as f64 * speed as f64; }
        let n = (self.pos as usize).min(self.inp.len()); self.inp.drain(..n); self.pos -= n as f64; o
    }
}

/// Pasa una imagen a los puntos de la pantalla, a ese tamaño.
pub fn paint(p: &Pic, w: i32, h: i32, o: &mut Vec<u32>) {
    let (w, h) = (w.max(0) as usize, h.max(0) as usize); o.resize(w * h, 0); if w == 0 || h == 0 || w * h > 40_000_000 || p.w == 0 { o.clear(); return; }
    // De cada punto de destino, entre qué dos de la imagen cae y cuánto de cada uno (en 128 partes).
    let map = |n: usize, m: usize| (0..n).map(|x| { let v = (((x as f64 + 0.5) * m as f64 / n as f64 - 0.5).max(0.) * 128.) as usize; let i = (v / 128).min(m - 1); (i as u32, if i + 1 < m { (v % 128) as u16 } else { 0 }) }).collect::<Vec<(u32, u16)>>();
    let (cw, ch) = (p.w.div_ceil(2), p.h.div_ceil(2)); let (mx, my, cx, cy) = (map(w, p.w), map(h, p.h), map(w, cw), map(h, ch)); let mut rows = [vec![0u8; p.w + 1], vec![0u8; cw + 1], vec![0u8; cw + 1]]; let mut line = [vec![0u8; w], vec![0u8; w], vec![0u8; w]];
    let (r, g, b, k, z) = { let bt709 = p.matrix == 1 || p.matrix != 5 && p.matrix != 6 && p.matrix != 4 && p.h > 576; let (kr, kb) = if bt709 { (0.2126, 0.0722) } else { (0.299, 0.114) }; let (s, c) = if p.full { (1., 1.) } else { (255. / 219., 255. / 224.) }; let f = |v: f64| (v * 64.).round() as i16; let kg = 1. - kr - kb; (f(2. * (1. - kr) * c), [f(2. * (1. - kb) * kb / kg * c), f(2. * (1. - kr) * kr / kg * c)], f(2. * (1. - kb) * c), f(s), if p.full { 0i16 } else { 16 }) };
    for (y, d) in o.chunks_exact_mut(w).enumerate() {
        for c in 0..3 { let (m, (sx, sy, n), st) = if c == 0 { (my[y], (p.at.0, p.at.1, p.w), p.stride) } else { (cy[y], (p.at.0 / 2, p.at.1 / 2, cw), p.stride / 2) }; let at = |r: usize| { let i = (sy + r) * st + sx; &p.px[c][i..i + n] }; let a = at(m.0 as usize); let q = &mut rows[c]; if m.1 == 0 { q[..n].copy_from_slice(a); } else { let b = at(m.0 as usize + 1); let f = m.1; for ((q, a), b) in q[..n].iter_mut().zip(a).zip(b) { *q = ((*a as u16 * (128 - f) + *b as u16 * f + 64) >> 7) as u8; } } q[n] = q[n - 1];
            if n == w { line[c].copy_from_slice(&q[..w]); } else { for (l, (i, f)) in line[c].iter_mut().zip(if c == 0 { &mx } else { &cx }) { let i = *i as usize; *l = ((q[i] as u16 * (128 - f) + q[i + 1] as u16 * f + 64) >> 7) as u8; } } }
        let [ly, lu, lv] = &line; for (((d, y), u), v) in d.iter_mut().zip(ly).zip(lu).zip(lv) { let (y, u, v) = ((*y as i16 - z) as i32 * k as i32 + 32, *u as i32 - 128, *v as i32 - 128); let f = |x: i32| (x >> 6).clamp(0, 255) as u32; *d = 0xFF00_0000 | f(y + r as i32 * v) << 16 | f(y - g[0] as i32 * u - g[1] as i32 * v) << 8 | f(y + b as i32 * u); }
    }
}

/// Un número para cada cosa que suena en este proceso.
pub fn number() -> u32 { static NO: AtomicU32 = AtomicU32::new(1); NO.fetch_add(1, Ordering::Relaxed) }
/// Un `<video>` o un `<audio>`, visto desde la página.
pub struct Player { core: Arc<Core>, pub no: u32, out: Voice, born: bool, /** lo que se está poniendo */ pub src: String, /** 0 nada, 1 un archivo, 2 lo que le dé un script */ pub kind: u8, feeds: Vec<(Feed, Vec<(usize, u16)>, [bool; 2])>, pub paused: bool, pub ended: bool, pub seeking: bool, pub ready: u8, pub err: u8, pub vol: f64, pub muted: bool, pub rate: f64, pub again: bool, /** ya ha empezado alguna vez, o lo ha parado alguien: `autoplay` no cuenta */ pub touched: bool, /** cuándo lo ha copiado un guion a un lienzo */ pub used: Option<Instant>, going: bool, loaded: bool, told: Option<Instant>, pub size: (u32, u32), pub news: Vec<&'static str>, ver: u32, /** la página puede oír lo que suena: es de su sitio, o el suyo ha dado permiso; con un solo trozo que no, ya no */ pub clean: bool }
impl Drop for Player { fn drop(&mut self) { lock(&self.core).dead = true; self.core.1.notify_all(); } }
impl Player {
    pub fn new() -> Player { let core = Arc::new((Mutex::new(State { rate: 1., dur: f64::NAN, ..Default::default() }), Condvar::new())); Player { core, no: number(), out: Voice::new(), born: false, src: String::new(), kind: 0, feeds: vec![], paused: true, ended: false, seeking: false, ready: 0, err: 0, vol: 1., muted: false, rate: 1., again: false, touched: false, used: None, going: false, loaded: false, told: None, size: (0, 0), news: vec![], ver: 0, clean: true } }
    fn act<T>(&self, f: impl FnOnce(&mut State) -> T) -> T { let r = f(&mut lock(&self.core)); self.core.1.notify_all(); r }
    /// Olvida lo que hubiera y empieza con otra cosa.
    pub fn load(&mut self, src: &str, kind: u8) {
        self.act(|g| *g = State { rate: g.rate, dur: f64::NAN, turn: g.turn + 1, tone: g.tone + 1, ver: g.ver + 1, seen: g.seen, fit: g.fit, file: (kind == 1).then(File::default), done: kind == 1, ..Default::default() });
        if self.kind != 0 { self.news.push("emptied"); } (self.src, self.kind, self.ended, self.seeking, self.ready, self.err, self.going, self.loaded, self.size) = (src.into(), kind, false, false, 0, 0, false, false, (0, 0)); self.feeds.clear(); self.clear(true); if kind != 0 { self.news.push("loadstart"); if !self.paused { self.act(|g| g.play = true); } }
    }
    fn wake(&mut self) { if !self.born && self.err == 0 { if LIVE.fetch_add(1, Ordering::Relaxed) >= 75 { LIVE.fetch_sub(1, Ordering::Relaxed); self.fail(); return; } let (c, no, out) = (self.core.clone(), self.no, self.out.clone()); let level = self.level(); self.out.say(Out::Level((no, level))); self.born = std::thread::Builder::new().stack_size(1 << 20).spawn(move || { let c2 = c.clone(); if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(c, no, out))).is_err() { #[cfg(test)] BROKE.fetch_add(1, Ordering::Relaxed); let mut g = lock(&c2); g.err = 3; g.since = None; } LIVE.fetch_sub(1, Ordering::Relaxed); }).is_ok(); if !self.born { LIVE.fetch_sub(1, Ordering::Relaxed); } } }
    fn level(&self) -> f32 { if self.muted { 0. } else { (self.vol * self.vol) as f32 } }
    pub fn clear(&mut self, on: bool) { if self.clean != on { self.clean = on; mix::veil(self.no, !on); } }
    /// Lo que suene desde ahora sale por esa pieza de un mezclador.
    pub fn divert(&self, s: &Arc<mix::Shared>, i: u32) { self.out.raw(Out::Hush(self.no)); mix::road(self.no, s, i, self.level(), !self.clean); self.act(|g| g.tone += 1); }
    pub fn volume(&mut self, v: f64, muted: bool) { if (v, muted) != (self.vol, self.muted) { (self.vol, self.muted) = (v, muted); if self.born { self.out.say(Out::Level((self.no, self.level()))); } self.news.push("volumechange"); } }
    pub fn speed(&mut self, r: f64) { if r != self.rate && r.is_finite() { self.rate = r; let r = r.clamp(0.1, 8.); self.act(|g| { let on = g.since.is_some(); g.stop(); g.rate = r; if on { g.since = Some(Instant::now()); } }); self.news.push("ratechange"); } }
    pub fn play(&mut self) { self.touched = true; if self.ended { self.ended = false; self.seek(0.); } if self.paused { self.paused = false; self.act(|g| g.play = true); self.news.push("play"); if self.ready < 3 { self.news.push("waiting"); } } }
    pub fn pause(&mut self) { self.touched = true; if !self.paused { self.paused = true; self.going = false; self.act(|g| { g.play = false; g.stop(); }); self.news.extend(["timeupdate", "pause"]); } }
    pub fn seek(&mut self, t: f64) { let was = self.act(|g| { let end = if g.dur.is_nan() { f64::INFINITY } else { g.dur }; let t = t.clamp(0., end); g.jump(t); g.dur.is_nan() }); self.ended = false; if !was { self.seeking = true; self.news.push("seeking"); } }
    pub fn time(&self) -> f64 { lock(&self.core).now().max(0.) }
    pub fn length(&self) -> f64 { lock(&self.core).dur }
    pub fn counts(&self) -> [u32; 2] { lock(&self.core).count }
    /// Lo que está ya descargado. Con `one`, solo lo de esa entrega.
    pub fn ranges(&self, one: Option<usize>) -> Vec<(f64, f64)> {
        let g = lock(&self.core); let on = match one { Some(i) => match self.feeds.get(i) { Some(f) => f.2, None => return vec![] }, None => [g.lanes[0].on, g.lanes[1].on] }; let l: Vec<_> = (0..2).filter(|&k| on[k]).map(|k| g.ranges(k)).collect();
        match &l[..] { [] => vec![], [a] => a.clone(), [a, b, ..] => { let end = g.done.then(|| a.last().map_or(0., |r| r.1).max(b.last().map_or(0., |r| r.1))); let mut o = vec![]; let long = |l: &Vec<(f64, f64)>| { let mut l = l.clone(); if let (Some(e), Some(r)) = (end, l.last_mut()) { r.1 = e; } l }; for x in &long(a) { for y in &long(b) { let r = (x.0.max(y.0), x.1.min(y.1)); if r.0 < r.1 { o.push(r); } } } o } }
    }
    // ---------- lo que le da un script (MediaSource) ----------
    pub fn add(&mut self) -> usize { self.feeds.push((Feed::default(), vec![], [false; 2])); self.feeds.len() - 1 }
    pub fn append(&mut self, i: usize, d: &[u8]) -> Result<(), &'static str> {
        const MOST: [usize; 2] = [64 << 20, 12 << 20]; let Some(f) = self.feeds.get_mut(i) else { return Err("InvalidStateError") }; let mut g = lock(&self.core); let now = g.now();
        for k in 0..2 { if f.2[k] && g.lanes[k].bytes() + d.len() > MOST[k] { let l = &mut g.lanes[k]; let keep = l.list.iter().rposition(|s| s.key && s.pts() < now - 5.).unwrap_or(0); l.list.drain(..keep); if l.bytes() + d.len() > MOST[k] { return Err("QuotaExceededError"); } } }
        let l = f.0.push(d).map_err(|_| "error")?; for x in l { match x {
            Got::Head(tracks, dur) => { f.1.clear(); for (video, code, size) in tracks { let k = !video as usize; if matches!(*code, Code::Other(_)) { return Err("error"); } let l = &mut g.lanes[k]; l.on = true; f.2[k] = true; if video { self.size = size; } if l.codes.len() > 60_000 { return Err("error"); } l.codes.push((code, size)); f.1.push((k, l.codes.len() as u16 - 1)); } if g.dur.is_nan() { g.dur = if dur > 0. { dur } else { f64::INFINITY }; } }
            Got::Some(t, mut l) => if let Some(&(k, c)) = f.1.get(t) { l.iter_mut().for_each(|s| s.code = c); if let Some(e) = l.iter().map(|s| s.end()).reduce(f64::max) { if g.dur < e { g.dur = e; self.news.push("durationchange"); } } g.lanes[k].put(l, k == 0); }, } }
        g.ver += 1; drop(g); self.wake(); self.core.1.notify_all(); Ok(())
    }
    pub fn cut(&mut self, i: usize, a: f64, b: f64) { let Some(on) = self.feeds.get(i).map(|f| f.2) else { return }; self.act(|g| { for k in 0..2 { if on[k] { g.lanes[k].cut(a, b, k == 0); } } g.ver += 1; }); }
    pub fn abort(&mut self, i: usize) { if let Some(f) = self.feeds.get_mut(i) { f.0.clear(); } }
    pub fn drop_feed(&mut self, i: usize) { if let Some(f) = self.feeds.get_mut(i) { let on = std::mem::replace(&mut f.2, [false; 2]); self.act(|g| for k in 0..2 { if on[k] { g.lanes[k] = Lane::default(); } }); } }
    pub fn plus(&mut self, i: usize, s: f64) { if let Some(f) = self.feeds.get_mut(i) { f.0.plus = s; } }
    pub fn set_length(&mut self, d: f64) { if self.act(|g| { let new = g.dur != d && !(g.dur.is_nan() && d.is_nan()); g.dur = d; new }) && self.ready > 0 { self.news.push("durationchange"); } }
    pub fn done(&mut self, on: bool) { self.act(|g| { g.done = on; if on && g.lanes.iter().any(|l| !l.list.is_empty()) { g.dur = g.last(); } }); }
    // ---------- un archivo ----------
    /// Qué trozo hay que pedir ahora: desde qué byte y hasta cuál.
    pub fn want(&mut self) -> Option<(u64, u64)> {
        let mut g = lock(&self.core); let now = g.now(); let known = g.file.as_ref()?.known; let far = if self.paused { 60. } else { 300. }; let full = g.lanes.iter().any(|l| l.on && l.last() > now + far); let k = if !known || g.file.as_ref()?.feed.is_some() { let f = g.file.as_mut()?; if f.asked || f.bad > 1 { return None; } if let Some((_, k)) = &f.feed { if full { return None; } *k } else { f.at / MB + (0..).find(|i| !f.parts.contains_key(&(f.at / MB + i)))? } } else {
            let f = g.file.as_ref()?; if f.asked || f.bad > 1 { return None; } let far = if self.paused { 3. } else { 20. }; let mut best = None::<(f64, u64)>; for l in g.lanes.iter().filter(|l| l.on) { let Some(i) = l.find(now) else { continue }; let i = (0..=i).rev().find(|&k| l.list[k].key).unwrap_or(i); for s in l.list[i..].iter().take_while(|s| s.dts < now + far) { let m = (s.at / MB..=(s.at + s.len as u64) / MB).find(|k| !f.parts.contains_key(k) && k * MB < f.size); if let Some(m) = m { if best.is_none_or(|b| s.dts < b.0) { best = Some((s.dts, m)); } break; } } } best?.1 };
        let f = g.file.as_mut()?; if f.size > 0 && k * MB >= f.size { return None; } f.asked = true; Some((k * MB, k * MB + MB - 1))
    }
    /// Ha llegado un trozo. `span`: lo que dice el servidor de cuál es («bytes 0-99/1000»); si no dice nada, es el archivo entero.
    pub fn got(&mut self, status: u16, span: &str, mut body: Vec<u8>) {
        let mut wake = false; { let mut g = lock(&self.core); let g = &mut *g; let now = g.now(); let Some(f) = &mut g.file else { return }; f.asked = false; let part = span.trim().strip_prefix("bytes ").and_then(|s| { let (r, n) = s.split_once('/')?; Some((r.split_once('-')?.0.trim().parse::<u64>().ok()?, n.trim().parse::<u64>().ok()?)) });
            match (status, part) { (206, Some((at, n))) if at % MB == 0 && !body.is_empty() && at < n && (body.len() as u64 >= MB || at + body.len() as u64 >= n) => { f.size = n; f.bad = 0; body.truncate(MB as usize); f.parts.insert(at / MB, Arc::new(body)); } (200, _) if !body.is_empty() => { f.size = body.len() as u64; f.parts = body.chunks(MB as usize).enumerate().map(|(i, c)| (i as u64, Arc::new(c.to_vec()))).collect(); } _ => { f.bad += 1; if f.bad > 1 { self.err = if f.known { 2 } else { 4 }; self.news.push("error"); } return; } }
            if !f.known && let Some(t) = f.read(0, 4096.min(f.size as usize)).ok().and_then(|b| tone::Feed::sniff(&b, f.size)) { f.known = true; f.feed = Some((tone::Any::Tone(t), 0)); g.done = false; }
            if !f.known { loop { if f.at >= f.size { self.err = 4; break; } let n = (f.size - f.at).min(16) as usize; let Ok(b) = f.read(f.at, n) else { break }; let Some((t, _, n)) = mp4::head(&b).filter(|h| h.0.iter().all(|c| (32..127).contains(c))) else { self.err = 4; break }; let n = if n == 0 { f.size - f.at } else { n }; if &t != b"moov" { f.at = f.at.saturating_add(n); continue; } if n > 64 << 20 || f.at + n > f.size { self.err = 4; break; }
                let Ok(b) = f.read(f.at, n as usize) else { break }; let Some((_, h, _)) = mp4::head(&b) else { break }; match mp4::open(&b[h..]) { Err(_) => self.err = 4, Ok((tracks, dur)) => { f.known = true; g.dur = if dur > 0. { dur } else { f64::INFINITY }; if tracks.iter().all(|t| !t.whole()) { f.feed = Some((tone::Any::Mp4(Feed::default()), 0)); g.done = false; } for t in tracks { let k = !t.video as usize; if matches!(*t.code, Code::Other(_)) { if t.video { self.err = 4; } continue; } if g.lanes[k].on { continue; } if t.video { self.size = if t.turn & 1 == 1 { (t.size.1, t.size.0) } else { t.size }; } g.lanes[k] = Lane { on: true, turn: t.turn, list: t.list, codes: vec![(t.code, t.size)] }; } if !g.lanes[0].on && !g.lanes[1].on { self.err = 4; } wake = true; } } break; } if self.err != 0 { f.bad = 9; self.news.push("error"); return; } }
            // Uno partido en pedazos se lee seguido, como lo que da un script. límite: se guarda todo lo leído; saltar lejos espera a que llegue
            if let Some((feed, k)) = &mut f.feed { while let Some(p) = f.parts.remove(k) { *k += 1; let tune = matches!(feed, tone::Any::Tone(_)); let Ok(l) = feed.push(&p, *k * MB >= f.size) else { self.err = if tune && !g.lanes[1].on { 4 } else { 3 }; self.news.push("error"); f.bad = 9; return }; for x in l { match x { Got::Some(t, l) => { let v = g.lanes[0].on && (t == 0 || !g.lanes[1].on); let e = l.last().map_or(0., |s| s.end()); if tune && g.dur < e { g.dur = e; if self.ready > 0 { self.news.push("durationchange"); } } g.lanes[!v as usize].put(l, v); } Got::Head(l, d) if tune => { g.dur = if d > 0. { d } else { f64::INFINITY }; g.lanes[1] = Lane { on: true, turn: 0, list: vec![], codes: l.into_iter().map(|t| (t.1, t.2)).collect() }; wake = true; } _ => {} } } } if *k * MB >= f.size { g.done = true; if !g.lanes.iter().any(|l| l.on && !l.list.is_empty()) { self.err = 4; f.bad = 9; self.news.push("error"); return; } let end = g.lanes.iter().filter(|l| l.on).map(Lane::last).fold(0., f64::max); if g.dur.is_infinite() || (g.dur - end).abs() > 0.05 && matches!(f.feed, Some((tone::Any::Tone(_), _))) { g.dur = end; if self.ready > 0 { self.news.push("durationchange"); } } } }
            if f.parts.len() > 24 { let cur = g.lanes[0].find(now).map(|i| g.lanes[0].list[i].at).or_else(|| g.lanes[1].find(now).map(|i| g.lanes[1].list[i].at)).unwrap_or(0) / MB; if let Some(k) = f.parts.keys().copied().max_by_key(|&k| if k < cur { (cur - k) * 4 } else { k - cur }) { f.parts.remove(&k); } } g.ver += 1; }
        if wake || self.born { self.wake(); } self.core.1.notify_all();
    }
    // ---------- cada rato ----------
    /// Se ve en la pantalla, o no (y entonces no hace falta descifrar la imagen).
    pub fn seen(&mut self, on: bool) { let mut g = lock(&self.core); if g.seen != on { g.seen = on; drop(g); self.core.1.notify_all(); } }
    /// Pone al día lo que se ve y lo que hay que contar a la página. Dice si hay imagen nueva y cuánto falta para la siguiente.
    pub fn tick(&mut self) -> (bool, Option<Duration>) {
        if self.kind == 0 { return (false, None); } let mut g = lock(&self.core); let mut t = g.now(); let mut new = false; while g.queue.front().is_some_and(|f| f.pts <= t + 0.004 || !g.picked) { let f = g.queue.pop_front(); g.picked = true; new = true; if let Some(o) = std::mem::replace(&mut g.shown, f) { if g.spare.len() < 3 { g.spare.push(o.px); } } } if new { self.core.1.notify_all(); }
        if g.err != 0 && self.err == 0 { self.err = g.err; self.news.push("error"); self.paused = true; } if self.err != 0 { return (new, None); } let on = [g.lanes[0].on, g.lanes[1].on]; let over = !g.dur.is_nan() && t >= g.last() - 0.002; let ahead = if over { f64::INFINITY } else { g.ahead(t, 3.) }; let pic = !g.seen || !on[0] || g.picked || g.reach(0, t, t) == f64::INFINITY && !g.lanes[0].list.is_empty() && g.shown.is_some();
        let r = if !on[0] && !on[1] || g.dur.is_nan() { 0 } else if ahead <= 0. || !pic { 1 } else if ahead < 0.1 { 2 } else if ahead < 2.5 { 3 } else { 4 }; let was = std::mem::replace(&mut self.ready, r); let going = g.since.is_some(); let mut say = |s| self.news.push(s);
        if was == 0 && r > 0 { say("durationchange"); if on[0] { say("resize"); } say("loadedmetadata"); } if r >= 2 && !self.loaded { self.loaded = true; say("loadeddata"); } if self.seeking && r >= 2 { self.seeking = false; say("timeupdate"); say("seeked"); } if was < 3 && r >= 3 { say("canplay"); } if was < 4 && r == 4 { say("canplaythrough"); }
        if !self.paused && going != self.going && !over { say(if going { "playing" } else { "waiting" }); } self.going = going; if self.ver != g.ver { self.ver = g.ver; if self.kind == 1 { say("progress"); } }
        if over && !self.paused && r > 0 && !self.seeking && !self.ended { if self.again { g.jump(0.); t = 0.; self.seeking = true; say("seeking"); self.core.1.notify_all(); } else { g.base = if g.dur.is_finite() { g.dur } else { t }; g.play = false; g.since = None; self.ended = true; self.paused = true; self.going = false; for s in ["timeupdate", "pause", "ended"] { say(s); } } }
        if going && !self.ended && self.told.is_none_or(|x| x.elapsed() >= Duration::from_millis(250)) { self.told = Some(Instant::now()); say("timeupdate"); }
        let s = |v: f64| Duration::from_secs_f64(v.clamp(0.001, 0.25)); let wake = if going { Some(match g.queue.front() { Some(f) => s((f.pts - t) / g.rate), None if g.seen && on[0] => s(0.008), None => s(0.25) }) } else if !self.paused && r > 0 || self.seeking || r > 0 && !pic { Some(Duration::from_millis(15)) } else { None }; (new, wake)
    }
    /// La imagen que toca, a ese tamaño.
    pub fn view(&mut self, w: i32, h: i32, f: &mut dyn FnMut(&[u32])) { let mut g = lock(&self.core); let g = &mut *g; g.fit = (w, h); if let Some(s) = &mut g.shown { if (s.w, s.h) != (w, h) { paint(&s.pic, w, h, &mut s.px); (s.w, s.h) = (w, h); } if !s.px.is_empty() { f(&s.px); } } }
    /// Una pulsación en él, si lleva mandos: `x` e `y` desde su esquina.
    pub fn tap(&mut self, x: f32, y: f32, w: f32, h: f32, s: f32) { let (a, b) = track(w, s); if y > h - BAR * s && x > w - 40. * s { self.volume(self.vol, !self.muted); } else if y > h - BAR * s && x >= a - 6. * s { let d = self.length(); if d.is_finite() { self.seek(d * ((x - a) / (b - a).max(1.)).clamp(0., 1.) as f64); } } else if self.paused { self.play(); } else { self.pause(); } }
    pub fn fail(&mut self) { self.err = 4; self.news.push("error"); self.act(|g| g.file = None); }
    pub fn silent(&self) -> bool { self.muted || self.ready > 0 && !lock(&self.core).lanes[1].on }
    /// La imagen que se ve ahora, para copiarla.
    pub fn frame(&self) -> Option<Arc<Pic>> { lock(&self.core).shown.as_ref().map(|s| s.pic.clone()) }
    pub fn pictured(&self) -> bool { lock(&self.core).shown.is_some() }
}
