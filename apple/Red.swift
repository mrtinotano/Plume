// Las conexiones cifradas: las hace el sistema (Network), con sus certificados. Aquí solo se espera a que conteste.
import Foundation
import Network
import Security

/// Antes de encerrarse: la primera regla de un certificado necesita mirar cosas del sistema que luego ya no se ven, y las demás no.
func preparaRed() { _ = SecPolicyCreateSSL(true, "plume" as CFString) }

private let cola = DispatchQueue(label: "plume.red", attributes: .concurrent)

final class Hilo {
    private var con: NWConnection!
    private let hay = NSCondition()
    private var lista = false, fallo: Int32 = 0, llegado = Data(), pedido = false, fin = false, falso = false, contesta = false

    init?(ip: Data, puerto: Int32, de host: String, ms: Int32) {
        guard let p = NWEndpoint.Port(rawValue: UInt16(truncatingIfNeeded: puerto)) else { return nil }
        let a: NWEndpoint.Host
        if let v = IPv4Address(ip) { a = .ipv4(v) } else if let v = IPv6Address(ip) { a = .ipv6(v) } else { return nil }
        let tls = NWProtocolTLS.Options(), tcp = NWProtocolTCP.Options(), o = tls.securityProtocolOptions
        tcp.noDelay = true
        tcp.connectionTimeout = max(1, Int(ms / 1000))
        if IPv4Address(host) == nil && IPv6Address(host) == nil { sec_protocol_options_set_tls_server_name(o, host) }
        sec_protocol_options_set_min_tls_protocol_version(o, .TLSv12)
        sec_protocol_options_add_tls_application_protocol(o, "http/1.1")
        #if LAB
        let nace = Date()
        #endif
        // Quién dice ser: la cadena entera y el nombre, comprobados por el sistema.
        sec_protocol_options_set_verify_block(o, { [weak self] _, t, done in
            let t = sec_trust_copy_ref(t).takeRetainedValue(); self?.apunta { $0.contesta = true }
            #if LAB
            fputs("red \(host) \(a) certificado \(Int(Date().timeIntervalSince(nace) * 1000)) ms\n", stderr)
            #endif
            // Si el sistema no puede poner la regla del nombre, no entra nadie: sin ella daría por bueno el certificado de otra web.
            guard SecTrustSetPolicies(t, SecPolicyCreateSSL(true, host as CFString)) == errSecSuccess else { self?.apunta { $0.falso = true }; return done(false) }
            SecTrustEvaluateAsyncWithError(t, cola) { _, ok, _ in
                if !ok { self?.apunta { $0.falso = true } }
                done(ok)
            }
        }, cola)
        // Después de todo lo anterior: se queda con una copia de las opciones.
        con = NWConnection(host: a, port: p, using: NWParameters(tls: tls, tcp: tcp))
        con.stateUpdateHandler = { [weak self] e in
            #if LAB
            fputs("red \(host) \(a) \(e) \(Int(Date().timeIntervalSince(nace) * 1000)) ms\n", stderr)
            #endif
            switch e {
            case .ready: self?.apunta { $0.lista = true }
            case .failed(let e), .waiting(let e): self?.apunta { $0.fallo = $0.falso ? -3 : Hilo.que(e) }
            case .cancelled: self?.apunta { $0.fin = true; if $0.fallo == 0 { $0.fallo = -4 } }
            default: break
            }
        }
        con.start(queue: DispatchQueue(label: "plume.hilo", target: cola))   // de una en una: los avisos, en orden
        hay.lock(); defer { hay.unlock() }
        // Ese rato es para llegar hasta allí, y otro tanto para que salude. Si ya ha contestado, mirar su certificado puede tardar más, sobre todo en un teléfono.
        let t = Date(timeIntervalSinceNow: Double(ms) / 500), tope = Date(timeIntervalSinceNow: Double(ms) / 1000 + 12)
        while !lista && fallo == 0 { if !hay.wait(until: contesta ? tope : t) && (!contesta || Date() >= tope) { fallo = -2 } }
        if !lista { con.cancel() }
    }
    var error: Int32 { hay.lock(); defer { hay.unlock() }; return lista ? 0 : fallo }
    private func apunta(_ f: (Hilo) -> Void) { hay.lock(); f(self); hay.broadcast(); hay.unlock() }
    /// Qué ha pasado: -2, se ha acabado el tiempo; -4, está pero no se entienden; -1, lo demás.
    private static func que(_ e: NWError) -> Int32 {
        switch e { case .tls: return -4; case .posix(.ETIMEDOUT): return -2; case .posix(.ECONNRESET), .posix(.ENOTCONN), .posix(.ECONNABORTED): return -4; default: return -1 }
    }
    func lee(_ b: UnsafeMutablePointer<UInt8>, _ n: Int, _ ms: Int32) -> Int32 {
        hay.lock(); defer { hay.unlock() }
        if llegado.isEmpty && !fin && !pedido {
            pedido = true
            con.receive(minimumIncompleteLength: 1, maximumLength: 1 << 18) { [weak self] d, _, ya, e in #if LAB
                if let e { fputs("red lee \(e)\n", stderr) }
                #endif
                self?.apunta { h in h.pedido = false; if let d { h.llegado.append(d) }; if ya || e != nil { h.fin = true } }
            }
        }
        let t = Date(timeIntervalSinceNow: Double(ms) / 1000)
        while llegado.isEmpty && !fin { if !hay.wait(until: t) { return -2 } }
        if llegado.isEmpty { return -1 }
        let k = min(n, llegado.count)
        llegado.copyBytes(to: b, count: k)
        llegado = Data(llegado.dropFirst(k))
        return Int32(k)
    }
    func escribe(_ b: UnsafePointer<UInt8>, _ n: Int) -> Int32 {
        let ya = DispatchSemaphore(value: 0); var mal = false
        con.send(content: Data(bytes: b, count: n), completion: .contentProcessed { e in mal = e != nil; ya.signal() })
        return ya.wait(timeout: .now() + 60) == .success && !mal ? 0 : -1
    }
    func corta() { con.cancel() }
}

private let puerta = NSLock()
private var hilos: [Int32: Hilo] = [:], ultimo: Int32 = 0
private func hilo(_ n: Int32) -> Hilo? { puerta.lock(); defer { puerta.unlock() }; return hilos[n] }

func abre(_ ip: UnsafePointer<UInt8>?, _ k: Int, _ puerto: Int32, _ host: UnsafePointer<UInt8>?, _ n: Int, _ ms: Int32) -> Int32 {
    guard let ip, let host, let h = Hilo(ip: Data(bytes: ip, count: k), puerto: puerto, de: String(decoding: UnsafeBufferPointer(start: host, count: n), as: UTF8.self), ms: ms) else { return -1 }
    if h.error != 0 { return h.error }
    puerta.lock(); defer { puerta.unlock() }
    ultimo = ultimo == .max ? 1 : ultimo + 1; hilos[ultimo] = h
    return ultimo
}
func lee(_ n: Int32, _ b: UnsafeMutablePointer<UInt8>?, _ k: Int, _ ms: Int32) -> Int32 { guard let b, let h = hilo(n) else { return -3 }; return h.lee(b, k, ms) }
func escribe(_ n: Int32, _ b: UnsafePointer<UInt8>?, _ k: Int) -> Int32 { guard let b, let h = hilo(n) else { return -1 }; return h.escribe(b, k) }
func corta(_ n: Int32) { puerta.lock(); let h = hilos.removeValue(forKey: n); puerta.unlock(); h?.corta() }
