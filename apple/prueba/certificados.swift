// Las conexiones cifradas de verdad (Red.swift) contra certificados malos, que tienen que salir rechazados, y buenos, que tienen que entrar.
// Con la caja del proceso de internet como argumento (caja.py), se mete antes en ella.
import Foundation
import Network
import Security

private func donde(_ h: String) -> Data? {
    var q = addrinfo(), l: UnsafeMutablePointer<addrinfo>?; q.ai_family = AF_INET; q.ai_socktype = SOCK_STREAM
    guard getaddrinfo(h, nil, &q, &l) == 0, let a = l?.pointee.ai_addr else { return nil }; defer { freeaddrinfo(l) }
    return a.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { withUnsafeBytes(of: $0.pointee.sin_addr) { Data($0) } }
}
private func prueba(_ servidor: String, _ nombre: String) -> Int32 {
    guard let ip = donde(servidor) else { return -99 }; let n = Array(nombre.utf8)
    let r = ip.withUnsafeBytes { abre($0.bindMemory(to: UInt8.self).baseAddress, ip.count, 443, n, n.count, 15000) }; if r > 0 { corta(r); return 0 }; return r
}
@_silgen_name("sandbox_init") private func enjaula(_ p: UnsafePointer<CChar>, _ como: UInt64, _ e: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?) -> Int32
/// Qué responde el sistema según cómo se le pregunte.
private func detalle(_ servidor: String, _ nombre: String) {
    guard let ip = donde(servidor), let v = IPv4Address(ip) else { return }
    let tls = NWProtocolTLS.Options(), ya = DispatchSemaphore(value: 0), q = DispatchQueue(label: "detalle"); sec_protocol_options_set_tls_server_name(tls.securityProtocolOptions, nombre)
    sec_protocol_options_set_verify_block(tls.securityProtocolOptions, { _, t, done in
        let t = sec_trust_copy_ref(t).takeRetainedValue(); var e: CFError?, p: CFArray?
        SecTrustCopyPolicies(t, &p); print("   traía:", (p as? [SecPolicy] ?? []).map { SecPolicyCopyProperties($0) as Any })
        print("   tal cual:", SecTrustEvaluateWithError(t, &e), e.map { CFErrorCopyDescription($0) as String } ?? ""); e = nil
        print("   poner el nombre:", SecTrustSetPolicies(t, SecPolicyCreateSSL(true, nombre as CFString)), "y comprobar:", SecTrustEvaluateWithError(t, &e), e.map { CFErrorCopyDescription($0) as String } ?? ""); e = nil
        var n: SecTrust?; if let c = SecTrustCopyCertificateChain(t) { print("   cadena:", (c as? [SecCertificate] ?? []).map { SecCertificateCopySubjectSummary($0) as String? ?? "?" }); SecTrustCreateWithCertificates(c, SecPolicyCreateSSL(true, nombre as CFString), &n) }
        if let n { print("   de cero:", SecTrustEvaluateWithError(n, &e), e.map { CFErrorCopyDescription($0) as String } ?? "") }
        done(false); ya.signal()
    }, q)
    let c = NWConnection(host: .ipv4(v), port: 443, using: NWParameters(tls: tls)); c.start(queue: q); _ = ya.wait(timeout: .now() + 15); c.cancel()
}
@main struct Certificados {
    static func main() {
        if CommandLine.arguments.count > 1 { let r = enjaula(CommandLine.arguments[1], 0, nil); print("en la caja de Plume:", r); if r != 0 { exit(2) } }
        var mal = 0
        for (s, n, q) in [("example.org", "example.org", 0), ("es.wikipedia.org", "es.wikipedia.org", 0), ("sha256.badssl.com", "sha256.badssl.com", 0), ("es.wikipedia.org", "example.org", -3), ("sha256.badssl.com", "example.org", -3), ("wrong.host.badssl.com", "wrong.host.badssl.com", -3), ("expired.badssl.com", "expired.badssl.com", -3), ("self-signed.badssl.com", "self-signed.badssl.com", -3), ("untrusted-root.badssl.com", "untrusted-root.badssl.com", -3)] as [(String, String, Int32)] {
            let r = prueba(s, n); print(r == q ? "bien" : "MAL ", s, "como", n, r); if r != q { mal += 1; detalle(s, n) }
        }
        exit(mal == 0 ? 0 : 1)
    }
}
