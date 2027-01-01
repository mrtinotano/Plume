//! Lo que queda de las webs al cerrar el navegador: las cookies que tienen fecha y lo que cada sitio guarda (`localStorage` e IndexedDB).
//! En el disco va cifrado (AES-256-GCM) con una llave que solo abre la cuenta de Windows de la persona: ver `nest::secret`. Escribe un hilo aparte, y solo los cambios sobre lo que haya: dos navegadores abiertos a la vez no se borran lo suyo.
use crate::cookies::Cookie;
use crate::net::Vow;
use crate::plat;
use crate::wire::Wire;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc::{Receiver, RecvTimeoutError, Sender, channel}};
use std::time::{Duration, Instant};

/// Quien escribe en el disco por la ventana, que encerrada solo puede leer: el lanzador.
pub type Scribe = Box<dyn FnMut(&Path, Option<&[u8]>) -> bool + Send>; static SCRIBE: Mutex<Option<Scribe>> = Mutex::new(None);
pub fn by(s: Scribe) { *SCRIBE.lock().unwrap_or_else(|e| e.into_inner()) = Some(s); }
/// Deja eso en uno de nuestros archivos, entero o nada; sin nada, lo quita. Sin lanzador (en las pruebas), desde aquí mismo.
pub fn write(f: &Path, b: Option<&[u8]>) -> bool { match &mut *SCRIBE.lock().unwrap_or_else(|e| e.into_inner()) { Some(s) => s(f, b), None => put(f, b) } }
/// Se escribe al lado y se cambia de golpe.
pub fn put(f: &Path, b: Option<&[u8]>) -> bool {
    let Some(b) = b else { return if f.is_dir() { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) }.is_ok() }; if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); } let mut tmp = f.as_os_str().to_owned(); tmp.push(format!(".{}", std::process::id()));
    if std::fs::write(&tmp, b).is_ok() { for _ in 0..5 { if std::fs::rename(&tmp, f).is_ok() { return true; } std::thread::sleep(Duration::from_millis(60)); } } let _ = std::fs::remove_file(&tmp); false   // el antivirus puede tenerlo cogido un momento
}
/// ¿Es uno de los nuestros? Lo mira el lanzador: la ventana solo puede pedir estos, estén donde estén.
pub fn ours(f: &str) -> bool { let l: Vec<&str> = f.split('/').collect(); f == "datos/sitios" || ((2..=3).contains(&l.len()) && matches!(l[0], "datos" | "listas") && l.iter().all(|p| !p.is_empty() && !p.starts_with('.') && !p.ends_with(['.', ' ']) && !p.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c))) && (f == "datos/ventana" || [".txt", ".dat", ".json", ".version", ".roto"].iter().any(|x| f.ends_with(x)))) }
#[cfg(test)] #[test] fn solo_los_nuestros() {
    for (f, ok) in [("datos/ajustes.txt", true), ("datos/sitios/ab12.dat", true), ("datos/extensiones/Dark Reader.sync.json", true), ("listas/easylist.txt", true), ("datos/ventana", true), ("datos/sitios", true), ("datos", false), ("listas", false), ("llave.bin", false), ("datos/../llave.dat", false), ("datos/a/b/c.txt", false), ("datos/x.exe", false), ("datos/x.txt:y.txt", false), ("datos/a\\..\\..\\x.txt", false), ("C:/x.txt", false), ("datos//x.txt", false), ("extensiones/bloqueador/manifest.json", false), ("datos/x.txt.", false), ("Datos/x.txt", false)] { assert_eq!(ours(f), ok, "{f}"); }
    let d = crate::tests::dir("escribe"); let f = d.join("datos/a/b.txt"); assert!(put(&f, Some(b"uno")) && put(&f, Some(b"dos"))); assert_eq!((std::fs::read(&f).unwrap(), std::fs::read_dir(f.parent().unwrap()).unwrap().count()), (b"dos".to_vec(), 1)); assert!(put(&f, None) && !f.exists() && !put(&f, None));
}

/// Un cambio en lo de un sitio: en qué almacén, qué y con qué valor (sin él, se quita; sin nombre, se vacía entero).
pub type Change = (u8, Option<String>, Option<String>);
/// Una dirección del historial: cuál, su título, cuándo fue la última vez (segundos desde 1970) y cuántas ha habido.
pub type Seen = (String, String, u64, u32);
/// Una contraseña: de qué sitio (`https://uno.example`), quién entra, cuál es y cuándo se guardó. Sin usuario ni contraseña: en ese sitio no se pregunta nunca.
pub type Pass = (String, String, String, u64);
/// Las pestañas abiertas, dirección y título, y cuál está delante.
pub type Tabs = (Vec<(String, String)>, u32);
enum Job { /** sitios que piden ir siempre cifrados */ Vows(Vec<Vow>), Cookies(Vec<(Cookie, bool)>), Site(String, Change), /** se ha visto esa dirección, con ese título, una vez más o la misma */ Seen(String, String, bool), /** olvidarla; sin ella, todas */ Unseen(Option<String>), /** favorito, con su nombre; sin él, se quita */ Star(String, Option<String>), /** sitio, usuario y contraseña; sin ella, se quita */ Pass(String, String, Option<String>), Tabs(Tabs), /** cómo queda el historial */ Look(Sender<Vec<Seen>>), /** borrar lo de las webs */ Wipe, /** escribirlo ya, y avisar */ Now(Sender<()>) }
/// Lo que se junta antes de escribir, y lo más que pueden ocupar los sitios entre todos.
const WAIT: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(5) }; const ROOM: u64 = 1 << 30;
const PAUSE: Duration = Duration::from_secs(30); /** cuántas direcciones se recuerdan */ const MOST: usize = 4000;
const PAST: &str = "historial.dat"; const STARS: &str = "favoritos.dat"; const TABS: &str = "pestanas.dat"; const COOKIES: &str = "cookies.dat"; const KEYS: &str = "claves.dat"; /** con contraseña maestra, en vez del anterior */ const SHUT: &str = "claves.maestra.dat"; /** lo que cuesta probar una contraseña maestra, que es lo que frena a quien las pruebe todas */ const TURNS: u32 = if cfg!(test) { 50 } else { 600_000 }; const SITES: &str = "sitios"; const VOWS: &str = "cifrado.dat";

/// Las contraseñas cerradas con una maestra: la sal, las vueltas y lo que queda. Sin ella no las abre ni otro programa de la misma persona, que con la llave de Windows sí podría.
type Shut = (Vec<u8>, u32, Vec<u8>);
struct Place { dir: PathBuf, key: [u8; 32], /** lo que sale de la maestra, desde que la persona la escribe hasta que se cierra el navegador */ master: Mutex<Option<[u8; 32]>> }
impl Place {
    fn sealed(&self) -> bool { self.dir.join(SHUT).exists() }
    fn master(&self) -> std::sync::MutexGuard<'_, Option<[u8; 32]>> { self.master.lock().unwrap_or_else(|e| e.into_inner()) }
    fn grind(w: &str, salt: &[u8], turns: u32) -> [u8; 32] { crate::crypt::stretch(256, w.as_bytes(), salt, turns.min(10_000_000), 32).try_into().unwrap() }
    /// Como `read`. Con maestra y sin que la persona la haya escrito, error.
    fn keys(&self) -> Result<Option<Vec<Pass>>, ()> { if !self.sealed() { return self.read(KEYS); } let (Some((.., b)), Some(k)) = (self.read::<Shut>(SHUT)?, *self.master()) else { return Err(()) }; plat::unlock(&k, KEYS, b).and_then(|b| Wire::get(&mut &b[..])).map(Some).ok_or(()) }
    fn keep_keys(&self, l: &Vec<Pass>) -> bool { if !self.sealed() { return self.write(KEYS, l); } let (Ok(Some((salt, turns, _))), Some(k)) = (self.read::<Shut>(SHUT), *self.master()) else { return false }; self.shut(&k, salt, turns, l) }
    fn shut(&self, k: &[u8; 32], salt: Vec<u8>, turns: u32, l: &Vec<Pass>) -> bool { let mut b = vec![]; l.put(&mut b); plat::lock(k, KEYS, b).is_some_and(|b| self.write(SHUT, &(salt, turns, b))) }
    /// El nombre del archivo de un sitio no dice cuál es.
    fn file(&self, site: &str) -> String { let h = crate::csp::sha256(&[&self.key[..], site.as_bytes()].concat()); format!("{SITES}/{}.dat", h[..16].iter().map(|b| format!("{b:02x}")).collect::<String>()) }
    /// Nada: no hay, o no se entiende. Error: está ahí pero ahora no se deja leer, y entonces no hay que escribir encima.
    fn read<T: Wire>(&self, name: &str) -> Result<Option<T>, ()> {
        for _ in 0..5 { match std::fs::read(self.dir.join(name)) { Ok(b) => return Ok(plat::unlock(&self.key, name, b).and_then(|b| T::get(&mut &b[..]))), Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None), Err(_) => std::thread::sleep(Duration::from_millis(60)) } } Err(())
    }
    fn write(&self, name: &str, v: &impl Wire) -> bool { let mut b = vec![]; v.put(&mut b); plat::lock(&self.key, name, b).is_some_and(|b| write(&self.dir.join(name), Some(&b))) }
    fn toss(&self, name: &str) { write(&self.dir.join(name), None); }
    /// Si los sitios ocupan demasiado, fuera los que hace más que no cambian.
    fn prune(&self) { let mut l: Vec<_> = std::fs::read_dir(self.dir.join(SITES)).into_iter().flatten().flatten().filter_map(|f| { let m = f.metadata().ok()?; Some((m.modified().ok()?, m.len(), f.path())) }).collect(); l.sort(); let mut n: u64 = l.iter().map(|f| f.1).sum(); for (_, k, p) in l { if n <= ROOM { return; } if write(&p, None) { n -= k; } } }
}
/// Lo pendiente de un sitio: qué almacenes se han vaciado, y cómo queda después cada cosa.
#[derive(Default)] struct Diff { clear: [bool; 3], m: BTreeMap<(u8, String), Option<String>> }
impl Diff {
    fn add(&mut self, (a, k, v): Change) { match k { Some(k) => { self.m.insert((a, k), v); } None => { self.clear[a.min(2) as usize] = true; self.m.retain(|k, _| k.0 != a); } } }
    fn over(&self, l: Vec<(u8, String, String)>) -> Vec<(u8, String, String)> { let mut o: BTreeMap<(u8, String), String> = l.into_iter().filter(|e| !self.clear[e.0.min(2) as usize]).map(|(a, k, v)| ((a, k), v)).collect(); for (k, v) in &self.m { match v { Some(v) => { o.insert(k.clone(), v.clone()); } None => { o.remove(k); } } } o.into_iter().map(|((a, k), v)| (a, k, v)).collect() }
}
/// Lo pendiente del historial. Es un archivo grande para lo poco que cambia, así que se escribe como mucho cada `PAUSE`.
#[derive(Default)] struct Past { all: bool, m: BTreeMap<String, Option<(String, u64, u32)>>, due: Option<Instant> }
impl Past {
    fn add(&mut self, u: String, t: String, more: bool) { if u.len() > 2000 { return; } let t: String = t.chars().take(200).collect(); let e = self.m.entry(u).or_default().get_or_insert_default(); if !t.is_empty() { e.0 = t; } e.1 = (crate::js::date::now() / 1000.) as u64; e.2 += more as u32; self.due.get_or_insert_with(|| Instant::now() + PAUSE); }
    fn cut(&mut self, u: Option<String>) { match u { Some(u) => { self.m.insert(u, None); } None => { self.m.clear(); self.all = true; } } self.due = Some(Instant::now()); }
    fn over(&self, l: Vec<Seen>) -> Vec<Seen> { let mut o: BTreeMap<String, (String, u64, u32)> = l.into_iter().filter(|_| !self.all).map(|(u, t, a, n)| (u, (t, a, n))).collect(); for (u, x) in &self.m { match x { None => { o.remove(u); } Some((t, a, n)) => { let e = o.entry(u.clone()).or_default(); if !t.is_empty() { e.0.clone_from(t); } e.1 = e.1.max(*a); e.2 = e.2.saturating_add(*n); } } } let mut o: Vec<Seen> = o.into_iter().map(|(u, (t, a, n))| (u, t, a, n)).collect(); o.sort_by(|a, b| b.2.cmp(&a.2)); o.truncate(MOST); o }
}
fn work(p: &Place, rx: &Receiver<Job>) {
    let (mut c, mut s): (Vec<(Cookie, bool)>, BTreeMap<String, Diff>) = Default::default(); let mut bye: Option<Sender<()>> = None; let mut vows: Vec<Vow> = vec![]; let (mut past, mut stars, mut tabs, mut keys): (Past, Vec<(String, Option<String>)>, Option<Tabs>, Vec<(String, String, Option<String>)>) = Default::default(); p.prune(); if p.sealed() && p.dir.join(KEYS).exists() { p.toss(KEYS); }   // se cortó justo al poner la maestra
    loop {
        let first = match past.due { None => match rx.recv() { Ok(j) => Some(j), Err(_) => return }, Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) { Ok(j) => Some(j), Err(RecvTimeoutError::Timeout) => None, Err(_) => return } };
        let till = Instant::now() + WAIT; if let Some(mut j) = first { loop {
            match j { Job::Seen(u, t, more) => past.add(u, t, more), Job::Unseen(u) => { past.cut(u); break; } Job::Star(u, t) => { stars.retain(|s| s.0 != u); stars.push((u, t)); } Job::Pass(s, u, k) => keys.push((s, u, k)), Job::Tabs(t) => tabs = Some(t), Job::Look(t) => { let _ = t.send(past.over(p.read(PAST).ok().flatten().unwrap_or_default())); } Job::Cookies(l) => c.extend(l), Job::Vows(l) => vows = l, Job::Site(n, x) => s.entry(n).or_default().add(x), Job::Now(t) => { bye = Some(t); break; } Job::Wipe => { c.clear(); s.clear(); vows.clear(); for f in [VOWS, COOKIES, SITES] { p.toss(f); } } }
            match rx.recv_timeout(till.saturating_duration_since(Instant::now())) { Ok(x) => j = x, Err(_) => break }
        } }
        if !c.is_empty() { if let Ok(l) = p.read::<Vec<Cookie>>(COOKIES) { let mut l = l.unwrap_or_default(); for (x, gone) in &c { l.retain(|k| !k.twin(x)); if !gone { l.push(x.clone()); } } if p.write(COOKIES, &l) { c.clear(); } } }
        s.retain(|n, d| { let f = p.file(n); let Ok(l) = p.read(&f) else { return true }; let l = d.over(l.unwrap_or_default()); if l.is_empty() { p.toss(&f); false } else { !p.write(&f, &l) } });   // lo que no se ha podido escribir espera a la próxima
        tabs.take_if(|t| p.write(TABS, t));
        if !vows.is_empty() { if let Ok(l) = p.read::<Vec<Vow>>(VOWS) { let mut m: BTreeMap<String, (u64, bool)> = l.unwrap_or_default().into_iter().map(|(h, a, b)| (h, (a, b))).collect(); for (h, a, b) in &vows { if *a == 0 || m.get(h).is_none_or(|x| x.0 <= *a) { m.insert(h.clone(), (*a, *b)); } } let now = (crate::js::date::now() / 1000.) as u64; if p.write(VOWS, &m.into_iter().filter(|x| x.1.0 > now).map(|(h, (a, b))| (h, a, b)).collect::<Vec<Vow>>()) { vows.clear(); } } }
        if !stars.is_empty() { if let Ok(l) = p.read::<Vec<(String, String)>>(STARS) { let mut l = l.unwrap_or_default(); for (u, t) in &stars { l.retain(|x| x.0 != *u); if let Some(t) = t { l.push((u.clone(), t.clone())); } } if p.write(STARS, &l) { stars.clear(); } } }
        if !keys.is_empty() { if let Ok(l) = p.keys() { if l.is_none() && let Ok(b) = std::fs::read(p.dir.join(KEYS)) { write(&p.dir.join("claves.anterior.dat"), Some(&b)); }   /* lo que hay no se puede abrir: se aparta, no se pisa */ let mut l = l.unwrap_or_default(); for (s, u, k) in &keys { l.retain(|x| (&x.0, &x.1) != (s, u)); if let Some(k) = k { l.push((s.clone(), u.clone(), k.clone(), (crate::js::date::now() / 1000.) as u64)); } } if p.keep_keys(&l) { keys.clear(); } } }
        if past.due.is_some_and(|t| bye.is_some() || t <= Instant::now()) { let l = if past.all { Ok(None) } else { p.read::<Vec<Seen>>(PAST) }; if l.is_ok_and(|l| p.write(PAST, &past.over(l.unwrap_or_default()))) { past = Past::default(); } else { past.due = Some(Instant::now() + PAUSE); } }
        if let Some(t) = bye.take() { let _ = t.send(()); }
    }
}
pub struct Kept { at: Arc<Place>, tx: Sender<Job> }
impl Kept {
    pub fn new(dir: PathBuf, key: [u8; 32]) -> Kept { let (tx, rx) = channel(); let at = Arc::new(Place { dir, key, master: Mutex::new(None) }); let p = at.clone(); let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || work(&p, &rx)); Kept { at, tx } }
    pub fn cookies(&self) -> Vec<Cookie> { self.at.read(COOKIES).ok().flatten().unwrap_or_default() }
    pub fn site(&self, s: &str) -> Vec<(u8, String, String)> { self.at.read(&self.at.file(s)).ok().flatten().unwrap_or_default() }
    pub fn vows(&self) -> Vec<Vow> { self.at.read(VOWS).ok().flatten().unwrap_or_default() }
    pub fn vow(&self, l: Vec<Vow>) { let _ = self.tx.send(Job::Vows(l)); }
    pub fn bake(&self, l: Vec<(Cookie, bool)>) { let _ = self.tx.send(Job::Cookies(l)); }
    pub fn note(&self, site: &str, c: Change) { let _ = self.tx.send(Job::Site(site.into(), c)); }
    pub fn seen(&self, url: &str, title: &str, more: bool) { let _ = self.tx.send(Job::Seen(url.into(), title.into(), more)); }
    pub fn unseen(&self, url: Option<String>) { let _ = self.tx.send(Job::Unseen(url)); }
    pub fn star(&self, url: &str, name: Option<String>) { let _ = self.tx.send(Job::Star(url.into(), name)); }
    pub fn tabs(&self, t: Tabs) { let _ = self.tx.send(Job::Tabs(t)); }
    /// El historial, de lo más reciente a lo más antiguo.
    pub fn look(&self) -> Vec<Seen> { let (t, r) = channel(); let _ = self.tx.send(Job::Look(t)); r.recv_timeout(Duration::from_secs(1)).unwrap_or_default() }
    pub fn stars(&self) -> Vec<(String, String)> { self.at.read(STARS).ok().flatten().unwrap_or_default() }
    /// Las contraseñas, de la más antigua a la más reciente. No se tienen en memoria: se leen cada vez que hacen falta.
    pub fn keys(&self) -> Vec<Pass> { self.at.keys().ok().flatten().unwrap_or_default() }
    /// ¿Hay contraseña maestra? Y si la hay, si ya la ha escrito la persona.
    pub fn sealed(&self) -> Option<bool> { self.at.sealed().then(|| self.at.master().is_some()) }
    /// La persona la escribe. Falso: no es esa.
    pub fn unseal(&self, w: &str) -> bool { let Ok(Some((salt, turns, b))) = self.at.read::<Shut>(SHUT) else { return false }; let k = Place::grind(w, &salt, turns); let ok = plat::unlock(&k, KEYS, b).is_some(); if ok { *self.at.master() = Some(k); } ok }
    /// Pone la maestra, o la quita, con las contraseñas abiertas.
    pub fn seal(&self, w: Option<&str>) -> bool {
        self.now(); let p = &self.at; let Ok(l) = p.keys() else { return false }; let l = l.unwrap_or_default(); let Some(w) = w else { let ok = p.write(KEYS, &l); if ok { p.toss(SHUT); *p.master() = None; } return ok };
        let mut salt = vec![0; 16]; plat::random(&mut salt); let k = Place::grind(w, &salt, TURNS); let ok = p.shut(&k, salt, TURNS, &l); if ok { p.toss(KEYS); *p.master() = Some(k); } ok
    }
    /// No se acuerda de la maestra: se van con ella.
    pub fn lose(&self) { self.now(); self.at.toss(SHUT); *self.at.master() = None; }
    /// Guarda una, o la quita, y espera a que esté en el disco.
    pub fn key(&self, site: &str, user: &str, pass: Option<String>) { let _ = self.tx.send(Job::Pass(site.into(), user.into(), pass)); self.now(); }
    /// Unas cuantas de golpe.
    pub fn keys_in(&self, l: Vec<(String, String, String)>) { for (s, u, p) in l { let _ = self.tx.send(Job::Pass(s, u, Some(p))); } self.now(); }
    pub fn last(&self) -> Tabs { self.at.read(TABS).ok().flatten().unwrap_or_default() }
    pub fn wipe(&self) { let _ = self.tx.send(Job::Wipe); self.now(); }
    /// Al cerrar: que esté todo en el disco.
    pub fn now(&self) { let (t, r) = channel(); if self.tx.send(Job::Now(t)).is_ok() { let _ = r.recv_timeout(Duration::from_secs(3)); } }
    /// Cuántos sitios tienen algo guardado, y cuánto ocupa.
    pub fn size(&self) -> (usize, u64) { std::fs::read_dir(self.at.dir.join(SITES)).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).fold((0, 0), |a, m| (a.0 + 1, a.1 + m.len())) }
}

#[cfg(all(test, windows))] mod tests {
    use super::*; use crate::cookies::Jar; use crate::net::parse;
    /// Lo que queda de una vez para otra, sin la llave no se lee, y dos navegadores a la vez no se pisan.
    #[test] fn guardado_entre_sesiones() {
        let d = crate::tests::dir("guardado"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let u = parse(b"https://www.uno.example/").unwrap(); let open = |k: u8| { let k = Kept::new(d.clone(), [k; 32]); let mut j = Jar::default(); j.fill(k.cookies()); (k, j) }; let save = |k: &Kept, j: &mut Jar| { k.bake(j.changes()); k.now(); };
        let (a, mut ja) = open(7); let (b, mut jb) = open(7); for s in ["sesion=abc; Max-Age=9999; HttpOnly", "corta=1", "vieja=1; Max-Age=9999"] { ja.set(&u, s, true); } save(&a, &mut ja); assert!(ja.changes().is_empty());
        jb.set(&u, "otra=2; Max-Age=9999", true); save(&b, &mut jb); ja.set(&u, "vieja=; Max-Age=0", true); save(&a, &mut ja); let (_, j) = open(7); assert_eq!((j.sent(&u, 0), j.seen(&u)), ("sesion=abc; otra=2".into(), "otra=2".into()));   // la que no tiene fecha dura lo que el navegador abierto
        let raw = std::fs::read(d.join(COOKIES)).unwrap(); assert!(!raw.windows(6).any(|w| w == b"sesion" || w == b"uno.ex")); let (_, j) = open(8); assert_eq!(j.sent(&u, 0), ""); let mut bad = raw.clone(); let n = bad.len() - 3; bad[n] ^= 1; std::fs::write(d.join(COOKIES), &bad).unwrap(); assert_eq!(open(7).1.sent(&u, 0), ""); std::fs::write(d.join(COOKIES), &raw).unwrap();
        let (s, t) = ("https://uno.example", "https://dos.example"); let set = |k: &Kept, s: &str, a: u8, n: &str, v: Option<&str>| k.note(s, (a, Some(n.into()), v.map(Into::into))); set(&a, s, 0, "x", Some("1")); set(&a, s, 2, "@base", Some("{}")); a.now(); set(&b, s, 0, "y", Some("ñ")); b.now(); set(&a, s, 0, "x", None); set(&a, t, 0, "z", Some("9")); a.now();
        let e = |a: u8, k: &str, v: &str| (a, k.to_string(), v.to_string()); assert_eq!((b.site(s), b.site(t), b.size().0), (vec![e(0, "y", "ñ"), e(2, "@base", "{}")], vec![e(0, "z", "9")], 2)); a.note(s, (0, None, None)); set(&a, s, 0, "w", Some("5")); a.now(); assert_eq!(a.site(s), [e(0, "w", "5"), e(2, "@base", "{}")]); a.note(t, (0, None, None)); a.now(); assert_eq!(a.size().0, 1);
        // los sitios que piden ir siempre cifrados: juntos, sin los que se arrepienten ni los que caducan, y sin que se lea cuáles son
        let far = (crate::js::date::now() / 1000.) as u64 + 9999; let v = |h: &str, n: u64| (h.to_string(), n, true); a.vow(vec![v("uno.example", far), v("viejo.example", 5)]); a.now(); b.vow(vec![v("dos.example", far)]); b.now(); assert_eq!(a.vows(), [v("dos.example", far), v("uno.example", far)]); a.vow(vec![v("uno.example", 0)]); a.now(); assert_eq!(b.vows(), [v("dos.example", far)]); assert!(!std::fs::read(d.join(VOWS)).unwrap().windows(4).any(|w| w == b"dos."));
        // el archivo de un sitio no vale para otro, y borrarlo todo no deja nada
        let (f, g) = (d.join(a.at.file(s)), d.join(a.at.file(t))); std::fs::copy(&f, &g).unwrap(); assert!(a.site(t).is_empty() && !a.site(s).is_empty()); a.wipe(); assert_eq!((a.size(), a.cookies().len(), d.join(COOKIES).exists(), a.vows().len()), ((0, 0), 0, false, 0));
    }
    /// Las contraseñas: cifradas, sin pisarse entre dos navegadores, y no se van al cerrar las sesiones.
    #[test] fn contrasenas_guardadas() {
        let d = crate::tests::dir("claves"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let open = |k: u8| Kept::new(d.clone(), [k; 32]); let (a, b) = (open(7), open(7)); let see = |k: &Kept| k.keys().into_iter().map(|k| format!("{} {} {}", k.0, k.1, k.2)).collect::<Vec<_>>(); let (s, t) = ("https://uno.example", "https://dos.example");
        a.key(s, "ana", Some("pájaro-9".into())); b.key(t, "ana", Some("otra".into())); a.key(s, "luis", Some("x".into())); assert_eq!(see(&b), ["https://uno.example ana pájaro-9", "https://dos.example ana otra", "https://uno.example luis x"]);
        b.key(s, "ana", Some("nueva".into())); a.key(s, "luis", None); a.key(t, "", Some(String::new())); assert_eq!(see(&a), ["https://dos.example ana otra", "https://uno.example ana nueva", "https://dos.example  "]);
        let raw = std::fs::read(d.join(KEYS)).unwrap(); assert!(!["nueva", "ana", "uno.example"].iter().any(|w| raw.windows(w.len()).any(|x| x == w.as_bytes()))); assert!(open(8).keys().is_empty()); a.wipe(); assert_eq!(see(&open(7)).len(), 3);
        // el archivo de las contraseñas no vale como otro, ni otro como el de las contraseñas
        std::fs::copy(d.join(KEYS), d.join(STARS)).unwrap(); assert!(a.stars().is_empty()); let mut bad = raw.clone(); let n = bad.len() / 2; bad[n] ^= 1; std::fs::write(d.join(KEYS), &bad).unwrap(); assert!(a.keys().is_empty()); a.key(s, "eva", Some("y".into())); assert_eq!((see(&a).len(), std::fs::read(d.join("claves.anterior.dat")).unwrap() == bad), (1, true));
        // con una maestra, la llave del equipo ya no basta: ni para leerlas ni para pisarlas
        assert!(a.sealed().is_none() && a.seal(Some("la maestra 1")) && a.sealed() == Some(true) && see(&a).len() == 1 && !d.join(KEYS).exists()); a.key(t, "ana", Some("z".into())); assert_eq!(see(&a).len(), 2); let c = open(7); c.key(t, "malo", Some("m".into())); assert!(c.sealed() == Some(false) && c.keys().is_empty() && !c.unseal("la maestra 2") && !c.unseal("") && !c.seal(None) && !c.seal(Some("otra maestra")) && see(&a).len() == 2);
        assert!(c.unseal("la maestra 1")); assert_eq!(see(&c)[..2], see(&a)[..2]); std::fs::write(d.join(KEYS), "resto").unwrap(); let e = open(7); e.now(); assert!(!d.join(KEYS).exists() && !open(8).unseal("la maestra 1")); assert!(c.seal(None) && c.sealed().is_none() && e.sealed().is_none() && see(&e)[..2] == see(&c)[..2]); assert!(a.seal(Some("la maestra 3"))); a.lose(); assert!(a.sealed().is_none() && a.keys().is_empty());
    }
}
