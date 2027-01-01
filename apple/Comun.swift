// Lo que Mac, iPhone y iPad tienen en común: contarle a Rust lo que pasa, y enseñar lo que pinta.
import CoreVideo
import Foundation
import IOSurface
import LocalAuthentication
import QuartzCore
import UniformTypeIdentifiers

func avisa(_ que: Int32, _ a: Int = 0, _ b: Int = 0, _ c: Int = 0, _ d: Double = 0) { plume_avisa(que, Int32(clamping: a), Int32(clamping: b), Int32(clamping: c), Float(d), nil, 0) }
func avisa(_ que: Int32, texto: String, _ a: Int = 0, _ b: Int = 0, _ c: Int = 0) { var t = texto; t.withUTF8 { p in plume_avisa(que, Int32(clamping: a), Int32(clamping: b), Int32(clamping: c), 0, p.baseAddress, p.count) } }
func avisa(_ que: Int32, datos: Data) { datos.withUnsafeBytes { p in plume_avisa(que, 0, 0, 0, 0, p.bindMemory(to: UInt8.self).baseAddress, p.count) } }
/// Una tecla: su número en la web, cómo (0 se aprieta, 1 se repite, 2 se suelta), con qué otras y lo que escribe.
func tecla(_ n: Int, _ como: Int, _ m: Int, _ t: String? = nil) { if let t { avisa(7, texto: t, n, como, m) } else { avisa(7, n, como, m) } }
func pulsa(_ n: Int, _ m: Int = 0) { tecla(n, 0, m); tecla(n, 2, m) }
/// Un texto en el idioma de la persona.
func dice(_ s: String) -> String { var b = [UInt8](repeating: 0, count: 400); let n = plume_dice(s, &b, b.count); return String(decoding: b[..<n], as: UTF8.self) }
/// Los que admite una web («*.png;*.jpg»), como los llama el sistema.
func tipos(_ s: String) -> [UTType] { s.split(separator: ";").compactMap { UTType(filenameExtension: $0.replacingOccurrences(of: "*.", with: "")) } }
func esWeb(_ u: URL) -> Bool { ["http", "https"].contains(u.scheme?.lowercased() ?? "") }

/// Lo que hace la ventana de cada sistema.
protocol Ventana: AnyObject { func haz(_ que: Int32, _ n: Int, _ t: String); var pantalla: Pantalla { get } }
weak var ventana: (any Ventana)?
let llamadas = Calls(
    ask: { que, n, p, k in let t = p.map { String(decoding: UnsafeBufferPointer(start: $0, count: k), as: UTF8.self) } ?? ""; DispatchQueue.main.async { ventana?.haz(que, Int(n), t) } },
    show: { px, w, h, x, y, a, b in if let px { ventana?.pantalla.pinta(px, Int(w), Int(h), Int(x), Int(y), Int(a), Int(b)) } },
    main: { principal() }, open: abre, read: lee, write: escribe, cut: corta)

/// Tres lienzos que se turnan: mientras el sistema enseña uno, se pinta en otro.
final class Pantalla {
    let capa = CALayer()
    private var l: [IOSurface] = [], falta: [CGRect] = [], w = 0, h = 0
    private(set) var ultima: IOSurface?
    /// El sitio que ocupa, y a cuántos puntos de verdad por cada punto del sistema.
    func mide(_ r: CGRect, _ k: Double) { CATransaction.begin(); CATransaction.setDisableActions(true); capa.contentsScale = k; capa.frame = r; CATransaction.commit(); if !r.isEmpty { avisa(1, Int((r.width * k).rounded()), Int((r.height * k).rounded()), 0, k) } }
    init() { capa.isOpaque = true; capa.contentsGravity = .topLeft; capa.backgroundColor = CGColor(red: 27 / 255, green: 28 / 255, blue: 31 / 255, alpha: 1) }
    func pinta(_ px: UnsafePointer<UInt32>, _ w: Int, _ h: Int, _ x: Int, _ y: Int, _ a: Int, _ b: Int) {
        if (w, h) != (self.w, self.h) {
            (self.w, self.h) = (w, h)
            l = (0..<3).compactMap { _ in IOSurface(properties: [.width: w, .height: h, .bytesPerElement: 4, .pixelFormat: kCVPixelFormatType_32BGRA]) }
            falta = l.map { _ in CGRect(x: 0, y: 0, width: w, height: h) }
        }
        let n = CGRect(x: x, y: y, width: a, height: b)
        for i in falta.indices { falta[i] = falta[i].union(n) }
        guard let i = l.indices.first(where: { l[$0] !== ultima && !l[$0].isInUse }) ?? l.indices.first(where: { l[$0] !== ultima }) else { return }
        let s = l[i], r = falta[i]; falta[i] = .null
        s.lock(options: [], seed: nil)
        // Rust no rellena la opacidad, y el sistema la mira aunque se le diga que no hace falta.
        let k = Int(r.width); for f in Int(r.minY)..<Int(r.maxY) { let a = (s.baseAddress + f * s.bytesPerRow + Int(r.minX) * 4).assumingMemoryBound(to: UInt32.self), de = px + f * w + Int(r.minX); for i in 0..<k { a[i] = de[i] | 0xFF00_0000 } }
        s.unlock(options: [], seed: nil)
        ultima = s
        DispatchQueue.main.async { [capa] in CATransaction.begin(); CATransaction.setDisableActions(true); capa.contents = s; CATransaction.commit() }
    }
}

/// Que la persona demuestre que es ella: su huella, su cara o su clave.
func demuestra(_ n: Int, _ motivo: String) {
    let c = LAContext()
    guard c.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return avisa(21, texto: "0", n) }
    c.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: motivo) { ok, _ in avisa(21, texto: ok ? "1" : "0", n) }
}
/// Una imagen del portapapeles, en PNG.
func pega(imagen d: Data?) { if let d, d.count < 32 << 20 { avisa(11, datos: d) } }

#if LAB
import ImageIO
/// Para las pruebas: hace lo que dice el archivo de `NAV_GUION`, una orden en cada línea. Las fotos son de lo que ha pintado Plume.
func guion(toca: @escaping (Double, Double, Int) -> Void, escribe: @escaping (String) -> Void, tecla: @escaping (Int, Int) -> Void) {
    guard let f = ProcessInfo.processInfo.environment["NAV_GUION"], let t = try? String(contentsOfFile: f, encoding: .utf8) else { return }
    Thread.detachNewThread {
        for linea in t.split(separator: "\n") {
            let p = linea.split(separator: " ", maxSplits: 1).map(String.init), r = p.count > 1 ? p[1] : "", n = r.split(separator: " ").compactMap { Double($0) }
            func aqui(_ f: @escaping () -> Void) { DispatchQueue.main.sync(execute: f) }
            switch p[0] {
            case "espera": Thread.sleep(forTimeInterval: n[0])
            case "toca": aqui { toca(n[0], n[1], 0) }; Thread.sleep(forTimeInterval: 0.06); aqui { toca(n[0], n[1], 2) }
            case "desliza": aqui { toca(n[0], n[1], 0) }; for k in 1...20 { Thread.sleep(forTimeInterval: 0.012); let q = Double(k) / 20; aqui { toca(n[0] + (n[2] - n[0]) * q, n[1] + (n[3] - n[1]) * q, 1) } }; aqui { toca(n[2], n[3], 2) }
            case "escribe": aqui { escribe(r) }
            case "tecla": aqui { tecla(Int(n[0]), n.count > 1 ? Int(n[1]) : 0) }
            case "web": avisa(19, texto: r)
            case "foto": if let s = ventana?.pantalla.ultima { foto(s, r) }
            case "di": print(r); fflush(stdout)
            case "fin": exit(0)
            default: break
            }
        }
    }
}
private func foto(_ s: IOSurface, _ a: String) {
    s.lock(options: .readOnly, seed: nil); defer { s.unlock(options: .readOnly, seed: nil) }
    guard let c = CGContext(data: s.baseAddress, width: s.width, height: s.height, bitsPerComponent: 8, bytesPerRow: s.bytesPerRow, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue), let i = c.makeImage(), let d = CGImageDestinationCreateWithURL(URL(fileURLWithPath: a) as CFURL, "public.png" as CFString, 1, nil) else { return }
    CGImageDestinationAddImage(d, i, nil); CGImageDestinationFinalize(d)
}
#endif
