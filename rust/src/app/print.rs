//! Imprimir (Ctrl+P). La ventana pide el cuadro al lanzador; quien dibuja las hojas es la página, en su proceso, y van de ahí a la impresora sin pasar por la ventana.
use super::*;
use crate::paper;

/// Lo que se está preparando: por dónde salen las hojas, cómo son, de qué página, desde cuándo, y si ya se ha pedido lo que faltaba.
pub(super) struct Printing { out: std::fs::File, job: paper::Job, /** solo ese marco */ only: Id, of: (u32, u32), since: Instant, asked: bool }
/// Lo que se espera a que esté todo.
const WAIT: Duration = Duration::from_secs(8);
impl App {
    /// La persona quiere imprimir lo que está viendo.
    pub(super) fn print(&mut self) { let t = self.t(); let (url, title) = (t.url.clone(), t.page.as_ref().map_or(&t.title, |p| &p.title).clone()); let to = t.away.as_ref().map_or((0, t.id, t.page_gen), |a| (a.proc_, t.id, a.gen_)); self.print_for(to, NONE, &title, &url); }
    /// Lo pide la página de esa pestaña, o el botón de un PDF.
    pub(super) fn wants_print(&mut self, i: usize, n: Id) { let t = &self.tabs[i]; if let Some(l) = link() { return l.send(t.id, t.page_gen, Out::Print(n)); } if let Some(p) = t.page.as_ref().filter(|_| i == self.cur) { let (s, u) = (p.title.clone(), p.url.clone()); self.page_prints((0, t.id, t.page_gen), n, &s, &u); } }
    /// Lo pide una página. Si la persona no ha hecho nada desde la última vez que lo pidió una por su cuenta, no se le hace caso.
    pub(super) fn page_prints(&mut self, to: (u32, u32, u32), n: Id, title: &str, url: &str) { if !self.lately() { if self.saves.nagged == Some(self.acts) { return; } self.saves.nagged = Some(self.acts); } self.acted = None; self.print_for(to, n, title, url); }
    fn print_for(&mut self, to: (u32, u32, u32), n: Id, title: &str, url: &str) {
        if self.saves.print.is_some() { return; } self.saves.last += 1; let no = self.saves.last; let host = net::host(url); let what = if title.is_empty() { &host } else { title };
        if self.split.farm.as_mut().is_some_and(|f| f.nest.print(no, to.0, what, &host)) { self.saves.print = Some((no, to, n)); }
    }
    /// La persona ya ha dicho con qué impresora: por ahí van las hojas. Sin eso (0), ha dicho que no.
    pub(super) fn paper_in(&mut self, at: Option<usize>, h: u64, l: Vec<u32>, only: Id) {
        let out = plat::given(h); let Some(i) = at.filter(|_| self.printing.is_none()) else { return }; self.js_do(i, |v| web::printing(v, true)); let of = (self.tabs[i].id, self.tabs[i].page_gen);
        match (out, paper::Job::of(&l)) { (Some(out), Some(job)) => self.printing = Some(Printing { out, job, only, of, since: Instant::now(), asked: false }), _ => { self.js_do(i, |v| web::printing(v, false)); } }
    }
    /// Espera a que la página tenga sus fotos y sus reglas para papel, y la imprime. Dice cuánto falta para volver a mirar.
    pub(super) fn print_tick(&mut self) -> Option<Duration> {
        let x = self.printing.as_ref()?; let (of, gone, asked, only) = (x.of, x.since.elapsed(), x.asked, x.only); let Some(i) = self.tabs.iter().position(|t| (t.id, t.page_gen) == of && t.page.is_some()) else { self.printing = None; return None };
        if gone < Duration::from_millis(30) { return Some(Duration::from_millis(30) - gone); }   // lo que haga la página al saberlo
        if !asked {
            self.printing.as_mut()?.asked = true; let p = self.tabs[i].page.as_mut()?; if p.pdf.is_none() { let _ = catch_unwind(AssertUnwindSafe(|| p.update())); let on = Env { paper: true, ..p.env }; for s in p.sheets.iter_mut().filter(|s| s.asked && s.ready && !s.bad && s.text.is_empty() && !s.url.is_empty() && !media_matches(&p.env, &s.media) && media_matches(&on, &s.media)) { (s.asked, s.ready) = (false, false); } self.want_css(i, false); self.want_images_in(i, -1e9, 1e9); }
            // las de un marco escondido no están en ningún sitio de la página
            let p = self.tabs[i].page.as_mut()?; if let Some(g) = p.dom.guest(only) { let l: Vec<Id> = p.dom.all(g).filter(|&n| is!(p.dom.n[n].tag, "img")).collect(); for &n in &l { if let Some(k) = p.im.ask(&p.dom, n) { p.im.v[k].now = true; } } self.screen(i, l); }
        }
        let p = self.tabs[i].page.as_mut()?; if gone < WAIT && p.pdf.is_none() && (p.sheets.iter().any(|s| !s.ready) || p.im.v.iter().any(|m| m.state == Load::Asked)) { return Some(WAIT - gone); }
        let Printing { mut out, job, .. } = self.printing.take()?; let (mut b, own) = (vec![], link().is_none()); let mut o = paper::Press::new(if own { &mut b as &mut dyn std::io::Write } else { &mut out }, job.w);
        // si se corta (la persona anula, o no hay sitio), la impresora se entera porque no llega el final
        let done = catch_unwind(AssertUnwindSafe(|| match p.pdf.take() { Some(mut v) => { let r = paper::pdf(&mut v, &job, &mut o); p.pdf = Some(v); r } None => match paper::lone(p, only) { Some(mut q) => { let r = paper::web(&mut q, &job, &mut o); std::mem::swap(&mut p.im, &mut q.im); r } None => paper::web(p, &job, &mut o) } })); if let Ok(Ok(())) = done { let _ = o.end(); } else { drop(o); }
        if own { let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let _ = std::io::Write::write_all(&mut out, &b); }); }   // las páginas del navegador están en la ventana, que no puede quedarse esperando a la impresora
        self.js_do(i, |v| web::printing(v, false)); if i == self.cur { self.cmd(Cmd::View); } self.tidy = Some(Instant::now() + Duration::from_secs(2)); Some(Duration::ZERO)
    }
}
