//! Lo que se dicen la ventana, los procesos de las webs (`app/split.rs`) y el de la red (`net::serve`), y los hilos que lo llevan de un lado a otro.
//! Lo que llega de una web puede estar escrito con mala idea: leerlo nunca falla ni reserva más de lo que de verdad ha llegado.
use crate::app::{Cursor, Item, Key, Mods};
use crate::csp::Csp;
use crate::ext::When;
use crate::gl::{Pipe as Pipe3, Sten};
use crate::net::{Kind, Request, Response, Url};
use crate::plat;
use crate::sound::{self, Say};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel}};
use std::time::{Duration, Instant};

pub trait Wire: Sized {
    fn put(&self, o: &mut Vec<u8>);
    fn get(r: &mut &[u8]) -> Option<Self>;
    fn put_all(v: &[Self], o: &mut Vec<u8>) { for x in v { x.put(o); } }
    fn get_all(n: usize, r: &mut &[u8]) -> Option<Vec<Self>> { let mut v = vec![]; for _ in 0..n { v.push(Self::get(r)?); } Some(v) }
}
fn cut<'a>(n: usize, r: &mut &'a [u8]) -> Option<&'a [u8]> { let (a, b) = r.split_at_checked(n)?; *r = b; Some(a) }
impl Wire for u8 { fn put(&self, o: &mut Vec<u8>) { o.push(*self); } fn get(r: &mut &[u8]) -> Option<u8> { Some(cut(1, r)?[0]) } fn put_all(v: &[u8], o: &mut Vec<u8>) { o.extend_from_slice(v); } fn get_all(n: usize, r: &mut &[u8]) -> Option<Vec<u8>> { Some(cut(n, r)?.to_vec()) } }
macro_rules! nums { ($($t:ty)*) => { $(impl Wire for $t { fn put(&self, o: &mut Vec<u8>) { o.extend_from_slice(&self.to_le_bytes()); } fn get(r: &mut &[u8]) -> Option<$t> { Some(<$t>::from_le_bytes(cut(size_of::<$t>(), r)?.try_into().ok()?)) } })* } }
nums!(u16 u32 i32 u64 f32 f64);
impl Wire for usize { fn put(&self, o: &mut Vec<u8>) { (*self as u64).put(o); } fn get(r: &mut &[u8]) -> Option<usize> { usize::try_from(u64::get(r)?).ok() } }
impl Wire for bool { fn put(&self, o: &mut Vec<u8>) { o.push(*self as u8); } fn get(r: &mut &[u8]) -> Option<bool> { Some(u8::get(r)? != 0) } }
/// Nada que añadir; ocupa un byte para que una lista de nadas no pueda ser infinita.
impl Wire for () { fn put(&self, o: &mut Vec<u8>) { o.push(0); } fn get(r: &mut &[u8]) -> Option<()> { u8::get(r).map(|_| ()) } }
impl<T: Wire> Wire for Vec<T> { fn put(&self, o: &mut Vec<u8>) { (self.len() as u32).put(o); T::put_all(self, o); } fn get(r: &mut &[u8]) -> Option<Vec<T>> { let n = u32::get(r)? as usize; T::get_all(n, r) } }
impl Wire for String { fn put(&self, o: &mut Vec<u8>) { (self.len() as u32).put(o); o.extend_from_slice(self.as_bytes()); } fn get(r: &mut &[u8]) -> Option<String> { String::from_utf8(Vec::get(r)?).ok() } }
impl<T: Wire> Wire for Option<T> { fn put(&self, o: &mut Vec<u8>) { self.is_some().put(o); if let Some(x) = self { x.put(o); } } fn get(r: &mut &[u8]) -> Option<Option<T>> { Some(if bool::get(r)? { Some(T::get(r)?) } else { None }) } }
impl<T: Wire + Copy, const N: usize> Wire for [T; N] { fn put(&self, o: &mut Vec<u8>) { T::put_all(self, o); } fn get(r: &mut &[u8]) -> Option<[T; N]> { T::get_all(N, r)?.try_into().ok() } }
impl<T: Wire> Wire for Box<T> { fn put(&self, o: &mut Vec<u8>) { (**self).put(o); } fn get(r: &mut &[u8]) -> Option<Box<T>> { T::get(r).map(Box::new) } }
macro_rules! tuples { ($(($($t:ident $i:tt)*))*) => { $(impl<$($t: Wire),*> Wire for ($($t,)*) { fn put(&self, o: &mut Vec<u8>) { $(self.$i.put(o);)* } fn get(r: &mut &[u8]) -> Option<Self> { Some(($($t::get(r)?,)*)) } })* } }
tuples!((A 0 B 1) (A 0 B 1 C 2) (A 0 B 1 C 2 D 3) (A 0 B 1 C 2 D 3 E 4));
macro_rules! units { ($($t:ident: $($v:ident)*;)*) => { $(impl Wire for $t { fn put(&self, o: &mut Vec<u8>) { o.push([$($t::$v),*].iter().position(|x| x == self).unwrap_or(0) as u8); } fn get(r: &mut &[u8]) -> Option<$t> { [$($t::$v),*].get(u8::get(r)? as usize).copied() } })* } }
units! { Kind: Doc Css Img Frame List Script Xhr Font Media; When: Start End Idle; Cursor: Auto Arrow Hand Text Gone Cross Move No Wait Busy Help Wide Tall Rise Fall; }
const KEYS: [Key; 24] = [Key::F3, Key::Up, Key::Down, Key::Left, Key::Right, Key::PageUp, Key::PageDown, Key::Home, Key::End, Key::Space, Key::Back, Key::Tab, Key::F4, Key::F5, Key::F6, Key::F11, Key::F12, Key::Plus, Key::Minus, Key::Enter, Key::Esc, Key::Del, Key::Shift, Key::Ctrl];
impl Wire for Key { fn put(&self, o: &mut Vec<u8>) { if let Key::Char(c) = *self { (c as u32 + 100).put(o); } else if let Key::Sign(c, k) = *self { (c as u32 | 1 << 31).put(o); k.put(o); } else { (KEYS.iter().position(|k| k == self).unwrap_or(0) as u32).put(o); } } fn get(r: &mut &[u8]) -> Option<Key> { let k = u32::get(r)?; if k >> 31 == 1 { Some(Key::Sign(char::from_u32(k & 0x7FFF_FFFF)?, u8::get(r)?)) } else if k < 100 { KEYS.get(k as usize).copied() } else { char::from_u32(k - 100).map(Key::Char) } } }
macro_rules! parts { ($($t:ident { $($f:ident)* })*) => { $(impl Wire for $t { fn put(&self, o: &mut Vec<u8>) { $(self.$f.put(o);)* } fn get(r: &mut &[u8]) -> Option<$t> { Some($t { $($f: Wire::get(r)?),* }) } })* } }
parts! { Mods { ctrl alt shift } Item { text depth on off sep } Field { x y w h text multi password max lock cue fg bg font login } Guest { host id name manifest lang perms v2 } Inner { url doc sand name csp full home under } Spot { node x y w h clip bg zoom } Kin { up top name from opaque full } Pack { css filter hide main exts } Veil { on generic sels not } Trip { url body ctype csp public posted hist sy pack kin own } Url { scheme host path frag port } }
/// La página, la pestaña y los permisos de quien pide los pone la ventana; lo que diga la web de eso ni se manda.
impl Wire for Request {
    fn put(&self, o: &mut Vec<u8>) { self.url.put(o); self.post.put(o); self.kind.put(o); self.idx.put(o); self.method.put(o); self.heads.put(o); (self.cors, self.same, self.creds, self.who, self.whole).put(o); self.csp.parts().put(o); }
    fn get(r: &mut &[u8]) -> Option<Request> { let (url, post, kind, idx, method, heads) = (Wire::get(r)?, Wire::get(r)?, Wire::get(r)?, Wire::get(r)?, Wire::get(r)?, Wire::get(r)?); let (cors, same, creds, who, whole) = Wire::get(r)?; Some(Request { url, post, kind, idx, method, heads, cors, same, creds, who, whole, csp: Arc::new(Csp::of(Wire::get(r)?)), ..Default::default() }) }
}
impl Wire for Response {
    fn put(&self, o: &mut Vec<u8>) { let q = &self.req; q.url.put(o); (q.kind, q.idx, q.who).put(o); self.url.put(o); self.ctype.put(o); self.body.put(o); self.error.put(o); self.heads.put(o); (self.status, self.cross, self.opaque, self.part).put(o); }
    fn get(r: &mut &[u8]) -> Option<Response> { let u: String = Wire::get(r)?; let (kind, idx, who) = Wire::get(r)?; let (url, ctype, body, error, heads) = (Wire::get(r)?, Wire::get(r)?, Wire::get(r)?, Wire::get(r)?, Wire::get(r)?); let (status, cross, opaque, part) = Wire::get(r)?; Some(Response { req: Request { url: u, kind, idx, who, ..Default::default() }, url, ctype, body, error, heads, status, cross, opaque, part, ..Default::default() }) }
}

/// Cuadro de texto que pide una web: como `EditBox`, con la fuente por su nombre, tamaño, grosor y cursiva.
pub struct Field { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub text: String, pub multi: bool, pub password: bool, /** cuántas letras caben (0: las que sean), y si solo se puede mirar */ pub max: u32, pub lock: bool, /** lo que se lee mientras está vacío, y de qué color */ pub cue: (u32, String), pub fg: u32, pub bg: u32, pub font: (String, i32, u16, bool), /** lo que es para quien rellena contraseñas (`keys::role`) */ pub login: u8 }
/// Lo que el JavaScript de una extensión necesita saber de ella dentro de una web.
pub struct Guest { pub host: String, pub id: String, pub name: String, pub manifest: String, pub lang: String, pub perms: Vec<String>, pub v2: bool }
pub type Inject = (When, String, Vec<u8>);
/// Lo que dicen las listas de una página concreta: si se oculta algo, si valen las reglas generales, y qué ocultar y qué no por ser ese sitio.
#[derive(Default, Clone)] pub struct Veil { pub on: bool, pub generic: bool, pub sels: Vec<String>, pub not: Vec<String> }
/// Lo que el navegador añade a una página: estilos y guiones de las extensiones, y el bloqueador.
#[derive(Default)] pub struct Pack { pub css: Vec<u8>, pub filter: bool, pub hide: Veil, pub main: Vec<Inject>, pub exts: Vec<(Guest, Vec<Inject>)> }
/// Un documento recién llegado, para el proceso de su web.
pub struct Trip { pub url: String, pub body: Vec<u8>, pub ctype: String, pub csp: String, pub public: bool, pub posted: bool, pub hist: usize, pub sy: f32, pub pack: Pack, pub kin: Option<Kin>, /** de qué extensión es, si es una página suya; y si es su guion de fondo */ pub own: Option<(Guest, bool)> }
/// Lo que una página quiere dentro de un `<iframe>`: dirección o, si lo ha escrito ella (`srcdoc`), el documento; lo que diga su `sandbox`, su nombre, y lo que ella se prohíbe, que lo escrito por ella hereda.
#[derive(Clone, PartialEq, Default)] pub struct Inner { /** `allowfullscreen` */ pub full: bool, pub url: String, pub doc: Option<String>, pub sand: Option<String>, pub name: String, pub csp: String, /** si es del mismo sitio que la página, su documento se lo lleva ella; y las direcciones de los que ya tiene así y lo contienen, de dentro afuera */ pub home: bool, pub under: Vec<String> }
/// Dónde está ese hueco en lo que se ve de la página, qué parte asoma, y el color que tiene detrás.
#[derive(Clone, PartialEq, Default)] pub struct Spot { pub node: u32, pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub clip: (i32, i32, i32, i32), pub bg: u32, /** cuánto lo agranda o encoge la página */ pub zoom: f32 }
/// Lo que sabe de fuera una página que está dentro de otra: los números de la que la contiene y de la primera de todas, cómo la llaman, de qué sitio es quien la ha pedido, y si no se la trata como de ningún sitio.
#[derive(Clone)] pub struct Kin { pub up: u32, pub top: u32, pub name: String, pub from: String, pub opaque: bool, /** puede llenar la pantalla */ pub full: bool }

macro_rules! says { ($(#[$m:meta])* $n:ident { $($(#[$k:meta])* $v:ident($t:ty),)* }) => {
    $(#[$m])* pub enum $n { $($(#[$k])* $v($t)),* }
    impl Wire for $n {
        fn put(&self, o: &mut Vec<u8>) { #[repr(u8)] enum I { $($v),* } match self { $($n::$v(x) => { o.push(I::$v as u8); x.put(o); })* } }
        fn get(r: &mut &[u8]) -> Option<$n> { #[repr(u8)] enum I { $($v),* } let k = u8::get(r)?; $(if k == I::$v as u8 { return Some($n::$v(Wire::get(r)?)); })* None }
    }
} }
says! {
    /// De la ventana a una web. Delante de cada mensaje van la pestaña y la página a la que toca (0: a ninguna).
    In {
        /** el sitio que le ha tocado, lo que tenía guardado, las reglas generales del bloqueador y qué letras hay */ Start((String, Vec<(u8, String, String)>, Vec<u64>, String, String)),
        /** puntos por pulgada, ampliación, ancho, alto y suma de: 1 si la ventana está escondida, 2 si el sistema pide no animar, 4 si va en oscuro y 8 si se maneja con los dedos */ View((f32, f32, i32, i32, u8)),
        /** memoria compartida en la que dibujar, su tamaño, su número y desde qué fila */ Sheet((u64, i32, i32, u32, i32)), /** el color que hay detrás de una página que está dentro de otra */ Base(u32), /** esta pestaña está delante (0: ninguna de las suyas) */ Front(()), /** el último dibujo ya se ha visto */ Painted(()),
        Load(Box<Trip>), Got(Box<Response>), /** es la ventanita de una extensión: lo menos que puede medir, y lo más de ancho y de alto */ Fit((i32, i32, i32)), /** otra página de su sitio, en otro proceso, ha cambiado eso de `localStorage` */ Keep((Option<String>, Option<String>)), Stop(()), Drop(()), /** dirección, estado, de dónde viene y altura */ Moved((String, i32, String, f32)), Hop((String, bool)),
        Press((i32, i32, u8, Mods)), Click((i32, i32, u8, Mods)), Move((i32, i32)), Leave(()), Wheel((f32, Mods)), /** un dedo: qué hace (`app/hands.rs`) y, a partir del cuarto bit, cuál es; dónde, y cuánto mueve la página */ Finger((u8, i32, i32, f32, Mods)), Key((Key, Mods, u8)), ScrollTo(f32), Pick(usize), /** lo que ha escrito la persona en la propia página, y lo que ha pegado */ Typed(String), Paste(String), /** una imagen */ Pic(Vec<u8>), /** buscar en la página: qué, y cómo (`App::find_in`) */ Find((String, u8)),
        /** lo que ha elegido la persona para ese campo: con qué se lee (solo vale en este proceso), nombre, tamaño y fecha */ Files((u32, Vec<Chosen>)), /** por dónde mandar lo que se imprime (solo vale en este proceso; 0: no se imprime) y cómo son las hojas (`paper::Job`); y qué marco se imprime, si no es todo */ Paper((u64, Vec<u32>, u32)), /** los del cuadro de texto llevan el número del cuadro */ Text((u32, String, (u32, u32))), /** qué tiene seleccionado en él */ Nib((u32, (u32, u32))), Enter(u32), End(u32), /** usuario y contraseña que ha elegido la persona para donde está escribiendo */ Fill((String, String)), Log(()),
        /** a qué máquina de la página, el aviso y sus datos */ Tell((u32, String, Vec<String>, Vec<f64>)), Exec((Guest, u32, u32, Vec<(String, Vec<u8>)>)), Css((bool, Vec<u8>)), /** extensiones que se han apagado */ Unplug(Vec<String>),
        /** mensaje de otra página: su número, el marco en el que está si es de los de esta, de qué sitio es, y qué dice */ Mail((u32, u32, String, String)), /** ha cargado lo de ese marco */ Loaded(u32), /** el documento de ese marco, que es del mismo sitio que la página; nada: ahora lleva uno que no puede ver */ Guest((u32, Option<Box<Trip>>)), /** ya llena la pantalla (con ese marco, si es uno), o ya no */ Full((u32, bool)), /** ya tiene el ratón cogido, o ya no; y cuánto se ha movido */ Tied(bool), Shove((i32, i32)), /** qué ha pasado con un aviso suyo (`app/bell.rs`) */ Noted((u32, String)), /** lo que le ha sobrado a un marco de una vuelta de rueda */ Spill((f32, Mods)),
        /** respuesta a lo último que ha preguntado */ Is(Option<Vec<u8>>), /** de un reproductor: tanda y cuántas muestras han sonado */ Heard((u32, u32, u64)),
    }
}
says! {
    /// De una web a la ventana.
    Out {
        /** ya se ve: su título */ Commit(String), /** título, si aún carga, y cuántas cosas se han bloqueado */ State((String, bool, usize)), /** ha soltado la página por llevar mucho detrás */ Nap(String), /** el icono de su web, punto a punto (`app/bar.rs`) */ Icon(Vec<u8>),
        /** dirección, formulario y si va al historial */ Nav((String, Vec<u8>, bool)), /** en otra pestaña, y si delante */ Open((String, bool)), /** la persona ha pulsado un campo de archivos: cuál, qué admite y si pueden ser varios */ Files((u32, String, bool)), /** quiere imprimir su página, o solo lo que hay en ese marco: la ventana se lo recuerda luego */ Print(u32), /** guardar en el equipo, con ese nombre, una dirección suya o unos datos que ha hecho (su tipo y lo que son) */ Save((String, String, Option<(String, Vec<u8>)>)), Travel(i32), /** dirección, estado, si cambia la entrada que hay, y altura */ Push((String, i32, bool, f32)), Hop((String, bool, f32)),
        Fetch(Box<Request>), /** a algo que pidió y sigue abierto: quién lo pidió y su número, qué se le dice y con qué */ Say((u32, u32, u8, Vec<u8>)), /** guarda (o borra, sin valor; o lo borra todo, sin nombre) en `localStorage` o `sessionStorage` */ Keep((u8, Option<String>, Option<String>)), /** cookie que pone un script, y desde qué dirección */ Bake((String, String)),
        /** ha dibujado en la memoria de ese número, y entre qué filas */ Frame((u32, i32, i32)), Scroll((i32, i32, f32)), Shape(Cursor), /** número del cuadro y el cuadro */ Edit((u32, Option<Box<Field>>)), Place((i32, i32)), /** dónde está el cursor de escribir en la propia página: x, y y alto */ Caret(Option<(i32, i32, i32)>), /** lo que había escrito, lo que pone ella y qué deja seleccionado */ Retype((String, String, (u32, u32))), Menu((Vec<Item>, i32, i32)), /** botón derecho: enlace e imagen que hay debajo, y si se puede escribir, y el texto seleccionado */ Right((Option<String>, Option<String>, bool, String)), /** quiere llenar la pantalla, o dejarla */ Full(bool), /** quiere coger el ratón, o lo suelta */ Tie(bool), /** pide permiso para avisar, avisa o quita un aviso: qué, su número, título, texto y asunto */ Note((u8, u32, String, String, String)), /** al portapapeles */ Copy(String), /** la persona acaba de entrar: con qué usuario y qué contraseña */ Login((String, String)), /** cuántas veces sale lo que se busca, y cuál se está viendo */ Found((u32, u32)),
        /** una extensión pide algo: qué máquina, número, qué y con qué */ Ext((u32, u32, String, Vec<String>)), Done((u32, u32, String, String)), Log(Vec<String>), /** cómo está el JavaScript de una página de extensión: 0 arrancando, 1 esperando algo de la red, 2 sin nada pendiente, 3 parado */ Rest(u8), /** lo que quiere medir la ventanita */ Fit((i32, i32)),
        /** lo que quiere en un marco, o que ya no está; y dónde están todos, en el orden en que se pintan */ Inner((u32, Option<Box<Inner>>)), Spots(Vec<Spot>), /** lo que ha pasado en ese punto (0 ratón, 1 pulsar, 2 soltar, 3 rueda, 4 un dedo) es cosa de ese marco */ Into((u32, u8, i32, i32)), /** rueda que no le ha servido */ Spare((f32, Mods)),
        /** mensaje para otra página: su número o, si es de las que tiene dentro, su marco; para qué sitio, y qué dice */ Mail((u32, u32, String, String)), /** ya ha leído tanto de lo que le han mandado */ Mailed(usize), /** llevar a otra dirección a otra página, o a uno de sus marcos */ Steer((u32, u32, String, Vec<u8>)),
        /** Preguntas: la web espera la respuesta. ¿Qué está bloqueado?, con el filtro puesto o no; sus cookies; un archivo de una extensión; y el proceso de la tarjeta gráfica */ Card(()), /** ¿puede mandar avisos? */ May(()), /** avisar o preguntar a la persona (ver `app/talk.rs`) */ Word((u8, String, String)), Blocked((bool, Vec<(String, Kind)>)), Cookie(String), File((String, String)),
        /** sonido de un reproductor: tanda, muestras por segundo y las muestras; que calle; y su volumen */ Sound((u32, u32, u32, Vec<u8>)), Hush(u32), Level((u32, f32)),
    }
}

/// Una imagen de las que hay en la tarjeta: cuál, y qué cara, nivel y capa. El 0 es ninguna.
#[derive(Clone, Copy, PartialEq, Default, Debug)] pub struct Seat { pub id: u32, pub face: u8, pub level: u8, pub layer: u32 }
/// Dónde se dibuja: los colores, la profundidad y la plantilla, y cuánto mide.
#[derive(Clone, PartialEq, Default)] pub struct Onto { pub col: [Seat; 4], pub dep: Seat, pub st: Seat, pub w: u32, pub h: u32 }
/// Una textura puesta en su sitio, y cómo mirarla (como en `texel::Unit`). `plane`: solo esa capa, contando desde 1.
#[derive(Clone, PartialEq, Default)] pub struct Spy { pub unit: u8, pub dim: u8, pub id: u32, pub base: u8, pub top: u8, pub plane: u32, pub mag: bool, pub min: u8, pub wrap: [u8; 3], pub cmp: u32, pub lod: [f32; 2] }
/// De dónde sale un dato de los vértices. Sin memoria (0), vale siempre lo mismo.
#[derive(Clone, PartialEq, Default)] pub struct Feed { pub loc: u8, pub buf: u32, pub ty: u32, pub n: u8, pub norm: bool, pub int: bool, pub stride: u32, pub off: u32, pub div: u32, pub fixed: [u32; 4] }
parts! { Seat { id face level layer } Onto { col dep st w h } Spy { unit dim id base top plane mag min wrap cmp lod } Feed { loc buf ty n norm int stride off div fixed } Sten { func re mask ops wm } Pipe3 { depth dmask dfunc scissor box_ blend eq fac color mask stencil st offset off cull side cw drop cover shown } }
says! {
    /// De una web a su proceso de la tarjeta (`card.rs`). Los números de cada cosa los pone la web.
    Do {
        /** memoria: si es de índices, cuánto mide y con qué empieza */ Buf((u32, bool, u32, Vec<u8>)), Sub((u32, u32, Vec<u8>)), /** un nivel de una textura: clase, cara y nivel; formato, cuántos niveles tendrá (0: no se sabe; 128 más: con los bordes suavizados) y si hay que dejarlo a cero; medidas */ Tex((u32, [u8; 3], (u32, u8, bool), [u32; 3])),
        /** cara y nivel, dónde, cuánto y los puntos */ Put((u32, [u8; 2], [u32; 3], [u32; 3], Vec<u8>)), Mips((u32, u8)), /** ya no hacen falta */ Gone(Vec<(u8, u32)>), /** un programa: sus dos textos, dónde quiere cada dato, qué hay que guardar de los vértices, y cómo se ha leído cada texto */ Prog((u32, String, String, Vec<(String, u32)>, (Vec<String>, bool, [u32; 2]))), Uni((u32, u32, Vec<u32>)),
        Pipe(Pipe3), Onto(Onto), View(([i32; 4], [f32; 2])), Spy(Vec<Spy>), Feed(Vec<Feed>), /** programa, forma, índices (memoria, tipo y desde dónde), y desde cuál, cuántos y cuántas veces */ Draw((u32, u8, (u32, u32, u32), (u32, u32, u32))),
        /** calcula los vértices y guarda lo que pida el programa: desde cuál, cuántos y cuántas veces; y en qué memorias, desde dónde */ Save((u32, (u32, u32, u32), [(u32, u32); 4])),
        Wipe((Seat, [f32; 4])), WipeDeep((Seat, Option<f32>, Option<u8>)), /** de dónde (izquierda, abajo, ancho y alto) y a dónde */ Copy((Seat, [u32; 4], Seat, [u32; 2])),
        /** Preguntas: trozo de una memoria, trozo de una imagen, y lo dibujado, para enseñarlo */ Take((u32, u32, u32)), Read((Seat, [u32; 4])), Shot((Seat, u32, u32)),
    }
}

/// Lo más que puede ocupar un mensaje: una descarga entera y lo que la acompaña.
pub const MAX: usize = crate::net::BODY_MAX * 2; /** y hacia la web, que es de donde vienen las grandes */ pub const HUGE: usize = crate::net::BIG_MAX + (16 << 20);
pub type Pipe = (Box<dyn Read + Send>, Box<dyn Write + Send>);
pub type Note<T> = (u32, u32, T);
/// Un archivo que ha elegido la persona: con qué se lee, nombre, tamaño y fecha.
pub type Chosen = (u64, String, u64, u64);
/// Lo más que puede mandar una página de una vez; lo que va a trozos no tiene tope.
// límite: viaja entero por la memoria; si hiciera falta mandar más de golpe, que la red lo lea del archivo
pub const FIT: usize = 60 << 20;
pub fn pack(tab: u32, gen_: u32, m: &impl Wire) -> Vec<u8> { let mut o = vec![0; 4]; tab.put(&mut o); gen_.put(&mut o); m.put(&mut o); let n = o.len() as u32 - 4; o[..4].copy_from_slice(&n.to_le_bytes()); o }
/// Un mensaje entero, o nada: se ha cerrado, o no se entiende, que es lo mismo.
pub fn unpack<T: Wire>(r: &mut dyn Read, max: usize) -> Option<Note<T>> {
    let mut n = [0; 4]; r.read_exact(&mut n).ok()?; let n = u32::from_le_bytes(n) as usize; if n > max { return None; } let mut b = vec![]; Read::take(r, n as u64).read_to_end(&mut b).ok()?; if b.len() < n { return None; }
    let mut s = &b[..]; let m = (Wire::get(&mut s)?, Wire::get(&mut s)?, Wire::get(&mut s)?); s.is_empty().then_some(m)
}
fn thread(f: impl FnOnce() + Send + 'static) -> bool { std::thread::Builder::new().stack_size(256 << 10).spawn(f).is_ok() }
/// Lo que llega de todas las webs, con el número de cada una; sin mensaje, esa ha terminado.
pub type Inbox = (u32, Option<Note<Out>>);
/// Atiende a una web.
pub fn attend(id: u32, p: Pipe, tx: SyncSender<Inbox>) -> Option<Sender<Vec<u8>>> {
    let out = hear(p, MAX, move |m| { match m { Some((.., m @ (Out::Sound(_) | Out::Hush(_) | Out::Level(_)))) => { sound::say(Say::Word(id, m)); return true; } None => sound::say(Say::Gone(id)), _ => {} } let ok = tx.send((id, m)).is_ok(); if ok { plat::wake(); } ok })?; sound::say(Say::Born(id, out.clone())); Some(out)
}
/// Escucha a otro proceso: cada cosa que dice va a `f`, y nada cuando termina. Devuelve por dónde mandarle cosas: se dejan ahí y no se espera. Si él manda más de lo que se atiende, quien espera es él.
pub fn hear<T: Wire>((mut r, mut w): Pipe, max: usize, mut f: impl FnMut(Option<Note<T>>) -> bool + Send + 'static) -> Option<Sender<Vec<u8>>> {
    let (out, rx) = channel::<Vec<u8>>(); let ok = thread(move || while let Ok(b) = rx.recv() { if w.write_all(&b).and_then(|_| w.flush()).is_err() { return; } });
    (ok && thread(move || loop { let m = unpack(&mut *r, max); let end = m.is_none(); if !f(m) || end { return; } })).then_some(out)
}

/// Por donde una web habla con la ventana. También lo usan los hilos del sonido, que no pueden esperar a que la página esté libre.
#[derive(Clone)] pub struct Way(Arc<Mutex<Box<dyn Write + Send>>>);
impl Way { fn put(&self, b: &[u8]) -> bool { let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner()); w.write_all(b).and_then(|_| w.flush()).is_ok() } pub fn say(&self, m: Out) { self.put(&pack(0, 0, &m)); } }
pub fn way() -> Option<Way> { link().map(|l| l.w.clone()) }
/// El extremo de la web: es del hilo que la lleva.
pub struct Link { w: Way, rx: Receiver<Option<Note<In>>>, late: RefCell<VecDeque<Note<In>>>, pub shut: Cell<bool>, /** últimas cookies preguntadas: dirección, cuáles y cuándo */ jar: RefCell<Option<(String, String, Instant)>> }
thread_local! { static LINK: RefCell<Option<Rc<Link>>> = const { RefCell::new(None) }; }
/// Si este hilo lleva una web en su propio proceso, cómo hablar con la ventana.
pub fn link() -> Option<Rc<Link>> { LINK.with_borrow(|l| l.clone()) }
pub fn join((mut r, w): Pipe) -> Rc<Link> {
    let (tx, rx) = channel(); thread(move || loop { let m = unpack(&mut *r, HUGE); if let Some((_, _, In::Heard((no, turn, n)))) = m { sound::note(no, turn, n); continue; } let end = m.is_none(); if tx.send(m).is_err() || end { return; } });
    let l = Rc::new(Link { w: Way(Arc::new(Mutex::new(w))), rx, late: RefCell::default(), shut: Cell::new(false), jar: RefCell::default() }); LINK.set(Some(l.clone())); l
}
impl Link {
    pub fn send(&self, tab: u32, gen_: u32, m: Out) { if !self.w.put(&pack(tab, gen_, &m)) { self.shut.set(true); } }
    fn wait(&self, d: Option<Duration>) -> Option<Note<In>> {
        let m = match d { None => self.rx.recv().ok(), Some(d) => match self.rx.recv_timeout(d) { Err(RecvTimeoutError::Timeout) => return None, m => m.ok() } }.flatten(); if m.is_none() { self.shut.set(true); } if matches!(m, Some((_, _, In::Got(_)))) { self.jar.take(); } m
    }
    /// Lo siguiente que dice la ventana, esperando como mucho `d` (nada: lo que haga falta).
    pub fn next(&self, d: Option<Duration>) -> Option<Note<In>> { let m = self.late.borrow_mut().pop_front(); m.or_else(|| self.wait(d)) }
    /// Pregunta y espera. Lo que llegue entre medias se queda para después.
    pub fn ask(&self, m: Out) -> Option<Vec<u8>> { self.ask_of(0, 0, m) }
    pub fn ask_of(&self, tab: u32, gen_: u32, m: Out) -> Option<Vec<u8>> { self.send(tab, gen_, m); loop { match self.wait(None)? { (_, _, In::Is(r)) => return r, m => self.late.borrow_mut().push_back(m) } } }
    /// Pide un archivo y lo espera aquí mismo, sin soltar el turno. Lo demás que llegue se queda para después.
    pub fn pull(&self, q: Request) -> Option<Response> { let k = (q.tab, q.page_gen, q.idx, q.who); self.send(q.tab, q.page_gen, Out::Fetch(Box::new(q))); loop { match self.wait(None)? { (t, g, In::Got(r)) if (t, g, r.req.idx, r.req.who) == k => { if !matches!(r.part, 1 | 2) { return Some(*r); } } m => self.late.borrow_mut().push_back(m) } } }
    /// Las cookies que un script puede ver. Hay páginas que las leen cientos de veces seguidas: valen un momento, o hasta que cambie algo.
    pub fn cookies(&self, url: &str) -> String { if let Some((u, s, t)) = &*self.jar.borrow() { if u == url && t.elapsed() < Duration::from_millis(50) { return s.clone(); } } let s = self.ask(Out::Cookie(url.into())).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default(); self.jar.replace(Some((url.into(), s.clone(), Instant::now()))); s }
    pub fn bake(&self, url: &str, s: &str) { self.jar.take(); self.send(0, 0, Out::Bake((url.into(), s.into()))); }
}
/// Apunta en la ventana un cambio de lo que guarda un sitio.
pub fn keep(area: usize, key: Option<&str>, val: Option<&str>) { if let Some(l) = link() { l.send(0, 0, Out::Keep((area as u8, key.map(Into::into), val.map(Into::into)))); } }
