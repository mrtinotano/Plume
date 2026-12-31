//! Trabajadores (`Worker`): guiones que la página pone a trabajar aparte, cada uno en su máquina y sin ver la página. Se hablan por mensajes, y se reparten el tiempo con ella.
//! límite: por turnos en el mismo hilo, no a la vez; si una web necesita varios núcleos, cada uno a un hilo con su propia `Page` vacía.
use super::dom::{dex, pg, text};
use super::heap::*;
use super::web::{self, Mail, Req};
use super::{Vm, base};
use crate::page::{CREW, Page};
use crate::util::Id;
use std::time::Duration;

pub struct Job { pub me: u32, pub boss: u32, url: String, name: String, module: bool, /** el código, si no hay que pedirlo */ text: Option<Vec<u8>>, pub booted: bool, pub quit: bool, /** el archivo de `importScripts` */ pub pulled: Option<Option<Vec<u8>>> }
/// Trabajadores a la vez en una página, los que puede crear en total, y los bytes de mensajes que uno puede tener sin leer.
const LIVE: usize = 16; const ALL: usize = 5000; const OWED: usize = 256 << 20;

/// Antes de su primer turno: monta sus objetos y pide su guion.
pub fn boot(vm: &mut Vm) { let Some(j) = &mut vm.d.job else { return }; if std::mem::replace(&mut j.booted, true) { return; } let (url, module, src) = (j.url.clone(), j.module, j.text.take()); web::init(vm); if !vm.dead { vm.native_top(|vm| web::work(vm, url, src, module)); } }
/// Un rato de trabajo entre todos los que tengan algo que hacer. Deja lo que piden (solo pueden pedir archivos) y las imágenes nuevas; lo que dicen sale en la consola de la página.
pub fn turn(slot: &mut Option<Box<Page>>, ms: u64, req: &mut Vec<(u32, Req)>, fresh: &mut Vec<Id>) {
    let crew: Vec<u32> = slot.iter().flat_map(|p| p.hands()).filter(|(_, v)| web::wake(v).is_some_and(|w| w.is_zero())).map(|x| x.0).collect(); let mut said = vec![]; let each = Duration::from_millis((ms / crew.len().max(1) as u64).max(2));
    for who in crew { let (quit, l) = Page::vm(slot, who, |v| { boot(v); v.pump(each); req.extend(std::mem::take(&mut v.d.req).into_iter().filter(|r| matches!(r, Req::Get(_) | Req::Say(..))).map(|r| (who, r))); fresh.append(&mut v.d.fresh); (v.d.job.as_ref().is_some_and(|j| j.quit), std::mem::take(&mut v.log)) }).unwrap_or_default(); said.extend(l); if let (true, Some(p)) = (quit, &mut *slot) { fire(p, who); } }
    if !said.is_empty() { Page::js(slot, |v| for s in said { v.say(s); }); }
}
/// Despide a un trabajador y a los que haya contratado él.
pub fn fire(p: &mut Page, who: u32) { let mut l = vec![who]; while let Some(w) = l.pop() { let Some(s) = p.seat(w).filter(|_| w >= CREW) else { continue }; let v = s.take(); let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(v))); l.extend(p.crew.iter().flatten().filter_map(|v| v.d.job.as_ref()).filter(|j| j.boss == w).map(|j| j.me)); } }
/// Un mensaje de `from` para otra máquina de la página. Falso: tiene demasiados sin leer.
pub fn post(p: &mut Page, from: u32, to: u32, s: String, l: Vec<Vec<u8>>) -> bool { let Some(Some(v)) = p.seat(to) else { return true }; let n = s.len() + l.iter().map(Vec::len).sum::<usize>() + 200; if v.d.owed + n > OWED { return false; } v.d.owed += n; v.d.out.mail.push(Mail::Word(from, s, l)); true }

pub const NATIVE: &[(&str, u8, Nf)] = &[
    // en un trabajador: (dirección, nombre, su número, quién lo ha contratado); en la página, nada
    ("job", 0, |vm, _, _| { let Some(j) = &vm.d.job else { return Ok(V::Null) }; let (u, n, me, boss) = (j.url.clone(), j.name.clone(), j.me, j.boss); let l = vec![vm.new_str(&u), vm.new_str(&n), V::Num(me as f64), V::Num(boss as f64)]; Ok(vm.array(l)) }),
    // (dirección, código o nulo, módulo, nombre): su número, o nulo si no puede ser
    ("hire", 4, |vm, _, a| {
        let (url, name) = (text(vm, a, 0)?, text(vm, a, 3)?); let src = base::raw(vm, vm.a(a, 1)).map(|b| b.to_vec()); let module = vm.truthy(vm.a(a, 2)); let off = vm.w.off; let (noeval, visible, me) = (vm.noeval, vm.d.visible, vm.d.job.as_ref().map_or(0, |j| j.me)); let p = pg!(vm);
        if !p.csp.url("worker", &url, false) { vm.say(format!("Trabajador bloqueado: la propia web lo prohíbe (CSP). {url}")); return Ok(V::Null); } if p.crew.iter().flatten().count() >= LIVE || p.crew.len() >= ALL { vm.say("Demasiados trabajadores a la vez en una página.".into()); return Ok(V::Null); }
        let who = CREW + p.crew.len() as u32; let mut w = Vm::new(&p.url); w.noeval = noeval; w.w.off = off; if p.ext.is_none() { w.h.max = super::MEM * 2; } // hay quien mete ahí un compilador entero
         (w.d.live, w.d.visible, w.d.phase) = (true, visible, 3); w.d.job = Some(Box::new(Job { me: who, boss: me, url, name, module, text: src, booted: false, quit: false, pulled: None })); p.crew.push(Some(Box::new(w))); vm.h.bytes += 1 << 20; Ok(V::Num(who as f64))
    }),
    ("fire", 1, |vm, _, a| { if let V::Num(n) = vm.a(a, 0) { fire(pg!(vm), n as u32); } Ok(V::Undef) }), ("quit", 0, |vm, _, _| { if let Some(j) = &mut vm.d.job { j.quit = true; vm.d.live = false; vm.d.clear_tasks(); } Ok(V::Undef) }),
    // (para quién, texto, memorias)
    ("tell", 3, |vm, _, a| {
        let V::Num(to) = vm.a(a, 0) else { return Ok(V::Undef) }; let s = text(vm, a, 1)?; let l = vm.a(a, 2); let l: Vec<Vec<u8>> = vm.list(l)?.into_iter().map(|v| base::raw(vm, v).map_or(vec![], |b| b.to_vec())).collect(); let me = vm.d.job.as_ref().map_or(0, |j| j.me);
        if post(pg!(vm), me, to as u32, s, l) { Ok(V::Undef) } else { dex(vm, "DataCloneError", "Failed to execute 'postMessage': Data cannot be cloned, out of memory.") }
    }),
    // `importScripts`: lo pide, espera sin gastar y lo compila
    ("pull", 1, |vm, _, a| { let u = text(vm, a, 0)?; web::pull(vm, u); if let Some(j) = &mut vm.d.job { j.pulled = None; } Ok(V::Undef) }), ("got", 0, |vm, _, _| { let Some(j) = &mut vm.d.job else { return Ok(V::Bool(true)) }; if j.pulled.is_some() { return Ok(V::Bool(true)); } if vm.depth > 0 { if !web::rush(vm) && let Some(j) = &mut vm.d.job { j.pulled = Some(None); } return Ok(V::Bool(true)); } vm.wait(); Ok(V::Bool(false)) }),
    // Lo que ha llegado para una petición síncrona; mientras no llega, el programa se para (`null`: aquí no se puede)
    ("landed", 0, |vm, _, _| { if let Some(v) = vm.d.landed.take() { return Ok(v); } if vm.depth > 0 { return Ok(if web::rush(vm) { vm.d.landed.take().unwrap_or(V::Null) } else { V::Null }); } vm.wait(); Ok(V::Undef) }),
    ("took", 2, |vm, _, a| { let u = text(vm, a, 0)?; let b = match vm.a(a, 1) { V::Undef => vm.d.job.as_mut().and_then(|j| j.pulled.take().flatten()), v => base::raw(vm, v).map(|b| b.to_vec()) }; match b { Some(b) => vm.compile_script(crate::page::to_utf8(b, "charset=utf-8", false), &u, 1, false), None => dex(vm, "NetworkError", &format!("Failed to execute 'importScripts' on 'WorkerGlobalScope': The script at '{u}' failed to load.")) } }),
];
