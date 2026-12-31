//! Los campos de fecha y hora: por dentro llevan `2027-03-05`, y la persona ve y escribe `05/03/2027`.
use crate::js::date::{civil, days};
use crate::util::*;
use crate::{a, is, sw};

#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Kind { Date, Both, Month, Week, Time }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] pub struct When { pub y: i64, /** 1-12 */ pub m: u32, pub d: u32, pub h: u32, pub n: u32, pub s: u32 }
pub const MONTHS: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
pub fn kind(ty: Atom) -> Option<Kind> { Some(sw!(ty; "date" => Kind::Date, "datetime-local" => Kind::Both, "month" => Kind::Month, "week" => Kind::Week, "time" => Kind::Time, _ => return None)) }
/// Días desde 1970, y al revés.
pub fn day(y: i64, m: u32, d: u32) -> i64 { days(y as f64, m as f64 - 1.) as i64 + d as i64 - 1 }
pub fn of_day(n: i64) -> (i64, u32, u32) { let (y, m, d) = civil(n); (y, m as u32 + 1, d as u32) }
pub fn long(y: i64, m: u32) -> u32 { (day(if m == 12 { y + 1 } else { y }, m % 12 + 1, 1) - day(y, m, 1)) as u32 }
/// Año y semana en los que cae un día: la semana 1 es la del primer jueves.
pub fn week(n: i64) -> (i64, u32) { let thu = n - (n + 3).rem_euclid(7) + 3; let y = of_day(thu).0; (y, ((thu - day(y, 1, 1)) / 7 + 1) as u32) }
fn monday(y: i64, w: u32) -> i64 { let n = day(y, 1, 4); n - (n + 3).rem_euclid(7) + (w as i64 - 1) * 7 }
impl When {
    fn ok(self, k: Kind) -> Option<When> { ((k == Kind::Time || (1..=9999).contains(&self.y) && (1..=12).contains(&self.m) && self.d >= 1 && self.d <= long(self.y, self.m)) && self.h < 24 && self.n < 60 && self.s < 60).then_some(self) }
    pub fn iso(&self, k: Kind) -> String {
        let t = if self.s > 0 { format!("{:02}:{:02}:{:02}", self.h, self.n, self.s) } else { format!("{:02}:{:02}", self.h, self.n) }; let d = format!("{:04}-{:02}-{:02}", self.y, self.m, self.d);
        match k { Kind::Date => d, Kind::Both => format!("{d}T{t}"), Kind::Month => d[..7].into(), Kind::Time => t, Kind::Week => { let (y, w) = week(day(self.y, self.m, self.d)); format!("{y:04}-W{w:02}") } }
    }
}
/// Lee un valor de dentro; si no tiene la forma justa, no vale.
pub fn read(k: Kind, s: &str) -> Option<When> {
    let num = |s: &str, l: usize| if s.len() == l && s.bytes().all(|c| c.is_ascii_digit()) { s.parse::<u32>().ok() } else { None };
    let date = |s: &str| -> Option<When> { let mut p = s.split('-'); let w = When { y: num(p.next()?, 4)? as i64, m: num(p.next()?, 2)?, d: match p.next() { Some(d) if k != Kind::Month => num(d, 2)?, None if k == Kind::Month => 1, _ => return None }, ..Default::default() }; if p.next().is_some() { None } else { Some(w) } };
    let time = |s: &str, w: When| -> Option<When> { let mut p = s.split(':'); let (h, n) = (num(p.next()?, 2)?, num(p.next()?, 2)?); let s = match p.next() { Some(s) => num(s.split('.').next()?, 2)?, None => 0 }; if p.next().is_some() { None } else { Some(When { h, n, s, ..w }) } };
    match k { Kind::Date | Kind::Month => date(s)?, Kind::Both => { let (d, t) = s.split_once(['T', ' '])?; time(t, date(d)?)? } Kind::Time => time(s, When::default())?, Kind::Week => { let (y, w) = s.split_once("-W")?; let (y, w) = (num(y, 4)? as i64, num(w, 2)?); let n = monday(y, w); if w == 0 || week(n) != (y, w) { return None; } let (y, m, d) = of_day(n); When { y, m, d, ..Default::default() } } }.ok(k)
}
/// Cómo se le enseña a la persona.
pub fn show(k: Kind, v: &str) -> String {
    let Some(w) = read(k, v) else { return String::new() }; let t = if w.s > 0 { format!("{:02}:{:02}:{:02}", w.h, w.n, w.s) } else { format!("{:02}:{:02}", w.h, w.n) };
    match k { Kind::Date => crate::say::date(w.y, w.m, w.d), Kind::Both => format!("{} {t}", crate::say::date(w.y, w.m, w.d)), Kind::Month => crate::say::month(w.y, w.m), Kind::Time => t, Kind::Week => { let (y, n) = week(day(w.y, w.m, w.d)); crate::say::say(&format!("semana {n:02} de {y:04}")).into() } }
}
pub fn model(k: Kind) -> std::borrow::Cow<'static, str> { crate::say::say(match k { Kind::Date => "dd/mm/aaaa", Kind::Both => "dd/mm/aaaa hh:mm", Kind::Month => "mm/aaaa", Kind::Week => "semana nn de aaaa", Kind::Time => "hh:mm" }) }
/// Lo que ha escrito la persona, por dentro. Vacío si aún no es una fecha.
pub fn guess(k: Kind, s: &str) -> String {
    let l: Vec<&str> = s.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).collect(); let at = |i: usize| l.get(i).filter(|s| s.len() < 5).and_then(|s| s.parse::<u32>().ok()); let year = |i: usize| at(i).filter(|_| matches!(l[i].len(), 2 | 4)).map(|y| if l[i].len() == 2 { y + 2000 } else { y } as i64);
    let w = (|| { let date = || { let back = l.first()?.len() == 4; Some(When { y: year(if back { 0 } else { 2 })?, m: at(1)?, d: at(if back { 2 } else { 0 })?, ..Default::default() }) }; let time = |i: usize, w: When| Some(When { h: at(i)?, n: at(i + 1)?, s: at(i + 2).unwrap_or(0), ..w }).filter(|_| l[i + 1].len() == 2);
        match k { Kind::Date if l.len() == 3 => date(), Kind::Both if l.len() >= 5 => time(3, date()?), Kind::Time if l.len() >= 2 => time(0, When::default()), Kind::Month if l.len() == 2 => { let back = l[0].len() == 4; Some(When { y: year(!back as usize)?, m: at(back as usize)?, d: 1, ..Default::default() }) } Kind::Week if l.len() == 2 => read(k, &format!("{:04}-W{:02}", year(1)?, at(0)?)), _ => None } })();
    w.and_then(|w| w.ok(k)).map_or(String::new(), |w| w.iso(k))
}
pub fn today() -> When { let t = crate::js::date::local_now() as i64; let (y, m, d) = of_day(t.div_euclid(86_400_000)); let s = t.rem_euclid(86_400_000) / 60_000; When { y, m, d, h: (s / 60) as u32, n: (s % 60) as u32, s: 0 } }

#[test] fn fechas() {
    use Kind::*;
    for (k, v, w) in [(Date, "2027-03-05", "05/03/2027"), (Both, "2024-02-29T09:05", "29/02/2024 09:05"), (Month, "2026-12", "12/2026"), (Time, "23:59:07", "23:59:07"), (Week, "2026-W53", "semana 53 de 2026"), (Week, "2021-W01", "semana 01 de 2021")] { assert_eq!(show(k, v), w); assert_eq!(guess(k, w), v); assert_eq!(read(k, v).unwrap().iso(k), v); }
    for (k, v) in [(Date, "2023-02-29"), (Date, "2023-2-1"), (Date, "0000-01-01"), (Date, "ñ-01-01"), (Date, "2023-01-01-01"), (Time, "24:00"), (Week, "2025-W53"), (Week, "2025-W00"), (Month, "2026-13"), (Both, "2024-01-01"), (Both, "T")] { assert_eq!(read(k, v), None, "{v}"); }
    assert_eq!((guess(Date, "5-3-27"), guess(Date, "31/2/2027"), guess(Date, "5/3/2"), guess(Date, "2027-03-05"), guess(Time, "7:5"), guess(Time, "7:05")), ("2027-03-05".into(), "".into(), "".into(), "2027-03-05".into(), "".into(), "07:05".into()));
    assert_eq!((of_day(day(1969, 12, 31)), day(1970, 1, 1), long(2024, 2), long(2100, 2), week(day(2027, 1, 1))), ((1969, 12, 31), 0, 29, 28, (2026, 53)));
}
