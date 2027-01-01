// Los procesos de dentro del Mac: las webs, la red y el sonido. Cada uno se encierra en su caja y no sabe nada de ventanas.
@main enum Nido {
    static func main() {
        if CommandLine.arguments.contains("--red") { preparaRed() }
        plume_nido(CommandLine.argc, UnsafeRawPointer(CommandLine.unsafeArgv).assumingMemoryBound(to: UnsafePointer<CChar>?.self),
                   Calls(ask: { _, _, _, _ in }, show: { _, _, _, _, _, _, _ in }, main: { 0 }, open: abre, read: lee, write: escribe, cut: corta))
    }
}
