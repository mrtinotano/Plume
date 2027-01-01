// Lo que tarda el propio sistema en abrir una web cifrada, sin nada de Plume: recién encendido, un iPhone simulado no llega ni a mirar certificados.
import Foundation
let hecho = DispatchSemaphore(value: 0), nace = Date()
URLSession(configuration: .ephemeral).dataTask(with: URL(string: "https://es.wikipedia.org/wiki/Especial:En_blanco")!) { _, r, e in
    let ms = Int(Date().timeIntervalSince(nace) * 1000), n = (r as? HTTPURLResponse)?.statusCode ?? 0
    print("testigo: \(n) \(e?.localizedDescription ?? "") en \(ms) ms"); exit(n > 0 && ms < 2000 ? 0 : 1)
}.resume()
if hecho.wait(timeout: .now() + 30) == .timedOut { print("testigo: nada en 30 s"); exit(1) }
