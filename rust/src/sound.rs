//! El altavoz. Las webs, que no tienen permiso para nada, mandan a la ventana el sonido ya hecho y ella les dice por dónde va, que es lo que marca la hora del vídeo.
//! La ventana, encerrada, tampoco puede sonar: se lo pasa a otro proceso, en su propia caja, que solo puede hacer eso. Sin cajas (`plat` sin `Nest`), suena ella.
use crate::plat;
use crate::net::Dial;
use crate::wire::{In, MAX, Note, Out, Pipe, pack, unpack};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// `web`: el número de su proceso (0: este mismo).
pub enum Say { Born(u32, Sender<Vec<u8>>), Gone(u32), Word(u32, Out), /** del proceso que suena: por dónde va uno de esa web */ Far(u32, (u32, u32, u64)), /** la persona la calla, o la deja sonar */ Mute(u32, bool) }
/// Cuándo ha sonado algo de verdad cada web por última vez.
static LOUD: Mutex<Option<HashMap<u32, Instant>>> = Mutex::new(None);
pub fn loud(web: u32) -> bool { LOUD.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&web)).is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) }
fn heed(web: u32) { let was = loud(web); LOUD.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(web, Instant::now()); if !was { plat::wake(); } }
type Webs = HashMap<u32, Sender<Vec<u8>>>;
/// Se lo dice a su web.
fn tell(webs: &Webs, web: u32, h: (u32, u32, u64)) { if web == 0 { note(h.0, h.1, h.2); } else if let Some(s) = webs.get(&web) { let _ = s.send(pack(0, 0, &In::Heard(h))); } }
/// Lo que espera turno. Si el altavoz no da abasto, lo que diga una web se pierde: la ventana no lo va guardando sin fin.
static QUEUED: AtomicUsize = AtomicUsize::new(0); const FULL: usize = 8 << 20;
fn cost(m: &Say) -> usize { match m { Say::Word(_, Out::Sound((.., b))) => 64 + b.len(), Say::Word(..) => 64, _ => 0 } }
pub fn push(t: &Sender<Say>, m: Say) -> bool { let n = cost(&m); if n > 0 && QUEUED.load(Ordering::Relaxed) > FULL { return true; } QUEUED.fetch_add(n, Ordering::Relaxed); t.send(m).is_ok() }
fn took(m: Say) -> Say { QUEUED.fetch_sub(cost(&m), Ordering::Relaxed); m }
/// Lo que ha sonado ya de cada reproductor: en qué tanda, cuántas muestras y cuándo se supo.
static HEARD: Mutex<Option<HashMap<u32, (u32, u64, Instant)>>> = Mutex::new(None);
pub fn note(no: u32, turn: u32, n: u64) { HEARD.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(no, (turn, n, Instant::now())); }
pub fn heard(no: u32) -> Option<(u32, u64, Instant)> { HEARD.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&no).copied() }
pub fn forget(no: u32) { if let Some(m) = &mut *HEARD.lock().unwrap_or_else(|e| e.into_inner()) { m.remove(&no); } }

/// Uno que suena. Sin altavoz (o si se pide silencio en las pruebas con `NAV_MUDO=2`), el tiempo pasa igual.
struct Voice { web: u32, no: u32, turn: u32, rate: u32, vol: f32, wait: VecDeque<[i16; 2]>, out: Option<plat::Speaker>, put: u64, told: u64, t0: Instant, last: Instant }
const STEP: usize = 1024; const MOST: usize = 32;
impl Voice {
    /// Cuántas muestras han sonado de verdad.
    fn played(&self) -> u64 { match &self.out { Some(o) => o.played().min(self.put), None => ((self.t0.elapsed().as_secs_f64() * self.rate as f64) as u64).min(self.put) } }
    fn feed(&mut self) {
        while !self.wait.is_empty() && match &self.out { Some(o) => o.room(), None => self.put < self.played() + 4 * STEP as u64 } {
            if self.out.is_none() && self.played() == self.put { self.t0 = Instant::now() - Duration::from_secs_f64(self.put as f64 / self.rate as f64); }
            let n = self.wait.len().min(STEP); let v = self.vol; let b: Vec<[i16; 2]> = self.wait.drain(..n).map(|s| s.map(|x| (x as f32 * v) as i16)).collect(); self.put += n as u64; if let Some(o) = &mut self.out { o.put(&b); }
        }
    }
}
fn quiet() -> u8 { if cfg!(test) { return 2; } static Q: OnceLock<u8> = OnceLock::new(); *Q.get_or_init(|| std::env::var("NAV_MUDO").ok().and_then(|v| v.parse().ok()).unwrap_or(0)) }
/// Lo que un proceso que suena aguanta callado antes de irse, y lo menos que pasa entre abrir uno y otro.
const IDLE: Duration = Duration::from_secs(10); const AGAIN: Duration = Duration::from_secs(2);
/// `home`: en el proceso que suena, por donde se contesta a la ventana.
fn run(rx: Receiver<Say>, mut home: Option<Box<dyn Write + Send>>) {
    let mut webs = Webs::new(); let mut l: Vec<Voice> = vec![]; let mut vols: HashMap<(u32, u32), f32> = HashMap::new();
    loop {
        let m = if !l.is_empty() { rx.recv_timeout(Duration::from_millis(10)) } else if home.is_none() { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { match rx.recv_timeout(IDLE) { Err(_) => return, m => m } };
        match m.map(took) {
            Ok(Say::Born(w, s)) => { webs.insert(w, s); } Ok(Say::Gone(w)) => { webs.remove(&w); l.retain(|v| v.web != w); vols.retain(|k, _| k.0 != w); }
            Ok(Say::Word(web, Out::Sound((no, turn, rate, pcm)))) => if (4000..=192_000).contains(&rate) {
                if !l.iter().any(|v| (v.web, v.no, v.turn, v.rate) == (web, no, turn, rate)) { let vol = if quiet() == 1 { 0. } else { vols.get(&(web, no)).copied().unwrap_or(1.) }; l.retain(|v| (v.web, v.no) != (web, no)); if l.len() < MOST { l.push(Voice { web, no, turn, rate, vol, wait: VecDeque::new(), out: if quiet() == 2 { None } else { plat::Speaker::open(rate) }, put: 0, told: 0, t0: Instant::now(), last: Instant::now() }); } }
                if let Some(v) = l.iter_mut().find(|v| (v.web, v.no) == (web, no)) { v.last = Instant::now(); if v.wait.len() < rate as usize * 3 { v.wait.extend(pcm.chunks_exact(4).take(rate as usize).map(|c| [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])])); } }
            },
            Ok(Say::Word(web, Out::Level((no, vol)))) => if vol >= 0. { let vol = vol.min(1.); if vols.len() < 4096 { vols.insert((web, no), vol); } if let Some(v) = l.iter_mut().find(|v| (v.web, v.no) == (web, no) && quiet() != 1) { v.vol = vol; } } else { vols.remove(&(web, no)); },
            Ok(Say::Word(web, Out::Hush(no))) => l.retain(|v| (v.web, v.no) != (web, no)),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {} Err(_) => return,
        }
        for v in &mut l { v.feed(); let n = v.played(); if n != v.told && (v.told == 0 || n == v.put || n >= v.told + v.rate as u64 / 20) { v.told = n; let h = (v.no, v.turn, n); match &mut home { None => tell(&webs, v.web, h), Some(w) => if w.write_all(&pack(v.web, 0, &In::Heard(h))).is_err() { return; } } } }
        l.retain(|v| v.last.elapsed() < Duration::from_secs(5) || !v.wait.is_empty());   // el que calla mucho rato suelta el altavoz
    }
}
/// El proceso que suena. Le llega lo que las webs dicen a la ventana; contesta solo por dónde va cada uno.
pub fn serve((mut r, w): Pipe) {
    let (tx, rx) = channel(); let ok = std::thread::Builder::new().stack_size(256 << 10).spawn(move || while let Some((web, end, m)) = unpack::<Out>(&mut *r, MAX) { if !push(&tx, if end != 0 { Say::Gone(web) } else { Say::Word(web, m) }) { return; } }).is_ok(); if ok { run(rx, Some(w)); }
}
/// Solo en compilaciones de prueba: guarda lo que suena, y cuándo.
fn tape(web: u32, m: &Out, h: (u32, u32, u64)) { if option_env!("NAV_LAB").is_some() && let Some(d) = std::env::var_os("NAV_OIDO") { let d = std::path::Path::new(&d); let put = |n: &str, b: &[u8]| { let _ = std::fs::OpenOptions::new().create(true).append(true).open(d.join(n)).and_then(|mut f| f.write_all(b)); }; let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_micros() as u64); match m { Out::Sound((no, turn, rate, pcm)) => { put(&format!("{web}_{no}_{turn}_{rate}.raw"), pcm); put("oido.txt", format!("{t} pone {web} {no} {turn} {}\n", pcm.len() / 4).as_bytes()); } Out::Hush(0) => put("oido.txt", format!("{t} va {web} {} {} {}\n", h.0, h.1, h.2).as_bytes()), _ => {} } } }
/// La ventana: pasa el sonido al proceso que suena, que nace con el primero y se va él solo cuando lleva un rato callado.
pub fn relay(rx: Receiver<Say>, back: Sender<Say>, mut dial: Dial) {
    let mut hushed = std::collections::HashSet::new(); let mut webs = Webs::new(); let mut vols: HashMap<(u32, u32), f32> = HashMap::new(); let mut to: Option<Box<dyn Write + Send>> = None; let mut last: Option<Instant> = None;
    while let Ok(m) = rx.recv() {
        let b = match took(m) {
            Say::Born(w, s) => { webs.insert(w, s); continue; } Say::Far(w, h) => { tape(w, &Out::Hush(0), h); tell(&webs, w, h); continue; }
            Say::Mute(w, on) => { if on { hushed.insert(w); } else { hushed.remove(&w); } continue; }
            Say::Gone(w) => { webs.remove(&w); hushed.remove(&w); if let Some(m) = &mut *LOUD.lock().unwrap_or_else(|e| e.into_inner()) { m.remove(&w); } vols.retain(|k, _| k.0 != w); pack(w, 1, &Out::Hush(0)) }
            Say::Word(w, mut m) => {
                if let Out::Sound((.., b)) = &mut m { if hushed.contains(&w) { b.fill(0); } else if b.iter().any(|&b| b != 0) { heed(w); } }
                tape(w, &m, (0, 0, 0)); if let Out::Level((no, v)) = m { if v < 0. { vols.remove(&(w, no)); } else if vols.len() < 4096 { vols.insert((w, no), v); } }
                if to.is_none() && matches!(m, Out::Sound(_)) && last.is_none_or(|t| t.elapsed() > AGAIN) {
                    last = Some(Instant::now()); let Some((mut r, mut o)) = dial() else { continue }; let back = back.clone();
                    let ok = std::thread::Builder::new().stack_size(256 << 10).spawn(move || while let Some((w, _, In::Heard(h))) = unpack::<In>(&mut *r, MAX) as Option<Note<In>> { if back.send(Say::Far(w, h)).is_err() { return; } }).is_ok();
                    if ok && vols.iter().all(|(k, v)| o.write_all(&pack(k.0, 0, &Out::Level((k.1, *v)))).is_ok()) { to = Some(o); }
                } pack(w, 0, &m)
            }
        };
        if let Some(o) = &mut to { if o.write_all(&b).is_err() { to = None; last = last.filter(|t| t.elapsed() < IDLE); } }   // si se había ido por llevar mucho callado, el siguiente trocito abre otro
    }
}
static FAR: Mutex<Option<Dial>> = Mutex::new(None);
/// Desde ahora no suena este proceso, sino el que abra `d`.
pub fn far(d: Dial) { *FAR.lock().unwrap_or_else(|e| e.into_inner()) = Some(d); }
pub fn say(m: Say) {
    static TO: OnceLock<Mutex<Option<Sender<Say>>>> = OnceLock::new(); let to = TO.get_or_init(|| { let (tx, rx) = channel(); let (d, back) = (FAR.lock().unwrap_or_else(|e| e.into_inner()).take(), tx.clone()); Mutex::new(std::thread::Builder::new().stack_size(256 << 10).spawn(move || match d { Some(d) => relay(rx, back, d), None => run(rx, None) }).is_ok().then_some(tx)) });
    if let Some(t) = &*to.lock().unwrap_or_else(|e| e.into_inner()) { push(t, m); }
}
