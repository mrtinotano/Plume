//! Los marcos del mismo sitio viven en la misma máquina que la página que los contiene, para que una y otros se vean. Cada documento tiene su habitación:
//! su objeto global, lo que declaran sus guiones y lo que lleva a medias al cargar. En `Vm` y en `Dom_` están las cosas de la habitación en la que se está;
//! las de las demás esperan en `Vm::rooms`. La 0 es la de la página, y mientras no haya marcos no hay lista ni cuesta nada.
// límite: los objetos de fábrica (`Array`, `Promise`…) son los mismos en todas
use super::*;
use crate::util::{Atom, Id, NONE};

/// Un guion que no es de ninguna: se ejecuta en la de quien lo llama. Así son los del propio navegador.
pub const ANY: u32 = u32::MAX;
pub struct Room { pub doc: Id, /** el marco que la contiene */ pub frame: Id, pub gl: O, glex: Map<u32, (C, bool)>, ids: Map<Atom, (Id, u32)>, current: V, pub phase: u8, written: String, writing: bool, pub scripts: Vec<web::Scr>, pub after: Option<(V, bool)>, map: Vec<(String, String)>, pub open: bool }
impl Room {
    fn new(doc: Id, frame: Id, gl: O) -> Room { Room { doc, frame, gl, glex: Map::default(), ids: Map::default(), current: V::Null, phase: 3, written: String::new(), writing: false, scripts: vec![], after: None, map: vec![], open: true } }
    fn each(&self, f: &mut dyn FnMut(V)) { if self.gl != O(0) { f(V::Obj(self.gl)); } f(self.current); for c in self.glex.values() { f(V::Cell(c.0)); } for s in &self.scripts { f(s.n); } if let Some(x) = self.after { f(x.0); } }
}
impl Vm {
    /// Cambia lo que hay en la máquina por lo que espera en la habitación `r`.
    fn swap_room(&mut self, r: u32) {
        let (x, d) = (&mut self.rooms[r as usize], &mut self.d); use std::mem::swap;
        swap(&mut self.gl, &mut x.gl); swap(&mut self.glex, &mut x.glex); swap(&mut d.doc, &mut x.doc); swap(&mut d.ids, &mut x.ids); swap(&mut d.current, &mut x.current); swap(&mut d.phase, &mut x.phase);
        swap(&mut d.written, &mut x.written); swap(&mut d.writing, &mut x.writing); swap(&mut d.scripts, &mut x.scripts); swap(&mut d.after, &mut x.after); swap(&mut d.map, &mut x.map);
    }
    /// Pasa a otra habitación y dice en cuál estaba. Lo de la que se deja se guarda en su sitio, y en el de la nueva queda un hueco hasta que se vuelva.
    #[inline] pub fn go_room(&mut self, to: u32) -> u32 { let was = self.room; if was != to { self.swap_room(was); self.swap_room(to); self.room = to; } was }
    /// Abre una para el documento `doc`, que está dentro de `frame`.
    pub fn new_room(&mut self, doc: Id, frame: Id, gl: O) -> u32 {
        if self.rooms.is_empty() { self.rooms.push(Room::new(NONE, NONE, O(0))); } let r = Room::new(doc, frame, gl);
        match self.rooms.iter().skip(1).position(|x| !x.open && x.gl == O(0)) { Some(i) if i as u32 + 1 != self.room => { self.rooms[i + 1] = r; i as u32 + 1 } _ => { self.rooms.push(r); self.rooms.len() as u32 - 1 } }
    }
    /// Las abiertas, sin contar la que está puesta.
    pub fn yards(&self) -> impl Iterator<Item = (u32, &Room)> { let me = self.room; self.rooms.iter().enumerate().map(|(i, r)| (i as u32, r)).filter(move |(i, r)| *i != me && (*i == 0 || r.open)) }
    /// La que tiene ese objeto por ventana.
    pub fn room_at(&self, w: V) -> Option<u32> { let V::Obj(o) = w else { return None }; if o == self.gl { return Some(self.room); } self.yards().find(|r| r.1.gl == o).map(|r| r.0) }
    pub fn gl_of(&self, r: u32) -> O { if r == self.room { self.gl } else { self.rooms[r as usize].gl } }
    /// La de ese documento, si tiene: 0 es la página.
    pub fn room_of(&self, doc: Id) -> Option<u32> { if doc == self.d.doc { return Some(self.room); } self.yards().find(|r| r.1.doc == doc).map(|r| r.0) }
    /// El marco ya no está, o ha pasado a otra cosa: lo que tenía pendiente no se hace.
    pub fn shut_room(&mut self, r: u32) {
        let was = self.go_room(0); let Vm { mods, d, rooms, .. } = self; d.drop_room(r, mods); let x = &mut rooms[r as usize]; let (gl, glex) = (x.gl, std::mem::take(&mut x.glex)); *x = Room { open: false, glex, ..Room::new(NONE, NONE, gl) }; self.go_room(was);   // si es la que se está usando, lo que queda de su guion aún necesita sus variables
    }
    /// Cierra las de los marcos que ya no están en la página.
    pub fn leave_rooms(&mut self) { if self.rooms.is_empty() { return; } let Some(p) = &self.d.pg else { return }; let l: Vec<u32> = self.rooms.iter().enumerate().skip(1).filter(|(i, r)| { let doc = if *i as u32 == self.room { self.d.doc } else { r.doc }; r.open && !(p.dom.host(doc).is_some() && p.dom.attached(doc)) }).map(|x| x.0 as u32).collect(); for r in l { self.shut_room(r); } }
    /// Las propiedades de un objeto, tal como están.
    pub(super) fn props_of(&self, o: O) -> Vec<(K, u8, V)> { let x = self.h.o(o); self.h.shapes[x.shape as usize].keys.iter().zip(x.slots.iter()).filter(|k| k.0.0 != NOK).map(|(k, v)| (k.0, k.1, v)).collect() }
    /// Deja un objeto global como si acabara de hacerse.
    pub(super) fn fresh_globe(&mut self, o: O) { let l = self.d.globe.clone(); self.h.bytes += l.len() * 40; self.h.renew(o); for (k, fl, v) in l { let v = if k == k::eval && let V::Obj(e) = v && let Kind::Native { f, magic, .. } = *self.h.k(e) { V::Obj(self.func("eval", 1, f, false, magic)) } else { v }; self.h.add(o, k, fl, v); } }
    /// La habitación de ese `eval`: cada ventana tiene el suyo, y lo que ejecuta es siempre de ella.
    pub fn room_of_eval(&self, e: O) -> u32 { if self.rooms.is_empty() { return self.room; } let has = |g: O| g != O(0) && self.h.own(g, k::eval).is_some_and(|(i, _)| self.h.o(g).slots.at(i) == V::Obj(e)); if has(self.gl) { return self.room; } self.yards().find(|r| has(r.1.gl)).map_or(self.room, |r| r.0) }
    pub(super) fn mark_rooms(&mut self) {
        if self.rooms.is_empty() { return; } let mut used = vec![false; self.rooms.len()]; for s in &self.scripts { if let Some(u) = used.get_mut(s.room.get() as usize) { *u = true; } } for f in &self.fr { if let Some(u) = used.get_mut(f.room as usize) { *u = true; } } used[self.room as usize] = true;
        for (i, r) in self.rooms.iter_mut().enumerate() { if !r.open && !used[i] { r.gl = O(0); r.glex = Map::default(); } let h = &mut self.h; r.each(&mut |v| h.mark(v)); }
    }
}
