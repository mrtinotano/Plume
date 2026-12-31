//! Extensiones que vigilan la red: qué peticiones ve cada una, y qué puede cambiar de ellas.
//! El hilo que hace la petición pregunta y espera (`Pool::tell`, en `net.rs`); aquí se reparte la pregunta y se juntan las respuestas.
use super::*;
use super::ext_api::{Addr, Note};
use crate::ext::{J, json, pattern, quote};
use crate::net::{Event, STAGES, Verdict, WAITS};

/// Quién mira un momento de las peticiones (`stage`) y cuáles. `tab`: solo las de una pestaña. `block`: quiere decidir.
pub(super) struct Watch { pub a: Addr, host: String, id: String, stage: usize, urls: Vec<String>, kinds: Vec<String>, tab: Option<f64>, block: bool }
/// Petición parada hasta que contesten todas las que quieren decidir.
struct Held { id: u32, ev: Event, left: Vec<Addr>, got: Vec<J> }
#[derive(Default)] pub(super) struct Sentry { pub l: Vec<Watch>, wait: std::collections::VecDeque<Event>, held: Vec<Held>, last: u32 }
/// Lo que se espera a una extensión antes de seguir sin ella.
const PATIENCE: Duration = Duration::from_secs(5);
fn heads(l: &[(String, String)]) -> String { format!("[{}]", l.iter().map(|(k, v)| format!("{{\"name\":{},\"value\":{}}}", quote(k), quote(v))).collect::<Vec<_>>().join(",")) }

impl App {
    /// Reparte las peticiones que preguntan. Sin extensiones que vigilen la red no hay ninguna.
    pub(super) fn ext_net(&mut self) -> Option<Duration> {
        if !self.guard.exts.list.iter().any(|e| e.on && e.has("webRequest")) { self.net.watch(0); while self.net.asks.try_recv().is_ok() {} self.hub.nets = Sentry::default(); return None; }   // soltar una pregunta es dejarla pasar
        for k in 0..self.hub.backs.len() { let b = &self.hub.backs[k]; if b.guards() && !b.on() && b.shaky() { self.wake_back(k, None); } }   // si ha fallado, vuelve a su puesto
        let mut s = std::mem::take(&mut self.hub.nets); s.l.retain(|w| self.alive(w.a)); let early = !self.hub.started || self.hub.backs.iter().any(|b| b.guards() && b.on() && !b.loaded());   // aún no se sabe qué quiere mirar: que nada se adelante
        self.net.watch(if early { u32::MAX } else { s.l.iter().fold(0, |m, w| m | 1 << w.stage | (w.block as u32) << (w.stage + 16)) }); while let Ok(e) = self.net.asks.try_recv() { s.wait.push_back(e); } self.hub.nets = s;
        while let Some(e) = self.hub.nets.wait.front() { let t = e.at.elapsed(); if early && t < PATIENCE { return Some((PATIENCE - t).min(Duration::from_millis(100))); } let e = self.hub.nets.wait.pop_front().unwrap(); self.show_net(e); }
        let mut k = 0; let mut next = None; while k < self.hub.nets.held.len() { let h = &self.hub.nets.held[k]; let left: Vec<Addr> = h.left.iter().copied().filter(|&a| self.alive(a)).collect(); let t = h.ev.at.elapsed(); if left.is_empty() || t >= PATIENCE { let h = self.hub.nets.held.swap_remove(k); self.settle(h); } else { self.hub.nets.held[k].left = left; let d = PATIENCE - t; next = Some(next.map_or(d, |n: Duration| n.min(d))); k += 1; } } next
    }
    /// Enseña una petición a las extensiones que la vigilan y tienen permiso sobre ella.
    fn show_net(&mut self, ev: Event) {
        let Some(u) = net::parse(ev.url.as_bytes()) else { return }; let doc = ev.kind == Kind::Doc; let kind = match ev.kind { Kind::Doc => "main_frame", Kind::Css => "stylesheet", Kind::Img => "image", Kind::Script => "script", Kind::Xhr => "xmlhttprequest", Kind::Font => "font", _ => "other" }; let tab = if self.tabs.iter().any(|t| t.id == ev.tab) { ev.tab as f64 } else { -1. };
        // Solo si puede ver esa web y la que la pide. Lo que pide una extensión solo lo ve ella.
        let own = ev.page.starts_with(net::EXT); let list = &self.guard.exts.list; let may = |h: &str| list.iter().any(|e| e.on && e.host == h && e.has("webRequest") && e.may(&ev.url) && if own { ev.page.starts_with(&e.url("")) } else { doc || e.may(&ev.page) });
        let mut to: Vec<(Addr, String, bool)> = vec![]; for w in &self.hub.nets.l { if w.stage != ev.stage || w.tab.is_some_and(|t| t != tab) || !(w.kinds.is_empty() || w.kinds.iter().any(|k| k == kind)) || !w.urls.iter().any(|p| pattern(p, &u)) || !may(&w.host) { continue; } let id = format!("[{},{}]", w.id, w.block && ev.back.is_some()); match to.iter_mut().find(|t| t.0 == w.a) { Some(t) => { t.1.push(','); t.1 += &id; t.2 |= w.block; } None => to.push((w.a, id, w.block)) } } if to.is_empty() { return; }
        let from = net::origin(&ev.page); let mut d = format!("{{\"requestId\":\"{}\",\"url\":{},\"method\":{},\"type\":\"{kind}\",\"tabId\":{tab},\"frameId\":0,\"parentFrameId\":-1,\"timeStamp\":{:.0}", ev.num, quote(&ev.url), quote(&ev.method), super::ext_api::now_ms()); if from != "null" { d += &format!(",\"initiator\":{},\"originUrl\":{}", quote(&from), quote(&ev.page)); if !doc { d += &format!(",\"documentUrl\":{}", quote(&ev.page)); } }
        match STAGES[ev.stage] { "onBeforeRequest" => if !ev.body.is_empty() { d += &format!(",\"body\":\"{}\"", net::to_b64(&ev.body)); }, "onBeforeSendHeaders" | "onSendHeaders" => d += &format!(",\"requestHeaders\":{}", heads(&ev.heads)), "onErrorOccurred" => d += &format!(",\"fromCache\":false,\"error\":{}", quote(&ev.more)), s => { d += &format!(",\"fromCache\":{},\"statusCode\":{},\"statusLine\":\"HTTP/1.1 {}\",\"responseHeaders\":{}", ev.cached, ev.status, ev.status, heads(&ev.heads)); if s == "onBeforeRedirect" { d += &format!(",\"redirectUrl\":{}", quote(&ev.more)); } } } d.push('}');
        let name = STAGES[ev.stage]; let s = &mut self.hub.nets; s.last += 1; let id = s.last; let left: Vec<Addr> = if ev.back.is_some() { to.iter().filter(|t| t.2).map(|t| t.0).collect() } else { vec![] }; if !left.is_empty() { s.held.push(Held { id, ev, left, got: vec![] }); }
        for (a, l, _) in to { self.give(a, &Note::new("#net", format!("[{id},{},{d},[{l}]]", quote(name)))); if let Some(i) = self.find(a.tab).filter(|&i| i != super::ext_ui::POP) { self.js(i, 4); } }   // casi siempre contesta en el acto
    }
    /// Junta lo que han dicho: basta con que una la corte; si varias la desvían, manda la primera; y los cambios de cabeceras se suman.
    fn settle(&mut self, h: Held) {
        let (ev, mut v) = (h.ev, Verdict::default()); let ask = STAGES[ev.stage] == "onBeforeSendHeaders"; let same = |a: &(String, String), b: &(String, String)| a.0.eq_ignore_ascii_case(&b.0) && a.1 == b.1;
        for j in &h.got {
            v.cancel |= j.get("cancel").is(true); let to = j.get("redirectUrl").str(); if !ask && !to.is_empty() && to != ev.url && v.to.is_none() { match scheme(to) { "about" => v.cancel = true, "http" | "https" | "data" => v.to = Some((to.into(), None)), net::EXT => if let Some(f) = self.guard.exts.lend(to, if ev.kind == Kind::Doc { &ev.url } else { &ev.page }) { v.to = Some((to.into(), Some(f))); }, _ => {} } }
            if let J::Arr(l) = j.get(if ask { "requestHeaders" } else { "responseHeaders" }) { let new: Vec<(String, String)> = l.iter().map(|h| (h.get("name").str().to_string(), h.get("value").str().to_string())).collect(); let old = v.heads.get_or_insert_with(|| ev.heads.clone()); old.retain(|o| !ev.heads.iter().any(|e| same(e, o)) || new.iter().any(|n| same(n, o))); for n in new { if !ev.heads.iter().any(|e| same(e, &n)) { old.push(n); } } }
        }
        if let Some(b) = &ev.back { let _ = b.send(v); }
    }
    pub(super) fn ext_watch(&mut self, me: Addr, e: &Extension, op: &str, l: &[String]) -> Result<Option<String>, String> {
        let arg = |k: usize| l.get(k).map_or("", |s| &s[..]);
        match op {
            "net" => {
                if !e.has("webRequest") { return Err("The 'webRequest' permission is missing in the manifest.".into()); } let Some(stage) = STAGES.iter().position(|s| *s == arg(0)) else { return Err("Unknown event.".into()) }; let block = arg(3) == "true"; if block && (stage >= WAITS || !e.has("webRequestBlocking")) { return Err("You do not have permission to use blocking webRequest listeners.".into()); } if self.hub.nets.l.len() > 1000 { return Err("Too many listeners.".into()); }
                let j = json(arg(2).as_bytes()).unwrap_or(J::Null); self.hub.nets.l.push(Watch { a: me, host: e.host.clone(), id: arg(1).parse::<u32>().unwrap_or(0).to_string(), stage, urls: j.get("urls").texts(), kinds: j.get("types").texts(), tab: if let J::Num(n) = j.get("tabId") { Some(*n) } else { None }, block });
            }
            "net-del" => self.hub.nets.l.retain(|w| w.a != me || w.id != arg(0)),
            _ => if let Some(k) = self.hub.nets.held.iter().position(|h| h.id.to_string() == arg(0) && h.left.contains(&me)) { let h = &mut self.hub.nets.held[k]; h.left.retain(|&a| a != me); if let Some(J::Arr(l)) = json(arg(1).as_bytes()) { h.got.extend(l); } if h.left.is_empty() { let h = self.hub.nets.held.swap_remove(k); self.settle(h); } }
        } Ok(None)
    }
}
