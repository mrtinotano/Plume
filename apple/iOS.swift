// La ventana de Plume en el iPhone y el iPad. Lo que pinta y lo que decide es de Rust; aquí solo está lo que sabe hacer UIKit.
import AVFoundation
import PhotosUI
import UIKit
import UniformTypeIdentifiers

@main final class Delegado: UIResponder, UIApplicationDelegate {
    func application(_ a: UIApplication, configurationForConnecting s: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration { let c = UISceneConfiguration(name: nil, sessionRole: s.role); c.delegateClass = Escena.self; return c }
}
/// Ser el navegador de siempre se decide en los Ajustes del sistema, que no lo cuentan.
func principal() -> Int32 { -1 }

final class Escena: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let plume = Plume()
    func scene(_ s: UIScene, willConnectTo: UISceneSession, options o: UIScene.ConnectionOptions) {
        guard let s = s as? UIWindowScene else { return }
        plume.abrir = o.urlContexts.first.map(\.url).flatMap { esWeb($0) ? $0.absoluteString : nil }
        let w = UIWindow(windowScene: s); w.rootViewController = plume; w.makeKeyAndVisible(); window = w
    }
    func scene(_ s: UIScene, openURLContexts l: Set<UIOpenURLContext>) { for c in l where esWeb(c.url) { avisa(19, texto: c.url.absoluteString) } }
    func sceneDidBecomeActive(_ s: UIScene) { avisa(12, 1) }
    func sceneWillResignActive(_ s: UIScene) { avisa(12, 0) }
    func sceneWillEnterForeground(_ s: UIScene) { avisa(13, 1) }
    func sceneDidEnterBackground(_ s: UIScene) { avisa(13, 0) }
}

final class Plume: UIViewController, Ventana, UIDocumentPickerDelegate, PHPickerViewControllerDelegate, UITextFieldDelegate {
    var abrir: String?
    private let lienzo = Lienzo(), campo = Campo()
    private var entera = false, tapado = 0.0, empezado = false, pregunta = 0
    var pantalla: Pantalla { lienzo.pantalla }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(red: 27 / 255, green: 28 / 255, blue: 31 / 255, alpha: 1)
        campo.delegate = self; view.addSubview(campo); view.addSubview(lienzo)
        ventana = self
        try? AVAudioSession.sharedInstance().setCategory(.playback)
        for (lado, n) in [(UIRectEdge.left, 1), (.right, 0)] { let g = UIScreenEdgePanGestureRecognizer(target: self, action: #selector(borde(_:))); g.edges = lado; g.name = "\(n)"; view.addGestureRecognizer(g) }
        NotificationCenter.default.addObserver(self, selector: #selector(sale(_:)), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (p: Plume, _: UITraitCollection) in p.noche() }
        #if LAB
        guion(toca: { [lienzo] x, y, k in let s = Double(lienzo.contentScaleFactor); avisa(17, Int(x * s), Int(y * s), k) }, escribe: { [campo] s in for c in s { campo.insertText(String(c)) } }, tecla: { k, m in pulsa(k, m) })
        #endif
    }
    private func noche() { avisa(18, traitCollection.userInterfaceStyle == .dark ? 1 : 0) }
    override var prefersStatusBarHidden: Bool { entera }
    override var prefersHomeIndicatorAutoHidden: Bool { entera }
    override var preferredStatusBarStyle: UIStatusBarStyle { .lightContent }
    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let m = entera ? .zero : view.safeAreaInsets, b = view.bounds
        lienzo.frame = CGRect(x: m.left, y: m.top, width: b.width - m.left - m.right, height: b.height - m.top - max(m.bottom, tapado)); lienzo.mide()
        if empezado || lienzo.frame.isEmpty { return }; empezado = true
        let casa = FileManager.default, dir = casa.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Plume").path
        try? casa.contentsOfDirectory(at: casa.temporaryDirectory, includingPropertiesForKeys: nil).forEach { try? casa.removeItem(at: $0) }
        plume_empieza(dir, Locale.preferredLanguages.first ?? "en", abrir, false, true, llamadas); noche(); lienzo.mide()
    }
    @objc private func sale(_ n: Notification) {
        guard let r = (n.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue else { return }
        tapado = max(0, view.bounds.maxY - view.convert(r, from: nil).minY); view.setNeedsLayout()
    }
    @objc private func borde(_ g: UIScreenEdgePanGestureRecognizer) { if g.state == .ended, abs(g.translation(in: view).x) > 60 { avisa(16, g.name == "1" ? 1 : 0) } }

    // ---------- lo que pide el navegador ----------
    func haz(_ que: Int32, _ n: Int, _ t: String) {
        switch que {
        case 3: UIPasteboard.general.string = t
        case 4: UIPasteboard.general.setItems([[UTType.utf8PlainText.identifier: t]], options: [.localOnly: true, .expirationDate: Date(timeIntervalSinceNow: 60)])   // un secreto: solo aquí, y un minuto
        case 5: let p = UIPasteboard.general; if p.hasStrings, let s = p.string, !s.isEmpty { avisa(10, texto: s) } else if p.hasImages { pega(imagen: p.image?.pngData()) }
        case 6: entera = n != 0; setNeedsStatusBarAppearanceUpdate(); setNeedsUpdateOfHomeIndicatorAutoHidden(); view.setNeedsLayout()
        case 9: if n > 0 { campo.empieza(secreto: n == 2) } else { campo.resignFirstResponder() }
        case 10: let l = t.split(separator: " ").compactMap { Double($0) }, s = Double(lienzo.contentScaleFactor); if l.count == 4 { campo.frame = CGRect(x: lienzo.frame.minX + l[0] / s, y: lienzo.frame.minY + l[1] / s, width: 2, height: max(1, l[3] / s)) }
        case 13: elige(n, t.components(separatedBy: "\n"))
        case 14: demuestra(n, t)
        case 15: imprime(URL(fileURLWithPath: t))
        case 16: if let u = URL(string: "shareddocuments://" + (t.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? "")) { UIApplication.shared.open(u) }
        case 17: if n == 1, let u = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(u) }
        default: break
        }
    }
    private func elige(_ n: Int, _ t: [String]) {
        pregunta = n
        let varios = t.first == "1", l = t.count > 1 ? t[1].split(separator: ";").compactMap { UTType(filenameExtension: $0.replacingOccurrences(of: "*.", with: "")) } : []
        // límite: si la web quiere fotos o vídeos se abre Fotos, no Archivos
        if !l.isEmpty && l.allSatisfy({ $0.conforms(to: .image) || $0.conforms(to: .audiovisualContent) }) {
            var c = PHPickerConfiguration(); c.selectionLimit = varios ? 0 : 1; c.filter = .any(of: [l.contains { $0.conforms(to: .image) } ? .images : nil, l.contains { $0.conforms(to: .movie) } ? .videos : nil].compactMap { $0 })
            let p = PHPickerViewController(configuration: c); p.delegate = self; present(p, animated: true)
        } else { let p = UIDocumentPickerViewController(forOpeningContentTypes: l.isEmpty ? [.item] : l, asCopy: true); p.allowsMultipleSelection = varios; p.delegate = self; present(p, animated: true) }
    }
    func documentPicker(_ c: UIDocumentPickerViewController, didPickDocumentsAt l: [URL]) { avisa(21, texto: l.map(\.path).joined(separator: "\0"), pregunta) }
    func documentPickerWasCancelled(_ c: UIDocumentPickerViewController) { avisa(21, texto: "", pregunta) }
    func picker(_ p: PHPickerViewController, didFinishPicking l: [PHPickerResult]) {
        p.dismiss(animated: true); let n = pregunta, g = DispatchGroup(), turno = NSLock(); var o = [String?](repeating: nil, count: l.count)
        for (i, r) in l.enumerated() {
            let q = r.itemProvider; guard let t = q.registeredTypeIdentifiers.first else { continue }; g.enter()
            q.loadFileRepresentation(forTypeIdentifier: t) { u, _ in   // el archivo solo dura lo que dura esto: se copia
                defer { g.leave() }; guard let u else { return }; let d = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString), f = d.appendingPathComponent(u.lastPathComponent)
                if (try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)) != nil, (try? FileManager.default.copyItem(at: u, to: f)) != nil { turno.lock(); o[i] = f.path; turno.unlock() }
            }
        }
        g.notify(queue: .main) { avisa(21, texto: o.compactMap { $0 }.joined(separator: "\0"), n) }
    }
    private func imprime(_ u: URL) { let p = UIPrintInteractionController.shared, i = UIPrintInfo(dictionary: nil); i.jobName = u.deletingPathExtension().lastPathComponent; p.printInfo = i; p.printingItem = u; p.present(animated: true) { _, _, _ in try? FileManager.default.removeItem(at: u) } }

    // ---------- teclas de verdad ----------
    func textFieldShouldReturn(_ t: UITextField) -> Bool { pulsa(13); return false }
    override func pressesBegan(_ l: Set<UIPress>, with e: UIPressesEvent?) { if !teclas(l, 0, campo.isFirstResponder) { super.pressesBegan(l, with: e) } }
    override func pressesEnded(_ l: Set<UIPress>, with e: UIPressesEvent?) { if !teclas(l, 2, campo.isFirstResponder) { super.pressesEnded(l, with: e) } }
}
private let usos: [UIKeyboardHIDUsage: Int] = [.keyboardReturnOrEnter: 13, .keypadEnter: 13, .keyboardTab: 9, .keyboardDeleteOrBackspace: 8, .keyboardEscape: 27, .keyboardSpacebar: 32, .keyboardPageUp: 33, .keyboardPageDown: 34, .keyboardEnd: 35, .keyboardHome: 36, .keyboardLeftArrow: 37, .keyboardUpArrow: 38, .keyboardRightArrow: 39, .keyboardDownArrow: 40, .keyboardDeleteForward: 46,
    .keyboardLeftShift: 16, .keyboardRightShift: 16, .keyboardLeftControl: 17, .keyboardRightControl: 17, .keyboardLeftGUI: 17, .keyboardRightGUI: 17]
/// Las de un teclado de verdad. Mientras se escribe, las letras son cosa del campo; lo demás, no. Falso: no es nada de esto.
func teclas(_ l: Set<UIPress>, _ como: Int, _ escribiendo: Bool) -> Bool {
    var hecho = false
    for k in l.compactMap(\.key) {
        let f = k.modifierFlags, m = (f.contains(.command) || f.contains(.control) ? 1 : 0) | (f.contains(.alternate) ? 2 : 0) | (f.contains(.shift) ? 4 : 0), c = k.charactersIgnoringModifiers.uppercased().unicodeScalars.first?.value ?? 0
        let u = k.keyCode.rawValue, n = usos[k.keyCode] ?? (58...69 ~= u ? 112 + u - 58 : c == 43 || c == 61 ? 187 : c == 45 ? 189 : 48...57 ~= c || 65...90 ~= c ? Int(c) : 0)
        if escribiendo && m & 1 == 0 && ![9, 27, 33, 34, 35, 36, 37, 38, 39, 40].contains(n) { continue }
        let t = m & 1 == 0 && [13, 9, 8, 27].allSatisfy { $0 != n } && k.characters.unicodeScalars.first.map { $0.value >= 32 } == true && k.characters.count == 1 ? k.characters : nil
        if n == 0 && t == nil { continue }; hecho = true
        if f.contains(.command) && n == 37 || f.contains(.command) && n == 39 { if como == 0 { pulsa(n == 37 ? 36 : 35, m & 4) } } else { tecla(n, como, m, como == 0 ? t : nil) }
    }
    return hecho
}

/// Dónde se pinta, y quien escucha los dedos.
final class Lienzo: UIView {
    let pantalla = Pantalla()
    private var dedos: [ObjectIdentifier: Int] = [:]
    override init(frame: CGRect) {
        super.init(frame: frame); isMultipleTouchEnabled = true; clipsToBounds = true; layer.addSublayer(pantalla.capa)
        addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(encima(_:))))
        let r = UIPanGestureRecognizer(target: self, action: #selector(rueda(_:))); r.allowedScrollTypesMask = .all; r.allowedTouchTypes = []; addGestureRecognizer(r)
    }
    required init?(coder: NSCoder) { nil }
    func mide() {
        let s = window?.screen.nativeScale ?? traitCollection.displayScale; contentScaleFactor = s
        CATransaction.begin(); CATransaction.setDisableActions(true); pantalla.capa.contentsScale = s; pantalla.capa.frame = bounds; CATransaction.commit()
        if !bounds.isEmpty { avisa(1, Int((bounds.width * s).rounded()), Int((bounds.height * s).rounded()), 0, s) }
    }
    private func donde(_ p: CGPoint) -> (Int, Int) { (Int(p.x * contentScaleFactor), Int(p.y * contentScaleFactor)) }
    private func cuenta(_ l: Set<UITouch>, _ como: Int, _ e: UIEvent?) {
        for t in l {
            let (x, y) = donde(t.location(in: self)), k = ObjectIdentifier(t)
            if t.type == .indirectPointer { let b = e?.buttonMask.contains(.secondary) == true ? 2 : 0; if como == 1 { avisa(2, x, y) } else { avisa(como == 0 ? 4 : 5, x, y, b) }; continue }
            if como == 0 { dedos[k] = (0...15).first { !dedos.values.contains($0) } ?? 15 }
            guard let n = dedos[k] else { continue }; avisa(17, x, y, como | n << 8); if como > 1 { dedos[k] = nil }
        }
    }
    override func touchesBegan(_ l: Set<UITouch>, with e: UIEvent?) { cuenta(l, 0, e) }
    override func touchesMoved(_ l: Set<UITouch>, with e: UIEvent?) { cuenta(l, 1, e) }
    override func touchesEnded(_ l: Set<UITouch>, with e: UIEvent?) { cuenta(l, 2, e) }
    override func touchesCancelled(_ l: Set<UITouch>, with e: UIEvent?) { cuenta(l, 3, e) }
    @objc private func encima(_ g: UIHoverGestureRecognizer) { if g.state == .ended || g.state == .cancelled { avisa(3) } else { let (x, y) = donde(g.location(in: self)); avisa(2, x, y) } }
    @objc private func rueda(_ g: UIPanGestureRecognizer) { let d = g.translation(in: self); g.setTranslation(.zero, in: self); if abs(d.y) >= abs(d.x) { avisa(6, 0, 0, 0, d.y / 0.9) } else { avisa(6, 0, 0, 4, d.x / 0.9) } }
}

/// Un campo que no se ve: le saca al sistema su teclado, con sus sugerencias y sus idiomas, y cuenta cada cambio.
final class Campo: UITextField {
    /// Lo que ya se ha dado por escrito.
    private var antes = ""
    override init(frame: CGRect) {
        super.init(frame: CGRect(x: 0, y: 0, width: 2, height: 20)); alpha = 0.02; textColor = .clear; tintColor = .clear; borderStyle = .none
        autocapitalizationType = .none; returnKeyType = .go; addTarget(self, action: #selector(cambia), for: .editingChanged)
    }
    required init?(coder: NSCoder) { nil }
    func empieza(secreto: Bool) {
        antes = ""; text = ""
        if isSecureTextEntry != secreto { isSecureTextEntry = secreto; autocorrectionType = secreto ? .no : .default; if isFirstResponder { reloadInputViews() } }
        becomeFirstResponder()
    }
    @objc private func cambia() {
        var t = text ?? "", medias: String?
        if let r = markedTextRange { medias = self.text(in: r) ?? ""; t = self.text(in: self.textRange(from: beginningOfDocument, to: r.start)!) ?? "" }
        let igual = t.commonPrefix(with: antes), sobra = antes.unicodeScalars.count - igual.unicodeScalars.count, nuevo = String(t.dropFirst(igual.count))
        if sobra > 0 { avisa(9, sobra) }
        if !nuevo.isEmpty || medias == nil && componiendo { avisa(8, texto: nuevo, 1) }
        if let medias { avisa(8, texto: medias, 0) }
        componiendo = medias != nil; antes = t
    }
    private var componiendo = false
    override func deleteBackward() { if (text ?? "").isEmpty { avisa(9, 1) } else { super.deleteBackward() } }
    override func pressesBegan(_ l: Set<UIPress>, with e: UIPressesEvent?) { if !teclas(l, 0, true) { super.pressesBegan(l, with: e) } }
    override func pressesEnded(_ l: Set<UIPress>, with e: UIPressesEvent?) { if !teclas(l, 2, true) { super.pressesEnded(l, with: e) } }
}
