// La ventana de Plume en el Mac. Lo que pinta y lo que decide es de Rust; aquí solo está lo que sabe hacer AppKit.
import AppKit
import PDFKit
import UniformTypeIdentifiers

@main enum Arranque {
    static let plume = Plume()
    static func main() { let a = NSApplication.shared; a.delegate = plume; a.setActivationPolicy(.regular); a.run() }
}
func principal() -> Int32 { URL(string: "https://example.org").flatMap { NSWorkspace.shared.urlForApplication(toOpen: $0) }?.standardizedFileURL == Bundle.main.bundleURL.standardizedFileURL ? 1 : 0 }

final class Plume: NSObject, NSApplicationDelegate, NSWindowDelegate, Ventana {
    private var v: NSWindow!, lienzo: Lienzo!, pendiente: String?, listo = false, noche: NSKeyValueObservation?
    /// A pantalla completa porque lo ha pedido una web, no la persona.
    private var entera = false
    var pantalla: Pantalla { lienzo.pantalla }

    func applicationDidFinishLaunching(_ n: Notification) {
        let args = CommandLine.arguments.dropFirst(), privada = args.contains("--privada"), otra = privada || args.contains("--nueva")
        UserDefaults.standard.set(false, forKey: "ApplePressAndHoldEnabled")
        lienzo = Lienzo(frame: NSRect(x: 0, y: 0, width: 1180, height: 800))
        v = NSWindow(contentRect: lienzo.frame, styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        v.contentView = lienzo; v.delegate = self; v.isReleasedWhenClosed = false; v.title = "Plume"; v.minSize = NSSize(width: 420, height: 320); v.tabbingMode = .disallowed; v.collectionBehavior = .fullScreenPrimary; v.acceptsMouseMovedEvents = true
        v.appearance = NSAppearance(named: .darkAqua)
        if !v.setFrameUsingName("Plume") { v.center() }
        if otra { v.setFrameOrigin(NSPoint(x: v.frame.minX + 28, y: v.frame.minY - 28)) } else { v.setFrameAutosaveName("Plume") }
        if privada { v.sharingType = .none }
        ventana = self
        var dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Plume").path
        #if LAB
        dir = ProcessInfo.processInfo.environment["NAV_CARPETA"] ?? dir
        #endif
        let abrir = pendiente ?? args.first { !$0.hasPrefix("-") }; listo = true
        plume_empieza(dir, Locale.preferredLanguages.first ?? "en", abrir, privada, false, llamadas)
        noche = NSApp.observe(\.effectiveAppearance, options: [.initial, .new]) { a, _ in avisa(18, a.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? 1 : 0) }
        NSApp.mainMenu = menu()
        v.makeKeyAndOrderFront(nil); v.makeFirstResponder(lienzo); NSApp.activate(ignoringOtherApps: true); lienzo.mide()
        #if LAB
        pruebas()
        #endif
    }
    /// Lo que otro programa pide abrir: una web va a esta ventana; un archivo, a otra, que es la que lo lee.
    func application(_ a: NSApplication, open l: [URL]) {
        for u in l {
            if !listo { pendiente = pendiente ?? (u.isFileURL ? u.path : u.absoluteString) } else if esWeb(u) { avisa(19, texto: u.absoluteString); v.makeKeyAndOrderFront(nil) } else if u.isFileURL { nueva(["--nueva", u.path]) }
        }
    }
    private func nueva(_ args: [String]) { let c = NSWorkspace.OpenConfiguration(); c.createsNewApplicationInstance = true; c.arguments = args; NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: c) }
    /// Se cierra cuando Rust ha guardado lo suyo. Si es que se apaga el equipo, el sistema espera; si no, se queda como estaba.
    func applicationShouldTerminate(_ s: NSApplication) -> NSApplication.TerminateReply { avisa(14); return NSAppleEventManager.shared().currentAppleEvent?.attributeDescriptor(forKeyword: kAEQuitReason) != nil ? .terminateLater : .terminateCancel }
    func applicationShouldHandleReopen(_ s: NSApplication, hasVisibleWindows: Bool) -> Bool { v.makeKeyAndOrderFront(nil); return false }
    func applicationSupportsSecureRestorableState(_ a: NSApplication) -> Bool { true }
    func windowShouldClose(_ w: NSWindow) -> Bool { avisa(14); return false }
    func windowDidBecomeKey(_ n: Notification) { avisa(12, 1) }
    func windowDidResignKey(_ n: Notification) { lienzo.suelta(); avisa(12, 0) }
    func windowDidChangeOcclusionState(_ n: Notification) { avisa(13, v.occlusionState.contains(.visible) ? 1 : 0) }
    func windowDidExitFullScreen(_ n: Notification) { if entera { entera = false; pulsa(27) } }

    // ---------- lo que pide el navegador ----------
    func haz(_ que: Int32, _ n: Int, _ t: String) {
        switch que {
        case 1: v.title = t.isEmpty ? "Plume" : t
        case 2: lienzo.puntero = n
        case 3, 4:
            let p = NSPasteboard.general; p.clearContents(); p.setString(t, forType: .string)
            if que == 4 { p.setString("", forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType")) }
        case 5:
            let p = NSPasteboard.general
            if let s = p.string(forType: .string), !s.isEmpty { avisa(10, texto: s) } else if let d = p.data(forType: .png) { pega(imagen: d) } else if let d = p.data(forType: .tiff), let r = NSBitmapImageRep(data: d) { pega(imagen: r.representation(using: .png, properties: [:])) }
        case 6: entera = n != 0; if v.styleMask.contains(.fullScreen) != entera { v.toggleFullScreen(nil) }
        case 7: lienzo.atado = n != 0
        case 8: NSApp.requestUserAttention(.informationalRequest)
        case 9: lienzo.escribe(n)
        case 10: lienzo.cursor = t.split(separator: " ").compactMap { Double($0) }
        case 11: exit(0)
        case 12: v.miniaturize(nil)
        case 13: elige(n, t.components(separatedBy: "\n"))
        case 14: demuestra(n, t)
        case 15: imprime(URL(fileURLWithPath: t))
        case 16: NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: t)])
        case 17: if n == 1 { for s in ["http", "https"] { NSWorkspace.shared.setDefaultApplication(at: Bundle.main.bundleURL, toOpenURLsWithScheme: s) } } else if n == 4 || n == 5 { nueva([n == 5 ? "--privada" : "--nueva"]) }
        default: break
        }
    }
    private func elige(_ n: Int, _ t: [String]) {
        let p = NSOpenPanel(); p.allowsMultipleSelection = t.first == "1"; p.canChooseDirectories = false; p.message = t.count > 2 ? t[2] : ""
        if t.count > 1 { p.allowedContentTypes = t[1].split(separator: ";").compactMap { UTType(filenameExtension: $0.replacingOccurrences(of: "*.", with: "")) } }
        p.beginSheetModal(for: v) { r in avisa(21, texto: r == .OK ? p.urls.map(\.path).joined(separator: "\0") : "", n) }
    }
    private func imprime(_ u: URL) {
        let fin = { try? FileManager.default.removeItem(at: u) }
        guard let d = PDFDocument(url: u), let o = d.printOperation(for: NSPrintInfo.shared, scalingMode: .pageScaleToFit, autoRotate: true) else { _ = fin(); return }
        o.jobTitle = u.deletingPathExtension().lastPathComponent
        #if LAB
        if ProcessInfo.processInfo.environment["NAV_MUDO"] != nil { print("imprime", d.pageCount); fflush(stdout); return }
        #endif
        o.run(); _ = fin()
    }

    // ---------- el menú de arriba ----------
    private func menu() -> NSMenu {
        let m = NSMenu()
        func grupo(_ titulo: String, _ l: [NSMenuItem]) { let i = NSMenuItem(), s = NSMenu(title: titulo); l.forEach(s.addItem); i.submenu = s; m.addItem(i) }
        func punto(_ t: String, _ k: String, _ f: Selector, _ n: Int = 0, _ con: NSEvent.ModifierFlags = .command, a: AnyObject? = nil) -> NSMenuItem { let i = NSMenuItem(title: dice(t), action: f, keyEquivalent: k); i.keyEquivalentModifierMask = con; i.tag = n; i.target = a; return i }
        let atajo = #selector(Plume.atajo(_:))
        grupo("Plume", [punto("Ocultar", "h", #selector(NSApplication.hide(_:))), punto("Salir", "q", #selector(NSApplication.terminate(_:)))])
        grupo(dice("Archivo"), [punto("Pestaña nueva", "t", atajo, 84, a: self), punto("Ventana nueva", "n", atajo, 78, a: self), punto("Ventana privada", "N", atajo, 78 | 4 << 8, a: self), .separator(), punto("Cerrar esta pestaña", "w", atajo, 87, a: self), punto("Imprimir", "p", atajo, 80, a: self)])
        grupo(dice("Edición"), [punto("Deshacer", "z", atajo, 90, a: self), punto("Rehacer", "Z", atajo, 89, a: self), .separator(), punto("Cortar", "x", atajo, 88, a: self), punto("Copiar", "c", atajo, 67, a: self), punto("Pegar", "v", atajo, 86, a: self), punto("Seleccionar todo", "a", atajo, 65, a: self), .separator(), punto("Buscar en la página", "f", atajo, 70, a: self)])
        let w = [punto("Minimizar", "m", #selector(NSWindow.performMiniaturize(_:))), punto("Pantalla completa", "f", #selector(NSWindow.toggleFullScreen(_:)), 0, [.command, .control])]
        grupo(dice("Ventana"), w)
        return m
    }
    /// Lo mismo que esas teclas con Ctrl, que es como se llaman por dentro.
    @objc private func atajo(_ i: NSMenuItem) { pulsa(i.tag & 255, 1 | i.tag >> 8) }

    #if LAB
    private func pruebas() {
        let v = v!
        func raton(_ t: NSEvent.EventType, _ x: Double, _ y: Double) { if let e = NSEvent.mouseEvent(with: t, location: NSPoint(x: x, y: lienzo.bounds.height - y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: v.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) { v.sendEvent(e) } }
        func letra(_ c: String, _ k: UInt16, _ m: NSEvent.ModifierFlags) { for t in [NSEvent.EventType.keyDown, .keyUp] { if let e = NSEvent.keyEvent(with: t, location: .zero, modifierFlags: m, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: v.windowNumber, context: nil, characters: c, charactersIgnoringModifiers: c, isARepeat: false, keyCode: k) { NSApp.sendEvent(e) } } }
        guion(toca: { x, y, k in if k == 0 { raton(.mouseMoved, x, y) }; raton([.leftMouseDown, .leftMouseDragged, .leftMouseUp][k], x, y) },
              escribe: { s in for c in s { letra(String(c), 200, []) } },
              tecla: { k, m in letra(["\r", "\t", "\u{1b}"][[36: 0, 48: 1, 53: 2][k] ?? 0], UInt16(k), NSEvent.ModifierFlags(rawValue: UInt(m))) })
    }
    #endif
}

/// Dónde se pinta, y quien escucha el ratón y las teclas.
final class Lienzo: NSView, NSTextInputClient {
    let pantalla = Pantalla()
    var puntero = 0 { didSet { if puntero != oldValue { window?.invalidateCursorRects(for: self) } } }
    /// Dónde se está escribiendo, para las ventanitas de los teclados de otros idiomas.
    var cursor: [Double] = []
    /// El ratón es de la página (un juego): se esconde, y solo cuenta cuánto se mueve.
    var atado = false { didSet { if atado != oldValue { CGAssociateMouseAndMouseCursorPosition(atado ? 0 : 1); if atado { NSCursor.hide() } else { NSCursor.unhide() } } } }
    private var teclado = 0, marcado = false, ahora: NSEvent?, apretadas: Set<Int> = []
    override init(frame: NSRect) {
        super.init(frame: frame); layer = CALayer(); wantsLayer = true; layer?.backgroundColor = pantalla.capa.backgroundColor; layer?.addSublayer(pantalla.capa); mide()
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }
    required init?(coder: NSCoder) { nil }
    override var acceptsFirstResponder: Bool { true }
    override var isOpaque: Bool { true }
    private var escala: Double { Double(window?.backingScaleFactor ?? 2) }
    func mide() {
        CATransaction.begin(); CATransaction.setDisableActions(true); pantalla.capa.contentsScale = escala; pantalla.capa.frame = bounds; CATransaction.commit()
        if window != nil { avisa(1, Int((bounds.width * escala).rounded()), Int((bounds.height * escala).rounded()), 0, escala) }
    }
    override func setFrameSize(_ s: NSSize) { super.setFrameSize(s); mide() }
    override func viewDidChangeBackingProperties() { super.viewDidChangeBackingProperties(); mide() }

    // ---------- ratón ----------
    private func donde(_ e: NSEvent) -> (Int, Int) { let p = convert(e.locationInWindow, from: nil); return atado ? (Int(bounds.width * escala / 2), Int(bounds.height * escala / 2)) : (Int((p.x * escala).rounded(.down)), Int(((bounds.height - p.y) * escala).rounded(.down))) }
    /// Cmd hace de Ctrl, que es lo que entiende el resto de Plume.
    private func mods(_ f: NSEvent.ModifierFlags) -> Int { (f.contains(.command) || f.contains(.control) ? 1 : 0) | (f.contains(.option) ? 2 : 0) | (f.contains(.shift) ? 4 : 0) }
    private func boton(_ que: Int32, _ e: NSEvent, _ b: Int) { let (x, y) = donde(e), m = b == 2 ? e.modifierFlags.subtracting(.control) : e.modifierFlags; avisa(que, x, y, b | mods(m) << 8) }
    private func mueve(_ e: NSEvent) { if atado { avisa(15, Int((e.deltaX * escala).rounded()), Int((e.deltaY * escala).rounded())) } else { let (x, y) = donde(e); avisa(2, x, y) } }
    private var derecho = false
    override func mouseDown(with e: NSEvent) { derecho = e.modifierFlags.contains(.control); boton(4, e, derecho ? 2 : 0) }
    override func mouseUp(with e: NSEvent) { boton(5, e, derecho ? 2 : 0) }
    override func rightMouseDown(with e: NSEvent) { boton(4, e, 2) }
    override func rightMouseUp(with e: NSEvent) { boton(5, e, 2) }
    override func otherMouseDown(with e: NSEvent) { if e.buttonNumber == 2 { boton(4, e, 1) } else if e.buttonNumber < 5 { avisa(16, e.buttonNumber == 3 ? 1 : 0) } }
    override func otherMouseUp(with e: NSEvent) { if e.buttonNumber == 2 { boton(5, e, 1) } }
    override func mouseMoved(with e: NSEvent) { mueve(e) }
    override func mouseDragged(with e: NSEvent) { mueve(e) }
    override func rightMouseDragged(with e: NSEvent) { mueve(e) }
    override func otherMouseDragged(with e: NSEvent) { mueve(e) }
    override func mouseExited(with e: NSEvent) { avisa(3) }
    override func scrollWheel(with e: NSEvent) {
        let k = e.hasPreciseScrollingDeltas ? 1 / 0.9 : 40, m = mods(e.modifierFlags) & ~4, x = e.scrollingDeltaX * k, y = e.scrollingDeltaY * k
        if !atado { let (a, b) = donde(e); avisa(2, a, b) }
        if abs(y) >= abs(x), y != 0 { avisa(6, 0, 0, m, y) } else if x != 0 { avisa(6, 0, 0, m | 4, x) }
    }
    private var junta = 0.0
    override func magnify(with e: NSEvent) { if e.phase == .began { junta = 0 }; junta += e.magnification; if abs(junta) > 0.1 { avisa(6, 0, 0, 1, junta > 0 ? 120 : -120); junta = 0 } }
    override func swipe(with e: NSEvent) { if e.deltaX != 0 { avisa(16, e.deltaX > 0 ? 1 : 0) } }
    override func resetCursorRects() { addCursorRect(bounds, cursor: forma()) }
    private static let nada = NSCursor(image: NSImage(size: NSSize(width: 1, height: 1)), hotSpot: .zero)
    private func forma() -> NSCursor {
        // En el orden de `CURSORS`, en `app.rs`.
        switch puntero {
        case 1: return .pointingHand; case 2: return .iBeam; case 3: return Lienzo.nada; case 4: return .crosshair; case 5: return .openHand; case 6: return .operationNotAllowed
        case 10: return .resizeLeftRight; case 11: return .resizeUpDown
        case 12: if #available(macOS 15, *) { return .frameResize(position: .topRight, directions: .all) }; return .crosshair
        case 13: if #available(macOS 15, *) { return .frameResize(position: .topLeft, directions: .all) }; return .crosshair
        default: return .arrow
        }
    }

    // ---------- teclas ----------
    private static let raras: [UInt16: Int] = [36: 13, 76: 13, 48: 9, 51: 8, 53: 27, 49: 32, 116: 33, 121: 34, 119: 35, 115: 36, 123: 37, 126: 38, 124: 39, 125: 40, 117: 46, 122: 112, 120: 113, 99: 114, 118: 115, 96: 116, 97: 117, 98: 118, 100: 119, 101: 120, 109: 121, 103: 122, 111: 123,
        18: 49, 19: 50, 20: 51, 21: 52, 23: 53, 22: 54, 26: 55, 28: 56, 25: 57, 29: 48]
    /// Las letras por su sitio, para los teclados que no las tienen latinas.
    private static let sitio: [UInt16: Character] = [0: "A", 1: "S", 2: "D", 3: "F", 4: "H", 5: "G", 6: "Z", 7: "X", 8: "C", 9: "V", 11: "B", 12: "Q", 13: "W", 14: "E", 15: "R", 16: "Y", 17: "T", 31: "O", 32: "U", 34: "I", 35: "P", 37: "L", 38: "J", 40: "K", 45: "N", 46: "M"]
    private func numero(_ e: NSEvent) -> Int {
        if let n = Lienzo.raras[e.keyCode] { return n }
        let c = e.charactersIgnoringModifiers?.uppercased().first
        switch c { case "+", "=": return 187; case "-": return 189; default: break }
        let l = c.flatMap { $0.isASCII && $0.isLetter ? $0 : nil } ?? Lienzo.sitio[e.keyCode]
        return l?.asciiValue.map(Int.init) ?? 0
    }
    /// El texto de una tecla, si escribe algo.
    private func letra(_ s: String?) -> String? { guard let s, let c = s.unicodeScalars.first, c.value >= 32, c.value != 127, !(0xF700...0xF8FF).contains(c.value) else { return nil }; return s }
    override func keyDown(with e: NSEvent) {
        let n = numero(e), como = e.isARepeat ? 1 : 0, f = e.modifierFlags
        if f.contains(.command) || f.contains(.control) || f.contains(.option) && [8, 37, 39].contains(n) {
            let escribiendo = teclado > 0
            // Las costumbres del Mac, dichas como las entiende Plume.
            switch (n, f.contains(.command)) {
            case (37, true), (39, true): if escribiendo { pulsa(n == 37 ? 36 : 35, mods(f) & 4) } else { avisa(16, n == 37 ? 1 : 0) }
            case (38, true), (40, true): pulsa(n == 38 ? 36 : 35, mods(f) & 4 | 1)
            case (8, _), (37, false), (39, false): pulsa(n, mods(f) & 4 | 1)
            case (90, true) where f.contains(.shift): pulsa(89, 1)
            default: if e.charactersIgnoringModifiers == "[" || e.charactersIgnoringModifiers == "]" { avisa(16, e.charactersIgnoringModifiers == "[" ? 1 : 0) } else { tecla(n, como, mods(f)); tecla(n, 2, mods(f)) }   // con Cmd, el sistema no avisa de que se ha soltado
            }
            return
        }
        ahora = e; if inputContext?.handleEvent(e) != true { suelto(e) }; ahora = nil
    }
    private func suelto(_ e: NSEvent, _ t: String? = nil) { let n = numero(e); apretadas.insert(n); tecla(n, e.isARepeat ? 1 : 0, mods(e.modifierFlags) & (t == nil ? 7 : 4), t) }
    override func keyUp(with e: NSEvent) { let n = numero(e); apretadas.remove(n); tecla(n, 2, mods(e.modifierFlags)) }
    override func flagsChanged(with e: NSEvent) { let n = [56: 16, 60: 16, 59: 17, 62: 17, 55: 17, 54: 17][e.keyCode] ?? 0, f = e.modifierFlags; if n > 0 { tecla(n, (n == 16 ? f.contains(.shift) : f.contains(.control) || f.contains(.command)) ? 0 : 2, mods(f)) } }
    /// La ventana deja de ser la activa: lo que estuviera apretado se suelta.
    func suelta() { for n in apretadas { tecla(n, 2, 0) }; apretadas = []; atado = false }
    func escribe(_ n: Int) { teclado = n; if n == 0 || marcado { marcado = false; inputContext?.discardMarkedText() } }

    private func texto(_ s: Any) -> String { (s as? NSAttributedString)?.string ?? s as? String ?? "" }
    func insertText(_ s: Any, replacementRange: NSRange) {
        let t = texto(s)
        if let e = ahora, !marcado, t.count == 1, let t = letra(t) { suelto(e, t) } else { avisa(8, texto: t, 1) }
        marcado = false
    }
    func setMarkedText(_ s: Any, selectedRange: NSRange, replacementRange: NSRange) { let t = texto(s); marcado = !t.isEmpty; avisa(8, texto: t, 0) }
    func unmarkText() { marcado = false; inputContext?.discardMarkedText() }
    override func doCommand(by s: Selector) { if let e = ahora, !marcado { suelto(e) } }
    func selectedRange() -> NSRange { NSRange(location: 0, length: 0) }
    func markedRange() -> NSRange { marcado ? NSRange(location: 0, length: 1) : NSRange(location: NSNotFound, length: 0) }
    func hasMarkedText() -> Bool { marcado }
    func attributedSubstring(forProposedRange r: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? { nil }
    func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    func characterIndex(for p: NSPoint) -> Int { 0 }
    func firstRect(forCharacterRange r: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let w = window, cursor.count == 4 else { return .zero }
        let k = escala, q = NSRect(x: cursor[0] / k, y: bounds.height - (cursor[1] + cursor[3]) / k, width: cursor[2] / k, height: cursor[3] / k)
        return w.convertToScreen(convert(q, to: nil))
    }
}
