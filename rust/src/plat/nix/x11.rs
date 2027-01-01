//! La ventana en Linux. Habla el protocolo X11 por su tubo, sin bibliotecas; en los escritorios con Wayland entra por Xwayland, que va incluido en ellos.
use super::desk::{Ev, Glass};
use crate::app::{Cursor, Key, Mods};
use crate::paint::Canvas;
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::rc::Rc;

fn u16_(b: &[u8], i: usize) -> u16 { b.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) }
fn i16_(b: &[u8], i: usize) -> i32 { u16_(b, i) as i16 as i32 }
fn u32_(b: &[u8], i: usize) -> u32 { b.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
fn pad(n: usize) -> usize { n.wrapping_neg() & 3 }
enum Pipe { Local(UnixStream), Far(std::net::TcpStream) }
impl Pipe { fn fd(&self) -> RawFd { match self { Pipe::Local(s) => s.as_raw_fd(), Pipe::Far(s) => s.as_raw_fd() } } fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { match self { Pipe::Local(s) => s.read(b), Pipe::Far(s) => s.read(b) } } fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { match self { Pipe::Local(s) => s.write(b), Pipe::Far(s) => s.write(b) } } }
/// Nombres que hay que preguntar al servidor, por orden.
const NAMES: [&str; 21] = ["WM_PROTOCOLS", "WM_DELETE_WINDOW", "_NET_WM_NAME", "UTF8_STRING", "CLIPBOARD", "TARGETS", "INCR", "PLUME", "_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN", "_NET_WM_STATE_DEMANDS_ATTENTION", "_NET_WM_PID", "_GTK_THEME_VARIANT", "image/png", "_NET_WM_PING", "text/plain;charset=utf-8", "_NET_WM_ICON", "x-kde-passwordManagerHint", "_NET_ACTIVE_WINDOW", "_NET_WM_STATE_HIDDEN", "PLUME_OPEN"];
const fn name(s: &str) -> usize { let mut i = 0; while i < NAMES.len() { let (a, b) = (NAMES[i].as_bytes(), s.as_bytes()); if a.len() == b.len() { let mut k = 0; while k < a.len() && a[k] == b[k] { k += 1; } if k == a.len() { return i; } } i += 1; } panic!() }
macro_rules! at { ($s:expr, $n:literal) => { $s.names[const { name($n) }] } }
pub struct X { p: Pipe, out: Vec<u8>, inb: Vec<u8>, got: usize, seq: u16, pub evs: VecDeque<Vec<u8>>, base: u32, mask: u32, next: u32, big: usize, root: u32, win: u32, gc: u32, names: [u32; NAMES.len()], keys: Vec<u32>, per: usize, first: u8, down: HashSet<u8>, dead: u32, cursors: Vec<(Cursor, u32)>, shape: Option<Cursor>, copied: (String, bool), incr: Option<(u32, Vec<u8>)>, time: u32, size: (i32, i32), pub w: i32, pub h: i32, pub dpi: f32, tie: bool, pub dead_line: bool }
impl X {
    /// Abre la pantalla que diga `DISPLAY`, con su ventana. Nada: aquí no hay.
    /// `known`: a esta ventana le llegan los enlaces de otros programas.
    pub fn open(known: bool) -> Option<X> { let mut x = X::dial()?; x.build(known)?; Some(x) }
    fn dial() -> Option<X> {
        let d = std::env::var("DISPLAY").ok()?; let (host, n) = d.rsplit_once(':')?; let n: u16 = n.split('.').next()?.parse().ok()?; let local = host.is_empty() || host == "unix" || host.starts_with('/');
        let p = if local { let path = format!("/tmp/.X11-unix/X{n}"); use std::os::linux::net::SocketAddrExt; Pipe::Local(UnixStream::connect(&path).ok().or_else(|| UnixStream::connect_addr(&std::os::unix::net::SocketAddr::from_abstract_name(&path).ok()?).ok())?) } else { Pipe::Far(std::net::TcpStream::connect((host, 6000 + n)).ok()?) };
        match &p { Pipe::Local(s) => s.set_nonblocking(true), Pipe::Far(s) => s.set_nodelay(true).and_then(|_| s.set_nonblocking(true)) }.ok()?;
        let mut x = X { p, out: vec![], inb: vec![], got: 0, seq: 0, evs: VecDeque::new(), base: 0, mask: 0, next: 0, big: 65535 * 4, root: 0, win: 0, gc: 0, names: [0; NAMES.len()], keys: vec![], per: 0, first: 8, down: HashSet::new(), dead: 0, cursors: vec![], shape: None, copied: Default::default(), incr: None, time: 0, size: (0, 0), w: 1100, h: 760, dpi: 1., tie: false, dead_line: false };
        let (an, av) = cookie(n).map_or((vec![], vec![]), |c| (b"MIT-MAGIC-COOKIE-1".to_vec(), c)); let mut b = vec![b'l', 0, 11, 0, 0, 0]; for v in [an.len(), av.len(), 0] { b.extend((v as u16).to_le_bytes()); } for v in [an, av] { b.extend(&v); b.resize(b.len() + pad(v.len()), 0); } x.out = b; x.push();
        let h = x.need(8)?; let s = x.need(u16_(&h, 6) as usize * 4)?; if h[0] != 1 { return None; } (x.base, x.mask) = (u32_(&s, 4), u32_(&s, 8)); let (vendor, formats) = (u16_(&s, 16) as usize, *s.get(21)? as usize); let last = *s.get(27)?; x.first = *s.get(26)?; let r = 32 + vendor + pad(vendor) + formats * 8; x.root = u32_(&s, r); if s.get(r + 38).is_none_or(|d| *d != 24 && *d != 32) { return None; } let size = (u16_(&s, r + 20) as i32, u16_(&s, r + 22) as i32);
        for n in NAMES { x.req(16, 0, &[&(n.len() as u16).to_le_bytes(), &[0, 0], n.as_bytes()]); } for i in 0..NAMES.len() { let r = x.reply(x.seq.wrapping_sub((NAMES.len() - 1 - i) as u16))?; x.names[i] = u32_(&r, 8); }
        if let Some(op) = x.ext("BIG-REQUESTS") { x.req(op, 0, &[]); if let Some(r) = x.reply(x.seq) { x.big = (u32_(&r, 8) as usize * 4).min(8 << 20); } }
        if let Some(op) = x.ext("XKEYBOARD") { x.req(op, 0, &[&[1, 0, 0, 0]]); x.reply(x.seq); x.req(op, 21, &[&u32s(&[0x100, 1, 1, 0, 0, 0])]); x.reply(x.seq); }   // que soltar una tecla sea soltarla, no que se repite
        x.keymap(last); x.size = size; Some(x)
    }
    fn build(&mut self, known: bool) -> Option<()> {
        self.dpi = self.scale(); (self.w, self.h) = (((1180. * self.dpi) as i32).min(self.size.0 * 9 / 10), ((800. * self.dpi) as i32).min(self.size.1 * 85 / 100)); self.win = self.id(); self.gc = self.id(); let at = ((self.size.0 - self.w) / 2, (self.size.1 - self.h) / 3); let (win, root) = (self.win, self.root);
        self.req(1, 0, &[&u32s(&[win, root]), &u16s(&[at.0, at.1, self.w, self.h, 0, 1]), &u32s(&[0, 0x10 | 0x800, 1, 0x62_807F])]); self.req(55, 0, &[&u32s(&[self.gc, win, 0])]);
        let (utf, pid) = (at!(self, "UTF8_STRING"), std::process::id()); self.prop(67, 31, 8, b"plume\0Plume\0"); self.prop(at!(self, "WM_PROTOCOLS"), 4, 32, &u32s(&[at!(self, "WM_DELETE_WINDOW"), at!(self, "_NET_WM_PING")])); self.prop(at!(self, "_NET_WM_PID"), 6, 32, &u32s(&[pid])); self.prop(at!(self, "_GTK_THEME_VARIANT"), utf, 8, b"dark"); let mut hints = [0u32; 18]; hints[0] = 16 | 512; (hints[5], hints[6], hints[17]) = (400, 260, 1); self.prop(40, 41, 32, &u32s(&hints)); self.prop(at!(self, "_NET_WM_ICON"), 6, 32, &icon());
        if known { let (w, a) = (self.win, self.names[self.names.len() - 1]); self.req(22, 0, &[&u32s(&[w, a, 0])]); } self.push(); Some(())
    }
    pub fn show(&mut self) { let w = self.win; self.req(8, 0, &[&u32s(&[w])]); self.push(); }
    pub fn fd(&self) -> RawFd { self.p.fd() }
    fn id(&mut self) -> u32 { self.next += 1; self.base | (self.next & self.mask) }
    fn req(&mut self, op: u8, b: u8, parts: &[&[u8]]) { let n: usize = parts.iter().map(|p| p.len()).sum(); let all = (4 + n).div_ceil(4); self.out.extend([op, b]); if all > 0xFFFF { self.out.extend([0, 0]); self.out.extend((all as u32 + 1).to_le_bytes()); } else { self.out.extend((all as u16).to_le_bytes()); } for p in parts { self.out.extend_from_slice(p); } self.out.resize(self.out.len() + pad(n), 0); self.seq = self.seq.wrapping_add(1); if self.out.len() > 1 << 20 { self.push(); } }
    /// Manda lo pendiente. Mientras el servidor no acepta más, se le va escuchando: si no, podrían esperarse el uno al otro.
    fn push(&mut self) { let b = std::mem::take(&mut self.out); let mut at = 0; while at < b.len() && !self.dead_line { match self.p.write(&b[at..]) { Ok(0) => self.dead_line = true, Ok(n) => at += n, Err(e) if e.kind() == ErrorKind::WouldBlock => { self.hear(); let mut p = [super::Poll { fd: self.p.fd(), want: 5, got: 0 }]; super::rest_on(&mut p, 1000); } Err(e) if e.kind() == ErrorKind::Interrupted => {} Err(_) => self.dead_line = true } } self.out = b; self.out.clear(); }
    fn hear(&mut self) { if self.got > 0 { self.inb.drain(..self.got); self.got = 0; } loop { let o = self.inb.len(); self.inb.resize(o + (16 << 10), 0); let r = self.p.read(&mut self.inb[o..]); self.inb.truncate(o + *r.as_ref().unwrap_or(&0)); match r { Ok(0) => { self.dead_line = true; return; } Ok(_) => {} Err(e) if e.kind() == ErrorKind::Interrupted => {} Err(e) => { if e.kind() != ErrorKind::WouldBlock { self.dead_line = true; } return; } } } }
    fn need(&mut self, n: usize) -> Option<Vec<u8>> { while self.inb.len() - self.got < n { if self.dead_line { return None; } let was = self.inb.len() - self.got; self.hear(); if self.inb.len() - self.got == was { let mut p = [super::Poll { fd: self.p.fd(), want: 1, got: 0 }]; if !super::rest_on(&mut p, 8000) { self.dead_line = true; return None; } } } let b = self.inb[self.got..self.got + n].to_vec(); self.got += n; Some(b) }
    fn packet(&mut self) -> Option<Vec<u8>> { let mut b = self.need(32)?; if b[0] == 1 || b[0] & 127 == 35 { b.extend(self.need(u32_(&b, 4) as usize * 4)?); } Some(b) }
    /// La respuesta a esa petición; lo que llegue mientras tanto queda en la cola. Nada: la ha rechazado.
    fn reply(&mut self, seq: u16) -> Option<Vec<u8>> { self.push(); loop { let b = self.packet()?; match b[0] { 1 if u16_(&b, 2) == seq => return Some(b), 1 => {} 0 if u16_(&b, 2) == seq => return None, 0 => {} _ => self.evs.push_back(b) } } }
    /// Los avisos que hayan llegado.
    pub fn take(&mut self) -> Vec<Vec<u8>> { self.hear(); while self.inb.len() - self.got >= 32 { let n = self.inb[self.got]; let b = &self.inb[self.got..]; if (n == 1 || n & 127 == 35) && b.len() < 32 + u32_(b, 4) as usize * 4 { break; } match self.packet() { Some(b) if b[0] > 1 => self.evs.push_back(b), _ => {} } } self.evs.drain(..).collect() }
    fn ext(&mut self, n: &str) -> Option<u8> { self.req(98, 0, &[&(n.len() as u16).to_le_bytes(), &[0, 0], n.as_bytes()]); let r = self.reply(self.seq)?; (r[8] == 1).then_some(r[9]) }
    fn prop_on(&mut self, w: u32, p: u32, kind: u32, bits: u8, b: &[u8]) { let n = b.len() as u32 / (bits as u32 / 8); self.req(18, 0, &[&u32s(&[w, p, kind]), &[bits, 0, 0, 0], &n.to_le_bytes(), b]); } fn prop(&mut self, p: u32, kind: u32, bits: u8, b: &[u8]) { self.prop_on(self.win, p, kind, bits, b); }
    fn read_prop(&mut self, w: u32, p: u32, del: bool) -> Option<(u32, Vec<u8>)> { self.req(20, del as u8, &[&u32s(&[w, p, 0, 0, 40 << 20])]); let r = self.reply(self.seq)?; let n = u32_(&r, 16) as usize * (r[1] as usize / 8); Some((u32_(&r, 8), r.get(32..32 + n)?.to_vec())) }
    /// Lo grandes que quiere las cosas la persona: lo apunta su escritorio.
    fn scale(&mut self) -> f32 { let t = self.read_prop(self.root, 23, false).map_or(String::new(), |p| String::from_utf8_lossy(&p.1).into_owned()); let dpi = t.lines().find_map(|l| l.strip_prefix("Xft.dpi:")?.trim().parse::<f32>().ok()).map(|d| d / 96.); dpi.or_else(|| std::env::var("GDK_SCALE").ok()?.parse().ok()).unwrap_or(1.).clamp(0.75, 4.) }

    // ---------- teclado ----------
    fn keymap(&mut self, last: u8) { let n = last - self.first + 1; self.req(101, 0, &[&[self.first, n, 0, 0]]); if let Some(r) = self.reply(self.seq) { self.per = r[1] as usize; self.keys = r[32..].chunks_exact(4).map(|c| u32_(c, 0)).collect(); } }
    fn sym(&self, code: u8, level: usize) -> u32 { (code as usize).checked_sub(self.first as usize).filter(|_| level < self.per).and_then(|c| self.keys.get(c * self.per + level)).copied().unwrap_or(0) }
    /// Qué tecla es y qué escribe, con lo que haya apretado a la vez.
    fn key(&mut self, code: u8, st: u16, press: bool) -> (Option<Key>, Option<String>) {
        let (shift, caps, third) = (st & 1 != 0, st & 2 != 0, st & 0x80 != 0); let g = if st >> 13 & 3 == 1 { 2 } else { 0 }; let (low, high) = (self.sym(code, g), self.sym(code, g + 1)); let up = shift != (caps && letter(low).is_some_and(char::is_alphabetic)); let mut s = if third { let t = self.sym(code, 4 + shift as usize); if t == 0 { self.sym(code, 4) } else { t } } else if up && high != 0 { high } else { low };
        if (0xFFAA..=0xFFB9).contains(&high) || (0xFFAA..=0xFFB9).contains(&low) { s = if st & 0x10 != 0 && !shift { if (0xFFAA..=0xFFB9).contains(&high) { high } else { low } } else if (0xFFAA..=0xFFB9).contains(&low) { high } else { low }; }   // el teclado de números
        let k = match s { 0xFF08 => Key::Back, 0xFF09 | 0xFE20 => Key::Tab, 0xFF0D | 0xFF8D => Key::Enter, 0xFF1B => Key::Esc, 0xFF50 | 0xFF95 => Key::Home, 0xFF51 | 0xFF96 => Key::Left, 0xFF52 | 0xFF97 => Key::Up, 0xFF53 | 0xFF98 => Key::Right, 0xFF54 | 0xFF99 => Key::Down, 0xFF55 | 0xFF9A => Key::PageUp, 0xFF56 | 0xFF9B => Key::PageDown, 0xFF57 | 0xFF9C => Key::End, 0xFFFF | 0xFF9F => Key::Del, 0xFFC0 => Key::F3, 0xFFC1 => Key::F4, 0xFFC2 => Key::F5, 0xFFC3 => Key::F6, 0xFFC8 => Key::F11, 0xFFC9 => Key::F12, 0xFFE1 | 0xFFE2 => Key::Shift, 0xFFE3 | 0xFFE4 => Key::Ctrl, 0x20 => Key::Space, _ => Key::Sign('\0', 0) };
        if k != Key::Sign('\0', 0) { let t = if k == Key::Space { let d = std::mem::take(&mut self.dead); Some(if d > 0 { spare(d).to_string() } else { " ".into() }) } else { None }; return (Some(k), t.filter(|_| press)); }
        let dead = (0xFE50..=0xFE5C).contains(&s); if dead && press { if self.dead == s { self.dead = 0; return (Some(Key::Sign('\0', place(code))), Some(spare(s).into())); } self.dead = s; } let c = letter(s); let vk = place(code); let plain = letter(low).filter(char::is_ascii_alphanumeric); let odd = (shift && st & 4 == 0 && !vk.is_ascii_alphabetic()) || third;
        let k = if dead { Some(Key::Sign('\0', vk)) } else if odd { c.map(|c| Key::Sign(c, vk)) } else if let Some(c) = plain { Some(Key::Char(c.to_ascii_uppercase())) } else if vk.is_ascii_alphanumeric() { Some(Key::Char(vk as char)) } else { match c { Some('+') => Some(Key::Plus), Some('-') => Some(Key::Minus), c => c.map(|c| Key::Sign(c, vk)) } };
        let t = c.filter(|_| press && !dead).map(|c| { let d = std::mem::take(&mut self.dead); if d == 0 { c.to_string() } else { joined(d, c).map_or_else(|| format!("{}{c}", spare(d)), String::from) } }); (k, t)
    }

    // ---------- lo que pasa ----------
    fn message(&mut self, to: u32, w: u32, kind: u32, d: [u32; 5], mask: u32) { self.req(25, 0, &[&u32s(&[to, mask]), &[33, 32, 0, 0], &u32s(&[w, kind]), &u32s(&d)]); }
    fn state(&mut self, on: bool, what: u32) { let (r, w, s) = (self.root, self.win, at!(self, "_NET_WM_STATE")); self.message(r, w, s, [on as u32, what, 0, 1, 0], 0x18_0000); self.push(); }
    /// Traduce un aviso del servidor.
    pub fn heard(&mut self, b: &[u8], out: &mut Vec<Ev>) {
        let m = |s: u16| Mods { ctrl: s & 4 != 0, alt: s & 8 != 0, shift: s & 1 != 0 }; let st = u16_(b, 28); let (x, y) = (i16_(b, 24), i16_(b, 26));
        match b[0] & 127 {
            2 | 3 => { let (press, code) = (b[0] & 127 == 2, b[1]); self.time = u32_(b, 4); let how = if press { !self.down.insert(code) as u8 } else { self.down.remove(&code); 2 }; let (k, t) = self.key(code, st, press); out.push(Ev::Key(k, m(st), how, t)); }
            k @ (4 | 5) => { self.time = u32_(b, 4); let press = k == 4; match b[1] { n @ 1..=3 => { let n = n - 1; out.push(if press { Ev::Down(x, y, n, m(st)) } else { Ev::Up(x, y, n, m(st)) }); } n @ 4..=7 if press => { let mut k = m(st); if n > 5 { k.shift = true; } out.push(Ev::Move(x, y)); out.push(Ev::Wheel(if n % 2 == 0 { 120. } else { -120. }, k)); } n @ (8 | 9) if press => out.push(Ev::Go(n == 8)), _ => {} } }
            6 => if self.tie { let (cx, cy) = (self.w / 2, self.h / 2); if (x, y) != (cx, cy) { out.push(Ev::Shove(x - cx, y - cy)); let w = self.win; self.req(41, 0, &[&u32s(&[0, w]), &u16s(&[0, 0, 0, 0, cx, cy])]); } } else { if let Some(Ev::Move(a, b)) = out.last_mut() { (*a, *b) = (x, y); } else { out.push(Ev::Move(x, y)); } },
            8 => out.push(Ev::Leave), 9 | 10 if b[1] != 5 => { let on = b[0] & 127 == 9; if !on { self.down.clear(); } out.push(Ev::Focus(on)); }
            12 => if u16_(b, 16) == 0 { out.push(Ev::Size(self.w, self.h, self.dpi)); }, 18 => out.push(Ev::Shown(false)), 19 => out.push(Ev::Shown(true)), 22 => { let s = (u16_(b, 20) as i32, u16_(b, 22) as i32); if s != (self.w, self.h) { (self.w, self.h) = s; out.push(Ev::Size(s.0, s.1, self.dpi)); } } 34 => { let last = (self.first as usize + self.keys.len() / self.per.max(1)).min(256) as u8; self.keymap(last.wrapping_sub(1)); }
            28 if u32_(b, 8) == at!(self, "PLUME_OPEN") => if b[16] == 0 && let Some((_, v)) = self.read_prop(self.win, u32_(b, 8), true) { for u in String::from_utf8_lossy(&v).split('\0').filter(|u| crate::app::web(u)) { out.push(Ev::Open(u.into())); } let f = at!(self, "_NET_ACTIVE_WINDOW"); let (r, w, t) = (self.root, self.win, self.time); self.message(r, w, f, [1, t, 0, 0, 0], 0x18_0000); self.push(); },
            28 => if let Some((p, mut got)) = self.incr.take() { if u32_(b, 8) == p && b[16] == 0 && let Some((_, v)) = self.read_prop(self.win, p, true) { if v.is_empty() { self.pasted(0, got, out); } else if got.len() < crate::net::BIG_MAX { got.extend(v); self.incr = Some((p, got)); } } else { self.incr = Some((p, got)); } },
            30 => self.give(b), 31 => { let p = u32_(b, 20); let want = u32_(b, 16); if p == 0 { return; } let Some((kind, v)) = self.read_prop(self.win, p, true) else { return }; if want == at!(self, "TARGETS") { let l: Vec<u32> = v.chunks_exact(4).map(|c| u32_(c, 0)).collect(); let to = ["UTF8_STRING", "text/plain;charset=utf-8", "image/png"].into_iter().map(|n| self.names[name(n)]).chain([31]).find(|t| l.contains(t)); if let Some(t) = to { self.want(t); } } else if kind == at!(self, "INCR") { self.incr = Some((p, vec![])); } else { self.pasted(want, v, out); } }
            33 => if u32_(b, 8) == at!(self, "WM_PROTOCOLS") { if u32_(b, 12) == at!(self, "WM_DELETE_WINDOW") { out.push(Ev::Close); } else if u32_(b, 12) == at!(self, "_NET_WM_PING") { let mut b = b.to_vec(); let r = self.root; b[4..8].copy_from_slice(&r.to_le_bytes()); b[0] = 33; self.req(25, 0, &[&u32s(&[r, 0x18_0000]), &b[..32]]); self.push(); } }, _ => {}
        }
    }
    fn want(&mut self, kind: u32) { let (w, c, p, t) = (self.win, at!(self, "CLIPBOARD"), at!(self, "PLUME"), self.time); self.req(24, 0, &[&u32s(&[w, c, kind, p, t])]); self.push(); }
    fn pasted(&mut self, kind: u32, v: Vec<u8>, out: &mut Vec<Ev>) { out.push(if v.starts_with(b"\x89PNG") { Ev::Pic(v) } else if kind == 31 { Ev::Paste(v.iter().map(|&c| c as char).collect()) } else { Ev::Paste(String::from_utf8_lossy(&v).trim_end_matches('\0').into()) }); }
    /// Otro programa pega lo que se copió aquí.
    fn give(&mut self, b: &[u8]) {
        let (time, who, sel, kind, mut prop) = (u32_(b, 4), u32_(b, 12), u32_(b, 16), u32_(b, 20), u32_(b, 24)); if prop == 0 { prop = kind; } let (utf, tar, mime, hint) = (at!(self, "UTF8_STRING"), at!(self, "TARGETS"), at!(self, "text/plain;charset=utf-8"), at!(self, "x-kde-passwordManagerHint"));
        if kind == tar { let mut l = vec![tar, utf, mime, 31]; if self.copied.1 { l.push(hint); } self.prop_on(who, prop, 4, 32, &u32s(&l)); } else if kind == hint && self.copied.1 { self.prop_on(who, prop, 31, 8, b"secret"); } else if (kind == utf || kind == mime || kind == 31) && self.copied.0.len() + 64 < self.big { let t = if kind == 31 { self.copied.0.chars().map(|c| if (c as u32) < 256 { c as u32 as u8 } else { b'?' }).collect() } else { self.copied.0.clone().into_bytes() }; self.prop_on(who, prop, kind, 8, &t); } else { prop = 0; }
        self.req(25, 0, &[&u32s(&[who, 0]), &[31, 0, 0, 0], &u32s(&[time, who, sel, kind, prop, 0, 0])]); self.push();
    }
    fn point(&mut self, c: Cursor) {
        let id = match self.cursors.iter().find(|k| k.0 == c) { Some(k) => k.1, None => {
            let id = self.id(); if c == Cursor::Gone { let (p, w) = (self.id(), self.win); self.req(53, 1, &[&u32s(&[p, w]), &u16s(&[1, 1])]); let g = self.id(); self.req(55, 0, &[&u32s(&[g, p, 4, 0])]); self.req(70, 0, &[&u32s(&[p, g]), &u16s(&[0, 0, 1, 1])]); self.req(93, 0, &[&u32s(&[id, p, p]), &[0; 12], &u16s(&[0, 0])]); }
            else { let f = self.id(); self.req(45, 0, &[&u32s(&[f]), &[6, 0, 0, 0], b"cursor"]); let g = match c { Cursor::Hand => 60, Cursor::Text => 152, Cursor::Cross => 34, Cursor::Move => 52, Cursor::No => 24, Cursor::Wait | Cursor::Busy => 150, Cursor::Help => 92, Cursor::Wide => 108, Cursor::Tall => 116, Cursor::Rise => 136, Cursor::Fall => 134, _ => 68u16 }; self.req(94, 0, &[&u32s(&[id, f, f]), &g.to_le_bytes(), &(g + 1).to_le_bytes(), &[0; 6], &[255; 6]]); self.req(46, 0, &[&u32s(&[f])]); } self.cursors.push((c, id)); id } };
        let w = self.win; self.req(2, 0, &[&u32s(&[w, 0x4000, id])]); self.push();
    }
}
/// Abre esa dirección en la ventana que ya hay. Falso: no hay ninguna.
pub fn hand_over(u: &str) -> bool { let Some(mut x) = X::dial() else { return false }; let a = at!(x, "PLUME_OPEN"); x.req(23, 0, &[&u32s(&[a])]); let Some(w) = x.reply(x.seq).map(|r| u32_(&r, 8)).filter(|&w| w != 0) else { return false }; let t = at!(x, "UTF8_STRING"); let b = [u.as_bytes(), &[0]].concat(); x.req(18, 2, &[&u32s(&[w, a, t]), &[8, 0, 0, 0], &(b.len() as u32).to_le_bytes(), &b]); x.req(43, 0, &[]); x.reply(x.seq).is_some() }
fn u32s(l: &[u32]) -> Vec<u8> { l.iter().flat_map(|v| v.to_le_bytes()).collect() } fn u16s(l: &[i32]) -> Vec<u8> { l.iter().flat_map(|v| (*v as u16).to_le_bytes()).collect() }
/// El permiso para entrar en esa pantalla, que deja apuntado quien abrió la sesión.
fn cookie(n: u16) -> Option<Vec<u8>> {
    let f = std::env::var_os("XAUTHORITY").map(std::path::PathBuf::from).or_else(|| Some(std::path::Path::new(&std::env::var_os("HOME")?).join(".Xauthority")))?; let b = std::fs::read(f).ok()?; let (mut i, mut any) = (0, None);
    while i + 2 < b.len() { i += 2; let mut f: [&[u8]; 4] = [&[]; 4]; for x in &mut f { let k = (*b.get(i)? as usize) << 8 | *b.get(i + 1)? as usize; *x = b.get(i + 2..i + 2 + k)?; i += 2 + k; } if f[2] == b"MIT-MAGIC-COOKIE-1" { if f[1] == n.to_string().as_bytes() { return Some(f[3].to_vec()); } if f[1].is_empty() { any = Some(f[3].to_vec()); } } } any
}
/// La pluma, a 64 puntos, como la quieren los escritorios.
fn icon() -> Vec<u8> { const B: &[u8] = include_bytes!("../../datos/pluma.svg"); let n = 64usize; crate::pics::decode(B, n as i32, n as i32).map_or(vec![], |px| u32s(&[n as u32, n as u32].into_iter().chain(px.iter().map(|&p| { let a = p >> 24; let f = |s: u32| ((p >> s & 255) * 255).checked_div(a).unwrap_or(0).min(255) << s; a << 24 | f(16) | f(8) | f(0) })).collect::<Vec<_>>())) }
/// El signo de una tecla según la lista de X.
fn letter(s: u32) -> Option<char> {
    const RU: &str = "юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ"; const GR: [(u32, u32, u32); 4] = [(0x7C1, 0x7D1, 0x391), (0x7D2, 0x7D9, 0x3A3), (0x7E1, 0x7F2, 0x3B1), (0x7F4, 0x7F9, 0x3C4)];
    match s { 0x20..=0x7E | 0xA0..=0xFF => char::from_u32(s), 0x0100_0000..=0x0110_FFFF => char::from_u32(s - 0x0100_0000), 0x20AC => Some('€'), 0x6C0..=0x6FF => RU.chars().nth(s as usize - 0x6C0), 0x6A3 => Some('ё'), 0x6B3 => Some('Ё'), 0x6A4 => Some('є'), 0x6A6 => Some('і'), 0x6A7 => Some('ї'), 0x6B4 => Some('Є'), 0x6B6 => Some('І'), 0x6B7 => Some('Ї'), 0x7F3 => Some('ς'), 0xFFAA => Some('*'), 0xFFAB => Some('+'), 0xFFAC => Some(','), 0xFFAD => Some('-'), 0xFFAE => Some('.'), 0xFFAF => Some('/'), 0xFFB0..=0xFFB9 => char::from_u32(s - 0xFFB0 + 48),
        0x1A1..=0x1FE => [(0x1B1, 'ą'), (0x1A1, 'Ą'), (0x1B3, 'ł'), (0x1A3, 'Ł'), (0x1B6, 'ś'), (0x1A6, 'Ś'), (0x1BC, 'ź'), (0x1AC, 'Ź'), (0x1BF, 'ż'), (0x1AF, 'Ż'), (0x1E6, 'ć'), (0x1C6, 'Ć'), (0x1EA, 'ę'), (0x1CA, 'Ę'), (0x1F1, 'ń'), (0x1D1, 'Ń'), (0x1B9, 'š'), (0x1A9, 'Š'), (0x1E8, 'č'), (0x1C8, 'Č'), (0x1BE, 'ž'), (0x1AE, 'Ž'), (0x1F8, 'ř'), (0x1D8, 'Ř'), (0x1EC, 'ě'), (0x1CC, 'Ě'), (0x1F9, 'ů'), (0x1D9, 'Ů'), (0x1F5, 'ő'), (0x1D5, 'Ő'), (0x1FB, 'ű'), (0x1DB, 'Ű'), (0x1E3, 'ă'), (0x1C3, 'Ă'), (0x1F0, 'đ'), (0x1D0, 'Đ')].iter().find(|k| k.0 == s).map(|k| k.1),
        _ => GR.iter().find(|g| s >= g.0 && s <= g.1).and_then(|g| char::from_u32(g.2 + s - g.0)) }
}
/// El acento solo.
fn spare(d: u32) -> &'static str { ["`", "´", "^", "~", "¯", "˘", "˙", "¨", "°", "˝", "ˇ", "¸", "˛"][(d - 0xFE50) as usize % 13] }
/// El acento con su letra.
fn joined(d: u32, c: char) -> Option<char> {
    const L: [(u32, &str, &str); 11] = [(0xFE50, "aeiouAEIOU", "àèìòùÀÈÌÒÙ"), (0xFE51, "aeiouyAEIOUYcnszCNSZ", "áéíóúýÁÉÍÓÚÝćńśźĆŃŚŹ"), (0xFE52, "aeiouAEIOUwyWY", "âêîôûÂÊÎÔÛŵŷŴŶ"), (0xFE53, "anoANO", "ãñõÃÑÕ"), (0xFE57, "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"), (0xFE58, "auAU", "åůÅŮ"), (0xFE59, "ouOU", "őűŐŰ"), (0xFE5A, "cdenrstzCDENRSTZ", "čďěňřšťžČĎĚŇŘŠŤŽ"), (0xFE5B, "csCS", "çşÇŞ"), (0xFE5C, "aeAE", "ąęĄĘ"), (0xFE55, "agAG", "ăğĂĞ")];
    let (_, a, b) = L.iter().find(|l| l.0 == d)?; b.chars().nth(a.chars().position(|x| x == c)?)
}
/// Qué tecla sería en un teclado corriente, por el sitio en que está: con ella se reconocen los atajos en los teclados sin letras latinas.
fn place(code: u8) -> u8 { const T: &[u8] = b"\0\x1b1234567890\xBD\xBB\x08\x09QWERTYUIOP\xDB\xDD\r\x11ASDFGHJKL\xBA\xDE\xC0\x10\xDCZXCVBNM\xBC\xBE\xBF"; if code == 94 { return 0xE2; } (code as usize).checked_sub(8).and_then(|i| T.get(i)).copied().unwrap_or(0) }

/// Lo que ve la ventana común: el mismo tubo, a ratos.
pub struct View(pub Rc<RefCell<X>>);
impl Glass for View {
    fn put(&mut self, c: &Canvas, [fx, fy]: [i32; 2], [x, y, w, h]: [i32; 4]) {
        let mut s = self.0.borrow_mut(); let s = &mut *s; let (fx, fy) = (fx - x.min(0), fy - y.min(0)); let (x, y, w, h) = (x.max(0), y.max(0), (w + x.min(0)).min(c.w - fx).min(s.w - x.max(0)), (h + y.min(0)).min(c.h - fy).min(s.h - y.max(0))); if w < 1 || h < 1 { return; }
        let most = ((s.big.min(4 << 20) - 64) / (w as usize * 4)).max(1) as i32; let mut r = 0; while r < h { let n = most.min(h - r); let mut b: Vec<u8> = Vec::with_capacity((w * n * 4) as usize); for k in r..r + n { let o = ((fy + k) * c.w + fx) as usize; b.extend(c.px[o..o + w as usize].iter().flat_map(|p| p.to_le_bytes())); } let (win, gc) = (s.win, s.gc); s.req(72, 2, &[&u32s(&[win, gc]), &u16s(&[w, n, x, y + r]), &[0, 24, 0, 0], &b]); r += n; }   // límite: viaja por el tubo; con memoria compartida sería algo más rápido
    }
    fn flush(&mut self) { self.0.borrow_mut().push(); }
    fn title(&mut self, t: &str) { let mut s = self.0.borrow_mut(); let (n, u) = (at!(s, "_NET_WM_NAME"), at!(s, "UTF8_STRING")); s.prop(n, u, 8, t.as_bytes()); s.prop(39, 31, 8, t.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect::<String>().as_bytes()); s.push(); }
    fn cursor(&mut self, c: Cursor) { let mut s = self.0.borrow_mut(); if s.shape != Some(c) && !s.tie { s.shape = Some(c); s.point(c); } }
    fn copy(&mut self, t: &str, secret: bool) { let mut s = self.0.borrow_mut(); s.copied = (t.into(), secret); let (w, c, t) = (s.win, at!(s, "CLIPBOARD"), s.time); s.req(22, 0, &[&u32s(&[w, c, t])]); s.push(); }
    fn paste(&mut self) { let mut s = self.0.borrow_mut(); let t = at!(s, "TARGETS"); s.want(t); }
    fn full(&mut self, on: bool) { let mut s = self.0.borrow_mut(); let f = at!(s, "_NET_WM_STATE_FULLSCREEN"); s.state(on, f); }
    fn flash(&mut self) { let mut s = self.0.borrow_mut(); let f = at!(s, "_NET_WM_STATE_DEMANDS_ATTENTION"); s.state(true, f); }
    fn tie(&mut self, on: bool) { let mut s = self.0.borrow_mut(); let w = s.win; if on { s.point(Cursor::Gone); s.shape = None; s.req(26, 1, &[&u32s(&[w]), &0x4Cu16.to_le_bytes(), &[1, 1], &u32s(&[w, 0, 0])]); let (x, y) = (s.w / 2, s.h / 2); s.req(41, 0, &[&u32s(&[0, w]), &u16s(&[0, 0, 0, 0, x, y])]); } else { s.req(27, 0, &[&u32s(&[0])]); s.point(Cursor::Arrow); s.shape = Some(Cursor::Arrow); } s.tie = on; s.push(); }
}
#[cfg(test)] #[test] fn teclas() {
    assert_eq!((letter(0x6C1), letter(0x6E1), letter(0x7E1), letter(0x7D2), letter(0xF1), letter(0x0100_20AC), letter(0xFF0D)), (Some('а'), Some('А'), Some('α'), Some('Σ'), Some('ñ'), Some('€'), None)); assert_eq!((joined(0xFE51, 'e'), joined(0xFE57, 'u'), joined(0xFE53, 'n'), joined(0xFE51, 'q'), spare(0xFE51)), (Some('é'), Some('ü'), Some('ñ'), None, "´")); assert_eq!((place(10), place(24), place(38), place(52), place(61), place(20)), (b'1', b'Q', b'A', b'Z', 0xBF, 0xBD)); assert_eq!(icon().len(), (64 * 64 + 2) * 4);
}
