//! El recuadro de elegir de un campo: un día, una hora, un color o una de las opciones de su lista.
use super::*;
use super::ext_ui::Hit;
use crate::dates::{self, Kind, When, day, of_day};
use crate::html::Dom;

#[derive(Clone, PartialEq)] enum Act { Go(i64), Years, Year(i64), Month(u32), Day(i64), Hour(u32), Min(u32), Now, Clear, Take(String), Nothing }
/// Un hueco del recuadro: dónde, qué pone, qué hace y cómo se ve.
struct Cell { at: [f32; 4], text: String, act: Act, look: Look }
#[derive(Clone, Copy, PartialEq)] enum Look { Plain, Dim, On, Today, Off, Title, Swatch(u32) }
#[derive(Clone, Copy, PartialEq)] enum What { When(Kind), Color, List }
/// `y`, `m`: lo que se está mirando. `years`: eligiendo el año.
pub(super) struct Pick { gen_: u32, n: Id, what: What, y: i64, m: u32, years: bool }
pub(super) const PICK: usize = usize::MAX - 4; const W: f32 = 268.; const ROWS: usize = 8;

fn what(d: &Dom, n: Id) -> Option<What> { if n == NONE || !is!(d.n[n].tag, "input") || crate::dial::off(d, n) || d.has(n, a!("readonly")) { return None; } let ty = atom(d.attr(n, a!("type"))); dates::kind(ty).map(What::When).or(if is!(ty, "color") { Some(What::Color) } else if d.is_text(n) && d.has(n, a!("list")) { Some(What::List) } else { None }) }
/// Las opciones de su `<datalist>` que contienen lo escrito.
fn options(p: &Page, n: Id) -> Vec<(String, String)> {
    let d = &p.dom; let id = crate::util::exact(d.attr(n, a!("list"))); let Some(l) = d.all(d.tree(n)).find(|&k| is!(d.n[k].tag, "datalist") && d.n[k].id == id) else { return vec![] }; let was = p.ctls.get(&n).map_or(String::new(), |c| c.value.to_lowercase());
    d.options(l).into_iter().filter(|&o| !d.has(o, a!("disabled"))).map(|o| { let t = d.text_of(o).text().trim().to_string(); let v = d.attr_opt(o, a!("value")).map_or(t.clone(), |v| v.text()); let t = d.attr_opt(o, a!("label")).map_or(t, |v| v.text()); (v, t) }).filter(|(v, t)| *v != was && (v.to_lowercase().contains(&was) || t.to_lowercase().contains(&was))).map(|(v, t)| { let s = if t.is_empty() || t == v { v.clone() } else { format!("{v}  {t}") }; (v, s) }).collect::<Vec<_>>()
}
fn color(h: f32, l: f32) -> u32 { let f = |n: f32| { let k = (n + h / 30.) % 12.; let a = 0.85 * l.min(1. - l); ((l - a * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u32 }; f(0.) << 16 | f(8.) << 8 | f(4.) }

impl Pick { pub(super) fn is(&self, n: Id) -> bool { self.n == n } }
impl App {
    /// Abre el que le toque a ese campo, si le toca alguno.
    pub(super) fn pick_open(&mut self, n: Id) {
        if self.under.is_some() { return; } let t = &self.tabs[self.cur]; let Some(p) = &t.page else { return }; let Some(what) = what(&p.dom, n) else { self.pick_shut(); return }; let v = p.ctls.get(&n).map_or("", |c| &c.value); let w = if let What::When(k) = what { dates::read(k, v).filter(|_| k != Kind::Time) } else { None }.unwrap_or_else(dates::today); self.pick = Some(Pick { gen_: t.page_gen, n, what, y: w.y, m: w.m, years: false }); self.hint_off(); self.cmd(Cmd::View);
    }
    pub(super) fn pick_shut(&mut self) -> bool { let on = self.pick.take().is_some(); if on { self.cmd(Cmd::View); } on }
    fn cells(&self) -> Option<(Page_<'_>, Vec<Cell>, [f32; 2])> {
        let k = self.pick.as_ref()?; let t = self.tabs.get(self.cur).filter(|t| t.page_gen == k.gen_)?; let p = t.page.as_ref().filter(|p| p.dom.attached(k.n))?; let v = p.ctls.get(&k.n).map_or("", |c| &c.value); let mut o = vec![]; let mut put = |x: f32, y: f32, w: f32, h: f32, text: String, act: Act, look: Look| o.push(Cell { at: [x, y, w, h], text, act, look });
        let size = match k.what {
            What::Color => { for r in 0..7 { for c in 0..10 { let rgb = if r == 6 { let g = 255 * (9 - c as u32) / 9; g << 16 | g << 8 | g } else { color([0., 25., 48., 75., 130., 170., 200., 222., 268., 320.][c], [0.9, 0.78, 0.63, 0.5, 0.37, 0.24][r]) }; let hex = format!("#{rgb:06x}"); let on = hex == v; put(12. + c as f32 * 24.6, 12. + r as f32 * 24.6, 22., 22., if on { "\u{E73E}".into() } else { String::new() }, Act::Take(hex), Look::Swatch(0xFF00_0000 | rgb)); } } [W, 194.] }
            What::List => { let l = options(p, k.n); if l.is_empty() { return None; } let w = p.lay.pos(k.n).map_or(W, |r| r[2] / self.dpi).clamp(160., 600.); for (i, (v, s)) in l.iter().take(ROWS).enumerate() { put(4., 4. + i as f32 * 30., w - 8., 30., s.clone(), Act::Take(v.clone()), Look::Title); } [w, 8. + l.len().min(ROWS) as f32 * 30.] }
            What::When(kind) => {
                let was = dates::read(kind, v); let now = dates::today(); let at = |k: Atom| p.dom.attr(self.pick.as_ref().unwrap().n, k).text(); let (lo, hi) = (at(a!("min")), at(a!("max"))); let fits = |w: When| { let s = w.iso(kind); let cut = |l: &str| s.get(..l.len().min(s.len())).unwrap_or(&s).to_string(); (lo.is_empty() || cut(&lo) >= lo) && (hi.is_empty() || cut(&hi) <= hi) }; let of = |on: bool, today: bool, ok: bool| if !ok { Look::Off } else if on { Look::On } else if today { Look::Today } else { Look::Plain }; let mut y = 8.;
                if kind != Kind::Time {
                    let only = kind == Kind::Month; let step = if k.years { 240 } else if only { 12 } else { 1 }; let name = if k.years { format!("{} - {}", k.y - k.y.rem_euclid(20), k.y - k.y.rem_euclid(20) + 19) } else if only { k.y.to_string() } else { if crate::say::code() == "es" { format!("{} de {}", dates::MONTHS[k.m as usize - 1], k.y) } else { format!("{} {}", loc(dates::MONTHS[k.m as usize - 1]), k.y) } };
                    put(8., y, 32., 32., "\u{E76B}".into(), Act::Go(-step), Look::Plain); put(44., y, W - 88., 32., name, Act::Years, Look::Plain); put(W - 40., y, 32., 32., "\u{E76C}".into(), Act::Go(step), Look::Plain); y += 38.;
                    if k.years { let from = k.y - k.y.rem_euclid(20); for i in 0..20 { let v = from + i; put(8. + (i % 4) as f32 * 63., y + (i / 4) as f32 * 36., 63., 36., v.to_string(), Act::Year(v), of(was.is_some_and(|w| w.y == v), v == now.y, (1..=9999).contains(&v))); } return Some((Page_(p), o, [W, y + 188.])); }
                    if only { for m in 1..=12u32 { let w = When { y: k.y, m, d: 1, ..now }; put(8. + ((m - 1) % 3) as f32 * 84., y + ((m - 1) / 3) as f32 * 38., 84., 38., loc(dates::MONTHS[m as usize - 1]).into(), Act::Month(m), of(was.is_some_and(|w| (w.y, w.m) == (k.y, m)), (now.y, now.m) == (k.y, m), fits(w))); } y += 156.; }
                    else {
                        for (i, s) in loc("L M X J V S D").split(' ').enumerate() { put(8. + i as f32 * 36., y, 36., 22., s.into(), Act::Nothing, Look::Dim); } y += 24.; let first = day(k.y, k.m, 1); let from = first - (first + 3).rem_euclid(7);
                        for i in 0..42 { let n = from + i; let (yy, m, d) = of_day(n); let w = When { y: yy, m, d, ..was.unwrap_or(now) }; let on = was.is_some_and(|w| if kind == Kind::Week { dates::week(day(w.y, w.m, w.d)) == dates::week(n) } else { (w.y, w.m, w.d) == (yy, m, d) }); let look = of(on, (now.y, now.m, now.d) == (yy, m, d), fits(w) && (1..=9999).contains(&yy)); put(8. + (i % 7) as f32 * 36., y + (i / 7) as f32 * 32., 36., 32., d.to_string(), Act::Day(n), if look == Look::Plain && m != k.m { Look::Dim } else { look }); } y += 196.;
                    }
                }
                if matches!(kind, Kind::Time | Kind::Both) {
                    let w = was.unwrap_or(When { h: 99, n: 99, ..now }); let small = kind == Kind::Both; let (cols, h) = if small { (12, 24.) } else { (6, 30.) }; let cw = 252. / cols as f32; let base = was.unwrap_or(now);
                    for i in 0..24u32 { put(8. + (i % cols) as f32 * cw, y + (i / cols) as f32 * h, cw, h, format!("{i:02}"), Act::Hour(i), of(w.h == i, false, small || fits(When { h: i, n: if lo.starts_with(&format!("{i:02}")) { 59 } else { 0 }, ..base }))); } y += (24 / cols) as f32 * h + 8.;
                    for i in 0..12u32 { let m = i * 5; put(8. + (i % cols) as f32 * cw, y + (i / cols) as f32 * h, cw, h, format!(":{m:02}"), Act::Min(m), of(w.n == m, false, fits(When { n: m, ..base }))); } y += (12 / cols) as f32 * h + 6.;
                }
                put(8., y, 126., 32., match kind { Kind::Time => "Ahora", Kind::Month => "Este mes", Kind::Week => "Esta semana", _ => "Hoy" }.into(), Act::Now, if fits(now) { Look::Plain } else { Look::Off }); put(134., y, 126., 32., "Borrar".into(), Act::Clear, if v.is_empty() || p.dom.has(k.n, a!("required")) { Look::Off } else { Look::Plain }); [W, y + 40.]
            }
        }; Some((Page_(p), o, size))
    }
    /// Dónde va en la ventana, y sus huecos.
    fn pick_box(&self) -> Option<([i32; 4], Vec<Cell>)> {
        let (Page_(p), l, [w, h]) = self.cells()?; let t = &self.tabs[self.cur]; let k = self.pick.as_ref()?; let [x, y, _, q] = p.lay.shown(&p.sty.v, k.n, [t.sx, t.sy], p.env.vh)?; let (w, h, gap) = (self.p(w), self.p(h), self.p(4.)); let (x, y, q) = ((x - t.sx) as i32, (y - t.sy) as i32, q as i32);
        let y = if y + q + gap + h > self.vh && y - gap >= h { y - gap - h } else { (y + q + gap).min(self.vh - h).max(0) }; Some(([x.min(self.vw - w).max(0), y, w, h], l))
    }
    pub(super) fn pick_at(&self, x: i32, y: i32) -> Option<Hit> { let ([l, t, w, h], cells) = self.pick_box()?; if x < l || y < t || x >= l + w || y >= t + h { return None; } let (x, y) = ((x - l) as f32 / self.dpi, (y - t) as f32 / self.dpi); Some(cells.iter().position(|c| x >= c.at[0] && x < c.at[0] + c.at[2] && y >= c.at[1] && y < c.at[1] + c.at[3]).map_or(Hit::Body, Hit::Button)) }
    pub(super) fn pick_click(&mut self, h: Hit) {
        self.acted = Some(Instant::now()); let Hit::Button(i) = h else { return }; let Some((_, mut l, _)) = self.cells() else { return }; if i >= l.len() || l[i].look == Look::Off { return; } let act = l.swap_remove(i).act; let now = dates::today(); let Some(k) = &mut self.pick else { return }; let n = k.n; self.cmds.push(Cmd::View);
        let kind = if let What::When(k) = k.what { k } else { Kind::Date }; let was = self.tabs[self.cur].page.as_ref().and_then(|p| dates::read(kind, &p.ctls.get(&n)?.value)).unwrap_or(When { n: if kind == Kind::Time { 0 } else { now.n }, ..now }); let mut shut = true;
        let s = match act {
            Act::Nothing => return, Act::Go(by) => { let m = (k.y * 12 + k.m as i64 - 1 + by).clamp(12, 9999 * 12 + 11); (k.y, k.m) = (m.div_euclid(12), m.rem_euclid(12) as u32 + 1); return; } Act::Years => { k.years = !k.years; return; } Act::Year(y) => { k.y = y; k.years = false; return; }
            Act::Month(m) => When { y: k.y, m, d: 1, ..was }.iso(kind), Act::Day(n) => { let (y, m, d) = of_day(n); (k.y, k.m) = (y, m); shut = kind != Kind::Both; When { y, m, d, ..was }.iso(kind) } Act::Hour(h) => { shut = false; When { h, s: 0, ..was }.iso(kind) } Act::Min(n) => When { n, s: 0, ..was }.iso(kind), Act::Now => now.iso(kind), Act::Clear => String::new(), Act::Take(s) => s,
        };
        if shut { self.pick = None; } let q = s.encode_utf16().count() as u32; self.put(n, s, (q, q), false); if let Some(p) = &mut self.t().page { p.dom.used.insert(n, ()); } let i = self.cur; if self.js_do(i, |v| web::tell(v, "change", Some(n), &[], &[])) { self.js(i, 30); } self.edit_was.clone_from(&self.typed); self.follow_edit();
    }
    #[cfg(test)] fn pick_mid(&self, f: impl Fn(usize, &Cell) -> bool) -> Option<(i32, i32)> { let ([l, t, ..], c) = self.pick_box()?; let c = c.iter().enumerate().find(|(i, c)| f(*i, c))?.1; Some((l + ((c.at[0] + c.at[2] / 2.) * self.dpi) as i32, t + ((c.at[1] + c.at[3] / 2.) * self.dpi) as i32)) }
    #[cfg(test)] pub(super) fn pick_spot(&self, s: &str) -> Option<(i32, i32)> { self.pick_mid(|_, c| c.text == s) }
    #[cfg(test)] pub(super) fn pick_nth(&self, n: usize) -> (i32, i32) { self.pick_mid(|i, _| i == n).unwrap() }
    pub(super) fn paint_pick(&self, c: &mut Canvas, y0: i32, sh: i32) {
        let Some(([l, t, w, h], cells)) = self.pick_box() else { return }; if t >= y0 + sh || t + h <= y0 { return; } let y = t - y0; let ui = font_family(b"system-ui"); let (f, b, ic) = (font_at(ui, self.p(13.), 400, false), font_at(ui, self.p(13.), 600, false), font_at(font_family(plat::ICONS), self.p(11.), 400, false)); let s = self.dpi; let r = [8. * s; 4]; let q = |v: f32| (v * s).round();
        c.no_clip(); c.rrect(l as f32, y as f32, w as f32, h as f32, &r, C_TAB, None); c.rrect(l as f32, y as f32, w as f32, h as f32, &r, C_OFF, Some(&[1.; 4])); let over = self.mouse.and_then(|(x, y)| self.pick_at(x, y));
        for (i, k) in cells.iter().enumerate() {
            let (x, u, cw, ch) = (l as f32 + q(k.at[0]), y as f32 + q(k.at[1]), q(k.at[2]), q(k.at[3])); let m = q(1.); let back = match k.look { Look::On => C_ON, Look::Swatch(v) => v, Look::Off | Look::Dim if k.act == Act::Nothing => 0, _ if over == Some(Hit::Button(i)) && k.look != Look::Off => C_OFF, _ => 0 }; if back != 0 { c.rrect(x + m, u + m, cw - 2. * m, ch - 2. * m, &[5. * s; 4], back, None); } if k.look == Look::Today || matches!(k.look, Look::Swatch(_)) && over == Some(Hit::Button(i)) { c.rrect(x + m, u + m, cw - 2. * m, ch - 2. * m, &[5. * s; 4], if k.look == Look::Today { C_ON } else { C_TXT }, Some(&[1.5 * s; 4])); }
            let ink = match k.look { Look::On => C_BG, Look::Dim => C_DIM, Look::Off => C_OFF, Look::Swatch(v) => if (v >> 8 & 255) > 140 { 0xFF00_0000 } else { 0xFFFF_FFFF }, _ => C_TXT }; let f = if k.text.starts_with(|c: char| ('\u{E000}'..'\u{F000}').contains(&c)) { &ic } else if k.look == Look::On || k.act == Act::Years { &b } else { &f }; c.set_clip([x as i32, u as i32, (x + cw) as i32, (u + ch) as i32]); c.text(f, if k.look == Look::Title { x + q(8.) } else { x + (cw - f.width(&k.text)) / 2. }, u + (ch - (f.asc + f.desc) as f32) / 2., &k.text, ink, 0.); c.no_clip();
        }
        for q in y.max(0)..(y + h).min(sh) { for v in c.row(q, l, (l + w).min(c.w as i32)) { *v &= 0xFF_FFFF; } }   // encima de esto no se ve ningún marco
    }
}
/// La página del campo, prestada.
struct Page_<'a>(&'a Page);
