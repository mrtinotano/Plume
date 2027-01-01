// Qué le hace falta a la caja de internet para que el sistema pueda poner la regla del nombre del certificado.
import Foundation
import Security
@_silgen_name("sandbox_init") private func enjaula(_ p: UnsafePointer<CChar>, _ como: UInt64, _ e: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?) -> Int32
@main struct Politica {
    static func main() {
        let a = CommandLine.arguments; if a[1] == "antes" { print("antes:", SecPolicyCopyProperties(SecPolicyCreateSSL(true, "a.example" as CFString)) as Any) }
        let d = FileHandle.standardInput.readDataToEndOfFile(); let r = enjaula(a[2], 0, nil)
        let q: SecPolicy? = SecPolicyCreateSSL(true, "example.org" as CFString); let nula = unsafeBitCast(q, to: Int.self) == 0
        var t: SecTrust?; var e = Int32(-1); if !nula, let c = SecCertificateCreateWithData(nil, d as CFData) { e = SecTrustCreateWithCertificates(c, q!, &t) }
        print(a[1], a.count > 3 ? a[3] : "", "caja", r, "regla", nula ? "NO" : "sí", e); exit(0)
    }
}
