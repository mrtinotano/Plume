//! Los dedos. Lo primero que se hace con cada uno es contárselo a la página; lo que no se quede ella, la mueve, coge un deslizador o vale por el ratón.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Se maneja con los dedos: lo saben las webs (`pointer: coarse`, `ontouchstart`) y no hay nada que se abra solo con pasar por encima.
pub fn touch() -> bool { TOUCH.with(|t| t.load(Relaxed)) } pub fn set_touch() { TOUCH.with(|t| t.store(true, Relaxed)); }
struct Same(AtomicBool); impl Same { fn with<R>(&self, f: impl FnOnce(&AtomicBool) -> R) -> R { f(&self.0) } }
#[cfg(not(test))] static TOUCH: Same = Same(AtomicBool::new(false)); #[cfg(test)] thread_local! { static TOUCH: AtomicBool = const { AtomicBool::new(false) }; }   // cada prueba, la suya
/// Lo que puede pasarle a un dedo. `TAP`: se levanta donde se apoyó, sin haberse movido; `LIFT`: se levanta después de otra cosa; `COAST`: ya no está, pero la página sigue moviéndose; `HOLD`: lleva un rato quieto; `PINCH`: dos se juntan o se separan.
pub const DOWN: u8 = 0; pub const MOVE: u8 = 1; pub const TAP: u8 = 2; pub const LOST: u8 = 3; pub const COAST: u8 = 4; pub const HOLD: u8 = 5; pub const LIFT: u8 = 6; pub const PINCH: u8 = 7;
#[derive(Default)] pub(super) struct Hands { /** ha empezado en algo de la ventana, no de la página */ ours: bool, /** está moviendo la página */ rolls: bool }

impl App {
    /// `d`: cuánto mueve la página, contado como la rueda, o 0 si todavía no la mueve; con `shift`, a lo ancho.
    pub fn finger(&mut self, how: u8, id: i32, x: i32, y: i32, d: f32, m: Mods) {
        if how == DOWN { self.hands.rolls = false; self.hands.ours = self.card_at(x, y).is_some() || self.behind() || self.talking() || self.offers(); }
        if self.hands.ours { match how { MOVE | COAST if d != 0. => { self.mouse_move(x, y); self.wheel(d, m); } TAP => self.tapped(x, y, 0), HOLD => self.tapped(x, y, 2), _ => {} } return; }
        if how == PINCH && self.whole() { return; } if how == TAP { self.acted = Some(Instant::now()); } if self.act(4, x, y, how | (id as u8 & 15) << 4, m, d) { return; }
        if self.cur >= self.tabs.len() || !self.ensure() { return; } let (n, i) = (self.node_at(x, y), self.cur); if self.inside(n, 4, x, y) { return; } (self.mouse, self.late) = (Some((x, y)), None); if how == TAP { self.met(); }
        if how == COAST { if self.hands.rolls { self.wheel_on(d, m); } return; } if self.js_do(i, |v| web::mouse(v, "finger", n, x as f32, y as f32, &[how as f64, id as f64, d as f64, bits(m)])) { self.hands.rolls = false; self.js(i, 30); } else { self.fingered(how, d, m); }
    }
    /// Como un clic del ratón ahí.
    fn tapped(&mut self, x: i32, y: i32, b: u8) { let m = Mods::default(); self.mouse_move(x, y); self.press(x, y, b, m); self.click(x, y, b, m); }
    /// La página no se lo ha quedado.
    pub(super) fn fingered(&mut self, how: u8, d: f32, m: Mods) {
        let Some((x, y)) = self.mouse else { return };
        match how {
            DOWN => { let n = self.node_at(x, y); self.hub.spot = (x, y); self.held = true; self.grip = None; self.grab(n); self.held = self.grip.is_some(); }
            MOVE => if self.grip.is_some() { self.drag(x, y); } else if d != 0. { self.hands.rolls = true; self.wheel_on(d, m); },
            TAP | LIFT | LOST => { self.held = false; if let Some((_, _, n, _)) = self.grip.take() { self.slid(n, true); } else if how == TAP { self.tapped(x, y, 0); } }
            HOLD => if self.grip.is_none() { self.tapped(x, y, 2); }, PINCH => if !self.tell_zoom(d) { self.zoom_to(if d > 0. { self.zoom * 1.1 } else { self.zoom / 1.1 }); }, _ => {}
        }
    }
}
