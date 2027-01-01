//! Descargas: qué se guarda en vez de enseñarse, y con qué nombre. El nombre lo propone una web, así que no puede elegir carpeta, ni hacerse pasar por
//! otro tipo de archivo, ni ser uno de esos que Windows abre solo con mirar la carpeta. Lo vuelve a limpiar el lanzador, que es quien crea el archivo.
use crate::net::{self, Response};

/// Lo que el navegador sabe enseñar.
pub fn shown(ctype: &str) -> bool { let t = ctype.split(';').next().unwrap_or("").trim(); matches!(t, "" | "text/html" | "application/xhtml+xml") || pdf(t) || t.starts_with("image/") || t.starts_with("text/") || ["json", "xml", "javascript"].iter().any(|k| t.contains(k)) }
/// ¿Es un PDF? Sabe leerlos `pdf`.
pub fn pdf(ctype: &str) -> bool { matches!(ctype.split(';').next().unwrap_or("").trim(), "application/pdf" | "application/x-pdf" | "text/pdf") }
/// Le apunta cómo se llama, que solo lo sabe quien lo ha pedido.
pub fn label(r: &mut Response) { if pdf(&r.ctype) { let last = r.url.split('#').next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string(); let hint = if r.url.starts_with("file:") { String::from_utf8_lossy(&net::unpct(last.as_bytes())).into_owned() } else { String::new() }; r.ctype = format!("application/pdf; name={}", name(r, &hint)); } }
/// ¿Este documento es para guardarlo?
pub fn keeps(r: &Response) -> bool { (200..300).contains(&r.status) && r.status != 204 && (r.head("content-disposition").trim_start().to_ascii_lowercase().starts_with("attachment") || !shown(&r.ctype)) }
/// Signos que no se ven o que dan la vuelta al texto: con ellos, `foto gpj.exe` se leería al revés.
pub fn sly(c: char) -> bool { c.is_control() || matches!(c as u32, 0xAD | 0x61C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF) }
/// ¿Puede hacer algo en el equipo con solo abrirlo? Programas, guiones, instaladores, discos que se montan y documentos que llevan programas dentro.
pub fn acts(name: &str) -> bool {
    const L: &str = " exe com scr cpl msi msp mst msix msixbundle appx appxbundle appinstaller bat cmd ps1 ps1xml ps2 psc1 psd1 psm1 vb vbs vbe js jse ws wsf wsh wsc sct hta dll sys drv ocx jar jnlp reg inf ins isp job chm hlp gadget application appref-ms xbap xll xla xlam iqy slk rdp msc diagcab iso img vhd vhdx one docm dotm xlsm xltm pptm potm ppam ppsm sldm ade adp mdb accde vsto crx sh ";
    name.rsplit_once('.').is_some_and(|(_, e)| L.contains(&format!(" {} ", e.trim_end().to_lowercase())) && !e.trim().is_empty() && !e.trim_end().contains(' '))
}
/// Un nombre que sirve en Windows y no engaña a nadie.
pub fn tidy(name: &str) -> String {
    let s = name.rsplit(['/', '\\']).next().unwrap_or(""); let s: String = s.chars().filter(|&c| !sly(c)).map(|c| if "<>:\"|?*".contains(c) { '_' } else { c }).collect(); let s = s.trim_matches([' ', '.', '\u{A0}', '\u{3000}']); if s.is_empty() { return "descarga".into(); }
    let (stem, ext) = s.rsplit_once('.').filter(|e| e.1.chars().count() <= 20).map_or((s, String::new()), |(a, b)| (a, format!(".{b}"))); let mut o: String = stem.chars().take(120).collect(); o = o.trim_end_matches([' ', '.']).to_string() + &ext;
    let first = o.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase(); let port = |p: &str| first.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c))); if matches!(&first[..], "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$") || port("COM") || port("LPT") { o.insert(0, '_'); }
    // Atajos, carpetas disfrazadas y ajustes de carpeta: Windows los lee, o sale a la red a por su icono, con solo verlos.
    let low = o.to_lowercase(); if matches!(&low[..], "desktop.ini" | "autorun.inf" | "thumbs.db") || [".lnk", ".scf", ".url", ".pif", ".website", ".local", ".manifest", ".library-ms", ".search-ms", ".searchconnector-ms", ".settingcontent-ms", ".theme", ".themepack", ".deskthemepack"].iter().any(|e| low.ends_with(e)) { o += ".descarga"; } o
}
/// El nombre que manda el servidor: `filename*=UTF-8''…` antes que `filename="…"`.
fn told(h: &str) -> Option<String> {
    let low = h.to_ascii_lowercase(); let at = |k: &str| { let mut from = 0; while let Some(i) = low[from..].find(k).map(|i| i + from) { let before = low[..i].trim_end(); if before.ends_with(';') { let v = h[i + k.len()..].trim_start(); if let Some(v) = v.strip_prefix('=') { return Some(v.trim_start()); } } from = i + k.len(); } None };
    if let Some((set, v)) = at("filename*").and_then(|v| v.split(';').next()?.trim().trim_matches('"').split_once('\'')) { let v = net::unpct(v.split_once('\'').map_or(v, |x| x.1).as_bytes()); return Some(if set.eq_ignore_ascii_case("utf-8") { String::from_utf8_lossy(&v).into_owned() } else { v.iter().map(|&b| b as char).collect() }); }
    let v = at("filename")?; let s = if let Some(q) = v.strip_prefix('"') { let (mut o, mut esc) = (String::new(), false); for c in q.chars() { if esc { o.push(c); esc = false; } else if c == '\\' { esc = true; } else if c == '"' { break; } else { o.push(c); } } o } else { v.split(';').next().unwrap_or("").trim().into() };
    // Muchos servidores mandan aquí UTF-8 sin decirlo: llega como si cada byte fuera una letra. Y otros, con tantos por ciento.
    let s = if s.chars().all(|c| (c as u32) < 256) && !s.is_ascii() { String::from_utf8(s.chars().map(|c| c as u8).collect()).unwrap_or(s) } else { s }; Some(if s.contains('%') { String::from_utf8(net::unpct(s.as_bytes())).unwrap_or(s) } else { s })
}
/// Cómo se va a llamar: lo que diga el servidor, lo que diga la página (`hint`) o lo último de la dirección.
pub fn name(r: &Response, hint: &str) -> String {
    let said = told(r.head("content-disposition")).filter(|s| !s.trim().is_empty()).or_else(|| (!hint.trim().is_empty()).then(|| hint.to_string())); let firm = said.is_some();
    let s = tidy(&said.unwrap_or_else(|| net::parse(r.url.as_bytes()).filter(|u| u.web()).map_or(String::new(), |u| String::from_utf8_lossy(&net::unpct(u.path.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").as_bytes())).into_owned())));
    if s.contains('.') || (firm && r.ctype.is_empty()) { return s; } let t = r.ctype.split(';').next().unwrap_or("").trim(); KINDS.iter().find(|k| k.0 == t).map_or(s.clone(), |k| s + "." + k.1.split(' ').next().unwrap_or(""))
}
/// Los tipos de archivo más corrientes y cómo acaban sus nombres.
const KINDS: &[(&str, &str)] = &[("image/jpeg", "jpg jpeg jpe jfif"), ("image/png", "png"), ("image/gif", "gif"), ("image/webp", "webp"), ("image/svg+xml", "svg"), ("image/bmp", "bmp"), ("image/avif", "avif"), ("image/heic", "heic"), ("image/tiff", "tif tiff"), ("image/x-icon", "ico"), ("video/mp4", "mp4 m4v"), ("video/webm", "webm"), ("video/quicktime", "mov"), ("video/x-matroska", "mkv"), ("video/x-msvideo", "avi"),
    ("audio/mpeg", "mp3"), ("audio/ogg", "ogg oga opus"), ("audio/wav", "wav"), ("audio/mp4", "m4a"), ("audio/flac", "flac"), ("audio/aac", "aac"), ("application/pdf", "pdf"), ("application/zip", "zip"), ("application/x-zip-compressed", "zip"), ("text/plain", "txt"), ("text/csv", "csv"), ("text/html", "html htm"), ("application/json", "json"), ("text/xml", "xml"), ("text/css", "css"), ("text/javascript", "js mjs"), ("text/markdown", "md"), ("application/rtf", "rtf"), ("application/epub+zip", "epub"),
    ("application/msword", "doc"), ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "docx"), ("application/vnd.ms-excel", "xls"), ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "xlsx"), ("application/vnd.ms-powerpoint", "ppt"), ("application/vnd.openxmlformats-officedocument.presentationml.presentation", "pptx"), ("application/vnd.oasis.opendocument.text", "odt"), ("application/vnd.oasis.opendocument.spreadsheet", "ods")];
/// De qué tipo es un archivo, por cómo acaba su nombre.
pub fn kind(name: &str) -> &'static str { let e = name.rsplit_once('.').map_or(String::new(), |e| e.1.to_ascii_lowercase()); KINDS.iter().find(|k| k.1.split(' ').any(|x| x == e)).map_or("", |k| k.0) }
/// Lo que dice una web que admite (`.pdf,image/*`), como lo entiende el cuadro de Windows: `*.pdf;*.jpg;…`. Nada: todo.
pub fn filter(accept: &str) -> String {
    let mut o: Vec<&str> = vec![]; let low = accept.to_ascii_lowercase(); for t in low.split(',').map(str::trim) { if let Some(e) = t.strip_prefix('.') { if (1..=10).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) { o.push(e); } } else { o.extend(KINDS.iter().filter(|k| k.0 == t || t.strip_suffix('*').is_some_and(|f| f.len() > 2 && k.0.starts_with(f))).flat_map(|k| k.1.split(' '))); } }
    let mut l: Vec<String> = vec![]; for e in o { let e = format!("*.{e}"); if !l.contains(&e) && l.len() < 60 { l.push(e); } } l.join(";")
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn tipos_de_archivo() { assert_eq!((kind("a.JPG"), kind("a.tar.zip"), kind("a.zzz"), kind("jpg")), ("image/jpeg", "application/zip", "", "")); assert_eq!(filter(" .PDF, image/png,.a|b,.;*,image/png , .png"), "*.pdf;*.png"); assert!(filter("image/*").starts_with("*.jpg;*.jpeg") && !filter("image/*").contains("mp4")); assert_eq!((&filter("*/*")[..], &filter("application/x-raro")[..], &filter("*")[..]), ("", "", "")); }
    #[test] fn los_que_hacen_algo() { for n in ["a.exe", "A.EXE", "foto.jpg.scr", "x.ps1 ", "disco.iso", "hoja.xlsm", "x.JAR"] { assert!(acts(&tidy(n)), "{n}"); } for n in ["a.pdf", "exe", "a.exe.txt", "a.zip", "a.docx", "a.", "a. exe b", "programa exe"] { assert!(!acts(&tidy(n)), "{n}"); } }
    /// Ningún nombre sale de la carpeta, ni engaña, ni pisa algo de Windows.
    #[test] fn nombres_de_archivo() {
        for (a, b) in [("informe final.pdf", "informe final.pdf"), ("../../Inicio/x.exe", "x.exe"), ("C:\\Windows\\y.dll", "y.dll"), ("a:b.txt", "a_b.txt"), ("x.txt:Zone.Identifier", "x.txt_Zone.Identifier"), ("foto\u{202E}gpj.exe", "fotogpj.exe"), ("con", "_con"), ("Aux.txt", "_Aux.txt"), ("COM1.log", "_COM1.log"), ("com¹", "_com¹"), ("LPT12.txt", "LPT12.txt"), ("nul .txt", "_nul.txt"), ("a.lnk", "a.lnk.descarga"), ("Desktop.INI", "Desktop.INI.descarga"), ("x.exe. . ", "x.exe"), ("...", "descarga"), ("", "descarga"), ("a\r\n\0b.txt", "ab.txt"), ("ñandú 日本.txt", "ñandú 日本.txt"), ("..", "descarga")] { assert_eq!(tidy(a), b, "{a:?}"); assert_eq!(tidy(b), b); }
        let l = tidy(&format!("{}.tar.gz", "ñ".repeat(500))); assert!(l.ends_with(".gz") && l.chars().count() <= 141, "{l}");
        let n = |cd: &str, hint: &str, url: &str, t: &str| name(&Response { url: url.into(), ctype: t.into(), heads: vec![("content-disposition".into(), cd.into())], status: 200, ..Default::default() }, hint); let u = "https://uno.example/a/hoja%20uno.xls?b=/c.d";
        assert_eq!(n("attachment; filename=\"a \\\"b\\\"; c.txt\"; x=1", "", u, ""), "a _b_; c.txt"); assert_eq!(n("attachment; filename=\"x.txt\"; filename*=UTF-8''a%C3%B1o%20nuevo.txt", "", u, ""), "año nuevo.txt"); assert_eq!(n("attachment; filename=aÃ±o.txt", "", u, ""), "año.txt"); assert_eq!(n("attachment;FileName = hoja.csv ; y", "otro.txt", u, ""), "hoja.csv");
        assert_eq!(n("attachment", "", u, ""), "hoja uno.xls"); assert_eq!(n("", "mio.txt", u, ""), "mio.txt"); assert_eq!(n("", "", "https://uno.example/", "application/pdf"), "descarga.pdf"); assert_eq!(n("", "", "blob:https://uno.example/1-2", "image/png"), "descarga.png"); assert_eq!(n("attachment; filename=\"..\\..\\x.scf\"", "", u, ""), "x.scf.descarga"); assert_eq!(n("attachment; filename*=UTF-8''%2e%2e%2fz.txt", "", u, ""), "z.txt"); assert_eq!(n("attachment; myfilename=a.txt", "", u, ""), "hoja uno.xls");
        let k = |cd: &str, t: &str, status: u16| keeps(&Response { ctype: t.into(), heads: vec![("content-disposition".into(), cd.into())], status, ..Default::default() }); assert!(k("", "application/zip", 200) && k(" Attachment", "text/html", 200) && !k("", "application/pdf; q=1", 200) && k("attachment", "application/pdf", 200) && !k("inline", "text/html", 200) && !k("", "", 200) && !k("attachment", "text/html", 404) && !k("", "image/svg+xml", 200));
    }
}
