//! Los atributos de las interfaces de la web viven en el prototipo de su clase, como mandan las normas, y el valor de cada objeto está en una propiedad suya que las páginas no ven.
//! Los `on…` de nodos y ventanas salen también de lo escrito en el HTML, y los de la ventana puestos en `<body>` son de ella.
use super::dom::{self, dr, pg, text};
use super::heap::*;
use super::obj::Desc;
use super::web::yard;
use super::{A, Vm};
use crate::html::DOC;
use crate::util::*;
use crate::is;
use std::{collections::HashMap, sync::LazyLock};

/// Lo de cada clase de `pagina.js`, con la forma que dice `attrs`.
const TABLE: &str = "Event type target srcElement currentTarget eventPhase bubbles cancelable composed defaultPrevented timeStamp NONE:0 CAPTURING_PHASE:1 AT_TARGET:2 BUBBLING_PHASE:3|\
    KeyboardEvent DOM_KEY_LOCATION_STANDARD:0 DOM_KEY_LOCATION_LEFT:1 DOM_KEY_LOCATION_RIGHT:2 DOM_KEY_LOCATION_NUMPAD:3|\
    WheelEvent DOM_DELTA_PIXEL:0 DOM_DELTA_LINE:1 DOM_DELTA_PAGE:2|\
    Touch identifier target screenX screenY clientX clientY pageX pageY radiusX radiusY rotationAngle force altitudeAngle azimuthAngle touchType|\
    DOMException name message code INDEX_SIZE_ERR:1 DOMSTRING_SIZE_ERR:2 HIERARCHY_REQUEST_ERR:3 WRONG_DOCUMENT_ERR:4 INVALID_CHARACTER_ERR:5 NO_DATA_ALLOWED_ERR:6 NO_MODIFICATION_ALLOWED_ERR:7 NOT_FOUND_ERR:8 NOT_SUPPORTED_ERR:9 INUSE_ATTRIBUTE_ERR:10 INVALID_STATE_ERR:11 SYNTAX_ERR:12 INVALID_MODIFICATION_ERR:13 NAMESPACE_ERR:14 INVALID_ACCESS_ERR:15 VALIDATION_ERR:16 TYPE_MISMATCH_ERR:17 SECURITY_ERR:18 NETWORK_ERR:19 ABORT_ERR:20 URL_MISMATCH_ERR:21 QUOTA_EXCEEDED_ERR:22 TIMEOUT_ERR:23 INVALID_NODE_TYPE_ERR:24 DATA_CLONE_ERR:25|\
    AbortController signal|\
    AbortSignal aborted reason onabort|\
    Blob type|\
    File name lastModified webkitRelativePath|\
    FileList length|\
    FileReader readyState result error onloadstart onprogress onload onabort onerror onloadend EMPTY:0 LOADING:1 DONE:2|\
    XMLHttpRequestEventTarget onloadstart onprogress onabort onerror onload ontimeout onloadend|\
    XMLHttpRequest onreadystatechange readyState =timeout:n =withCredentials:b upload responseURL status statusText =responseType responseXML UNSENT:0 OPENED:1 HEADERS_RECEIVED:2 LOADING:3 DONE:4|\
    WebSocket url readyState bufferedAmount onopen onerror onclose extensions protocol onmessage =binaryType CONNECTING:0 OPEN:1 CLOSING:2 CLOSED:3|\
    EventSource url withCredentials readyState onopen onmessage onerror CONNECTING:0 OPEN:1 CLOSED:2|\
    TransformStream readable writable|\
    TextDecoderStream readable writable encoding fatal ignoreBOM|\
    TextEncoderStream readable writable encoding|\
    CompressionStream readable writable|\
    DecompressionStream readable writable|\
    MessageChannel port1 port2|\
    MessagePort onmessage onmessageerror onclose|\
    BroadcastChannel name onmessage onmessageerror|\
    Notification onclick onshow onerror onclose title dir lang body tag icon badge silent renotify requireInteraction data|\
    Worker onerror onmessage onmessageerror|\
    IntersectionObserver root rootMargin thresholds|\
    IntersectionObserverEntry time rootBounds boundingClientRect intersectionRect isIntersecting intersectionRatio target|\
    ResizeObserverEntry target contentRect borderBoxSize contentBoxSize devicePixelContentBoxSize|\
    ResizeObserverSize inlineSize blockSize|\
    DOMRectReadOnly x y width height|\
    DOMRect =x:n =y:n =width:n =height:n|\
    DOMPointReadOnly x y z w|\
    DOMPoint =x:n =y:n =z:n =w:n|\
    DOMQuad p1 p2 p3 p4|\
    CaretPosition offsetNode offset|\
    \
    PerformanceEntry name entryType startTime duration|\
    PerformanceMark detail|\
    PerformanceMeasure detail|\
    PerformanceResourceTiming initiatorType deliveryType nextHopProtocol workerStart redirectStart redirectEnd fetchStart domainLookupStart domainLookupEnd connectStart connectEnd secureConnectionStart requestStart finalResponseHeadersStart firstInterimResponseStart responseStart responseEnd transferSize encodedBodySize decodedBodySize responseStatus renderBlockingStatus contentType contentEncoding serverTiming|\
    PerformanceNavigationTiming unloadEventStart unloadEventEnd domInteractive domContentLoadedEventStart domContentLoadedEventEnd domComplete loadEventStart loadEventEnd type redirectCount criticalCHRestart notRestoredReasons activationStart|\
    PerformanceTiming navigationStart unloadEventStart unloadEventEnd redirectStart redirectEnd fetchStart domainLookupStart domainLookupEnd connectStart connectEnd secureConnectionStart requestStart responseStart responseEnd domLoading|\
    PerformanceNavigation type redirectCount TYPE_NAVIGATE:0 TYPE_RELOAD:1 TYPE_BACK_FORWARD:2 TYPE_RESERVED:255|\
    Performance onresourcetimingbufferfull|\
    MediaQueryList media matches onchange|\
    MediaError code message MEDIA_ERR_ABORTED:1 MEDIA_ERR_NETWORK:2 MEDIA_ERR_DECODE:3 MEDIA_ERR_SRC_NOT_SUPPORTED:4|\
    SourceBuffer =mode =appendWindowStart:n =appendWindowEnd:n onupdatestart onupdate onupdateend onerror onabort|\
    SourceBufferList onaddsourcebuffer onremovesourcebuffer|\
    MediaSource onsourceopen onsourceended onsourceclose|\
    DataTransferItemList length|\
    KeyframeEffect =target =pseudoElement =composite|\
    Animation =id:s =effect =timeline replaceState pending onfinish oncancel onremove|\
    AudioParam =automationRate defaultValue minValue maxValue|\
    AudioBuffer sampleRate length duration numberOfChannels|\
    AudioNode context numberOfInputs numberOfOutputs =channelCount:n =channelCountMode =channelInterpretation|\
    AudioScheduledSourceNode onended|\
    AudioListener positionX positionY positionZ forwardX forwardY forwardZ upX upY upZ|\
    BaseAudioContext destination sampleRate listener onstatechange|\
    AudioContext baseLatency outputLatency|\
    OfflineAudioContext length oncomplete|\
    AudioBufferSourceNode playbackRate detune|\
    OscillatorNode frequency detune|\
    BiquadFilterNode frequency detune Q gain|\
    ConstantSourceNode offset|\
    GainNode gain|\
    StereoPannerNode pan|\
    DelayNode delayTime|\
    DynamicsCompressorNode threshold knee ratio attack release|\
    PannerNode positionX positionY positionZ orientationX orientationY orientationZ|\
    AudioDestinationNode maxChannelCount|\
    ScriptProcessorNode onaudioprocess bufferSize|\
    MediaElementAudioSourceNode mediaElement|\
    MediaStreamAudioSourceNode mediaStream|\
    MediaStreamAudioDestinationNode stream|\
    IDBKeyRange lower upper lowerOpen upperOpen|\
    IDBRequest onsuccess onerror|\
    IDBOpenDBRequest onblocked onupgradeneeded|\
    IDBTransaction onabort oncomplete onerror|\
    IDBDatabase onabort onclose onerror onversionchange|\
    ScreenOrientation onchange|\
    VisualViewport onresize onscroll onscrollend|\
    PermissionStatus name state onchange|\
    MediaDevices ondevicechange|\
    GeolocationPositionError code message PERMISSION_DENIED:1 POSITION_UNAVAILABLE:2 TIMEOUT:3|\
    FontFaceSet onloading onloadingdone onloadingerror|\
    CSSRule STYLE_RULE:1 CHARSET_RULE:2 IMPORT_RULE:3 MEDIA_RULE:4 FONT_FACE_RULE:5 PAGE_RULE:6 KEYFRAMES_RULE:7 KEYFRAME_RULE:8 MARGIN_RULE:9 NAMESPACE_RULE:10 COUNTER_STYLE_RULE:11 SUPPORTS_RULE:12 FONT_FEATURE_VALUES_RULE:14";


/// Los que tiene cualquier elemento o documento, y los que solo son de la ventana.
const EVENTS: &str = "abort animationcancel animationend animationiteration animationstart auxclick beforeinput beforematch beforetoggle blur cancel canplay canplaythrough change click close command contextlost contextmenu contextrestored copy cuechange cut dblclick drag dragend dragenter dragleave dragover dragstart drop durationchange emptied ended error focus focusin focusout formdata gotpointercapture input invalid keydown keypress keyup load loadeddata loadedmetadata loadstart lostpointercapture mousedown mouseenter mouseleave mousemove mouseout mouseover mouseup paste pause play playing pointercancel pointerdown pointerenter pointerleave pointermove pointerout pointerover pointerrawupdate pointerup progress ratechange reset resize scroll scrollend securitypolicyviolation seeked seeking select selectionchange selectstart slotchange stalled submit suspend timeupdate toggle touchcancel touchend touchmove touchstart transitioncancel transitionend transitionrun transitionstart volumechange waiting webkitanimationend webkitanimationiteration webkitanimationstart webkittransitionend wheel";
const WINDOW: &str = "afterprint beforeprint beforeunload hashchange languagechange message messageerror offline online pagehide pagereveal pageshow pageswap popstate rejectionhandled storage unhandledrejection unload";
const DOCUMENT: &str = "readystatechange visibilitychange fullscreenchange fullscreenerror pointerlockchange pointerlockerror";
/// ¿Es de la ventana aunque se ponga en `<body>`?
fn above(ty: &str) -> bool { matches!(ty, "blur" | "error" | "focus" | "load" | "resize" | "scroll") || WINDOW.split(' ').any(|w| w == ty) }

const NOT: &str = "Illegal invocation";
/// La clave invisible de un nombre.
pub fn veil(vm: &mut Vm, name: &str) -> K { let k = vm.h.atom(name); if let Some(&v) = vm.d.veils.get(&k.0) { return v; } let s = vm.h.kstr(k); let v = vm.h.symbol(s, 2); vm.d.veils.insert(k.0, v); v }
fn look(vm: &Vm, o: O, k: K) -> Option<V> { let (i, _) = vm.h.own(o, k)?; Some(vm.h.o(o).slots.at(i)) }
fn mine(vm: &Vm, this: V) -> Option<(O, V)> { let V::Obj(o) = this else { return None }; Some((o, look(vm, o, vm.magic)?)) }
fn read(vm: &mut Vm, this: V, _: A) -> R { match mine(vm, this) { Some((_, v)) => Ok(v), None => vm.te(NOT) } }
/// Para escribir: lo que llega, ya con la forma que pide el atributo.
fn write(vm: &mut Vm, this: V, a: A, f: fn(&mut Vm, V) -> R) -> R { let (k, v) = (vm.magic, vm.a(a, 0)); let o = match (mine(vm, this), this) { (Some((o, _)), _) => o, (None, V::Obj(o)) if vm.inside() => o, _ => return vm.te(NOT) }; let v = f(vm, v)?; vm.h.put(o, k, v, WC); Ok(V::Undef) }
fn hearer(v: V) -> V { if let V::Obj(_) = v { v } else { V::Null } }

/// Pone en el prototipo un par de funciones, leer y escribir, con ese nombre.
fn pair(vm: &mut Vm, name: &str, get: Nf, set: Option<Nf>) -> O {
    let v = veil(vm, name); let g = vm.func(&format!("get {name}"), 0, get, false, v); let s = set.map_or(V::Undef, |s| V::Obj(vm.func(&format!("set {name}"), 1, s, false, v))); vm.h.alloc(accessor(V::Obj(g), s), None)
}
/// `attrs(Clase, "nombre =nombre:tipo onaviso CONSTANTE:valor *argumentos")`. Lo que lleva `=` se puede escribir; tipos: s texto, n número, b sí o no.
pub fn attrs(vm: &mut Vm, _: V, a: A) -> R {
    let l = text(vm, a, 1)?; let c = vm.a(a, 0); put(vm, c, &l)
}
/// Lo mismo con lo que dice la tabla de la clase de ese nombre, si dice algo.
pub fn dress(vm: &mut Vm, _: V, a: A) -> R { static BY: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| TABLE.split('|').filter_map(|l| l.split_once(' ')).collect()); let n = text(vm, a, 1)?; let c = vm.a(a, 0); match BY.get(n.as_str()) { Some(l) => put(vm, c, l), None => Ok(V::Undef) } }
fn put(vm: &mut Vm, c: V, l: &str) -> R {
    let V::Obj(c) = c else { return Ok(V::Undef) }; let p = vm.geto(c, k::prototype)?.obj().unwrap_or(c);
    for w in l.split(' ').filter(|w| !w.is_empty()) {
        if let Some(n) = w.strip_prefix('*') { let n = V::Num(n.parse().unwrap_or(0.)); vm.define(c, k::length, Desc::data(n, CF))?; continue; }
        let (w, rw) = w.strip_prefix('=').map_or((w, false), |w| (w, true)); let (name, ty) = w.split_once(':').unwrap_or((w, "")); let k = vm.h.atom(name);
        if let Ok(n) = ty.parse::<f64>() { for o in [c, p] { vm.h.put(o, k, V::Num(n), E); } continue; }
        let set: Option<Nf> = if name.starts_with("on") { Some(|vm, t, a| write(vm, t, a, |_, v| Ok(hearer(v)))) } else if !rw { None } else { Some(match ty { "s" => |vm, t, a| write(vm, t, a, |vm, v| vm.to_str(v).map(V::Str)), "n" => |vm, t, a| write(vm, t, a, |vm, v| vm.to_num(v).map(V::Num)), "b" => |vm, t, a| write(vm, t, a, |vm, v| Ok(V::Bool(vm.truthy(v)))), _ => |vm, t, a| write(vm, t, a, |_, v| Ok(v)) }) };
        let x = pair(vm, name, read, set); vm.h.put(p, k, V::Obj(x), ACC | CF | E);
    } Ok(V::Undef)
}

/// De quién es un aviso puesto en `this`. `None`: no es sitio para ponerlo.
fn seat(vm: &mut Vm, this: V, ty: &str) -> R<Option<O>> {
    let o = match this { V::Undef | V::Null => return Ok(Some(vm.gl)), V::Obj(o) => o, _ => return Ok(None) }; let Kind::Node(n) = *vm.h.k(o) else { return Ok(vm.room_at(this).map(|_| o)) }; let d = &dr!(vm); let t = d.n[n].tag;
    if is!(t, "body" | "frameset") && above(ty) { return Ok(yard(vm, n)?.map(|r| vm.gl_of(r))); } Ok((t != 0).then_some(o))
}
fn told(vm: &Vm) -> String { vm.h.ktext(vm.magic)[2..].into() }
/// Estos no se quejan si se piden a quien no los tiene.
fn meek(vm: &mut Vm, ty: &str) -> R { if matches!(ty, "mouseenter" | "mouseleave" | "readystatechange") { Ok(V::Undef) } else { vm.te(NOT) } }
fn on_get(vm: &mut Vm, this: V, _: A) -> R { let (k, ty) = (vm.magic, told(vm)); if let V::Obj(o) = this && let Some(v) = look(vm, o, k) { return Ok(v); } match seat(vm, this, &ty)? { Some(o) => held(vm, o, k, &ty), None if matches!(this, V::Obj(o) if matches!(vm.h.k(o), Kind::Node(_))) => Ok(V::Null), None => meek(vm, &ty) } }
fn on_set(vm: &mut Vm, this: V, a: A) -> R {
    let (k, ty, v) = (vm.magic, told(vm), hearer(vm.a(a, 0))); let Some(o) = seat(vm, this, &ty)? else { return if matches!(this, V::Obj(o) if matches!(vm.h.k(o), Kind::Node(_))) { Ok(V::Undef) } else { meek(vm, &ty) } };
    let had = held(vm, o, k, &ty)? != V::Null; vm.h.put(o, k, v, WC); if v != V::Null && !had { let s = vm.new_str(&ty); vm.d.out.types.insert(ty); let h = vm.d.hooks; vm.method(h, "onto", &[V::Obj(o), s])?; } Ok(V::Undef)
}
/// La función que atiende un aviso: la que se le ha puesto o la que dice el HTML.
fn held(vm: &mut Vm, o: O, k: K, ty: &str) -> R {
    if let Some(v) = look(vm, o, k) { return Ok(v); } if vm.d.ext.is_some() || vm.d.job.is_some() { return Ok(V::Null); }   // los `onclick` del HTML son de la página, y en las páginas de extensiones no valen
    let n = match *vm.h.k(o) { Kind::Node(n) => n, _ => { if !above(ty) { return Ok(V::Null); } let Some(r) = vm.room_at(V::Obj(o)) else { return Ok(V::Null) }; let d = if r == vm.room { vm.d.doc } else if r == 0 { DOC } else { vm.rooms[r as usize].doc }; dom::body_of(&dr!(vm), d) } }; if n == NONE { return Ok(V::Null); }
    let name = format!("on{ty}"); let p = pg!(vm); if p.dom.n[n].tag == 0 || p.dom.mute(n) { return Ok(V::Null); } let Some(s) = p.dom.attr_opt(n, atom(name.as_bytes())) else { return Ok(V::Null) };
    let doc = p.dom.doc_of(n); if !p.csp_of(doc).inline("handler", "", s) { vm.say(format!("`{name}` bloqueado: la propia web prohíbe el código metido en la página (CSP).")); return Ok(V::Null); } let (s, url) = (s.text(), p.url_of(doc).to_string()); let Some(room) = yard(vm, n)? else { return Ok(V::Null) };
    let args = if ty == "error" && !matches!(vm.h.k(o), Kind::Node(_)) { "event, source, lineno, colno, error" } else { "event" }; let was = vm.go_room(room); let src = format!("(function () {{ with (document) with (this) return function {name}({args}) {{\n{s}\n}} }})");
    let f = (|| { let f = vm.compile_script(src.into_bytes(), &url, 1, true)?; vm.root(f); let f = vm.call(f, V::Undef, &[])?; vm.root(f); vm.call(f, V::Obj(o), &[]) })(); vm.go_room(was); let f = match f { Ok(f) => f, Err(e) => { vm.uncaught(e); V::Null } }; vm.h.put(o, k, f, WC); Ok(f)
}
/// Lo que hay que llamar cuando a `c` le llega un aviso, si no es de los que escuchan.
pub fn handler(vm: &mut Vm, _: V, a: A) -> R {
    let c = vm.a(a, 0); let V::Obj(o) = c else { return Ok(V::Undef) }; let ty = text(vm, a, 1)?; let node = match *vm.h.k(o) { Kind::Node(n) => Some(n), _ => None };
    let f = if node.is_some() || vm.room_at(c).is_some() { if let Some(n) = node && above(&ty) && is!(dr!(vm).n[n].tag, "body" | "frameset") { return Ok(V::Undef); } let k = vm.h.atom(&format!("on{ty}")); let Some(&k) = vm.d.veils.get(&k.0) else { return Ok(V::Undef) }; held(vm, o, k, &ty)? } else { let k = vm.h.atom(&format!("on{ty}")); vm.geto(o, k)? }; Ok(if vm.callable(f) { f } else { V::Undef })
}
/// Ha cambiado `onclick` o parecido en el HTML: lo que hubiera deja de valer.
pub fn rewrote(vm: &mut Vm, o: O, name: &str) { let ty = &name[2..]; let o = match *vm.h.k(o) { Kind::Node(n) if above(ty) && is!(dr!(vm).n[n].tag, "body" | "frameset") => match vm.room_of(dr!(vm).doc_of(n)) { Some(r) => vm.gl_of(r), None => return }, _ => o }; let k = vm.h.atom(name); if let Some(&k) = vm.d.veils.get(&k.0) && let Some((i, _)) = vm.h.own(o, k) { vm.h.remove(o, i); } }
impl Vm {
    /// Pone los `on…` de todos: elementos, documento, ventana y `<body>`.
    pub(super) fn handlers(&mut self, all: &[O], doc: O, el: O, bodies: &[O]) {
        let gl = self.gl; let mut put = |l: &str, to: &[O]| for e in l.split(' ') { let n = format!("on{e}"); let x = pair(self, &n, on_get, Some(on_set)); let k = self.h.atom(&n); for &o in to { self.h.put(o, k, V::Obj(x), ACC | CF | E); } };
        let l: Vec<O> = all.iter().copied().chain([doc, gl]).collect(); put(EVENTS, &l); put(WINDOW, &[&[gl], bodies].concat()); put(DOCUMENT, &[doc]); put("fullscreenchange fullscreenerror", &[el]); if crate::app::hands::touch() { put("touchstart touchmove touchend touchcancel", &l); }
    }
}
