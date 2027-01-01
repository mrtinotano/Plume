package io.github.mrtinotano.plume;

import android.app.role.RoleManager;
import android.view.Surface;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.security.cert.CertificateException;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLPeerUnverifiedException;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/** El paso entre Android y el navegador (`android.rs` y `host.rs`): de allí vienen los números de lo que se pide y de lo que se cuenta. */
final class Nexo {
    static { System.loadLibrary("plume"); }
    private Nexo() {}

    static native void empieza(byte[] carpeta, byte[] programas, byte[] idioma, byte[] abrir, boolean privada);
    static native void avisa(int que, int a, int b, int c, float d, byte[] texto);
    static native void lienzo(Surface s, int ancho, int alto, float escala);

    /** El navegador pide algo a la ventana. Se hace luego, en el hilo de la ventana. */
    static int haz(int que, int n, byte[] texto) {
        Plume v = Plume.yo;
        if (v != null) v.runOnUiThread(() -> v.haz(que, n, new String(texto, java.nio.charset.StandardCharsets.UTF_8)));
        return 0;
    }

    static int predeterminado() {
        Plume v = Plume.yo;
        return v != null && v.getSystemService(RoleManager.class).isRoleHeld(RoleManager.ROLE_BROWSER) ? 1 : 0;
    }

    // ---------- conexiones cifradas: las de Android, con sus certificados ----------
    private static final ConcurrentHashMap<Integer, SSLSocket> ABIERTAS = new ConcurrentHashMap<>();
    private static final AtomicInteger ULTIMA = new AtomicInteger();

    /** Abre una y comprueba de quién es. Devuelve su número; -2: no contesta; -3: no es quien dice ser; -4: no se entienden; -1: no se llega. */
    static int abre(byte[] ip, int puerto, byte[] nombre, int espera) {
        Socket s = new Socket();
        try {
            String host = new String(nombre, java.nio.charset.StandardCharsets.UTF_8);
            s.setTcpNoDelay(true);
            s.connect(new InetSocketAddress(InetAddress.getByAddress(host, ip), puerto), espera);
        } catch (SocketTimeoutException e) { cierra(s); return -2; } catch (IOException | RuntimeException e) { cierra(s); return -1; }
        try {
            SSLSocket t = (SSLSocket) ((SSLSocketFactory) SSLSocketFactory.getDefault()).createSocket(s, new String(nombre, java.nio.charset.StandardCharsets.UTF_8), puerto, true);
            SSLParameters p = t.getSSLParameters();
            p.setEndpointIdentificationAlgorithm("HTTPS");   // sin esto, Android no mira si el certificado es de ese sitio
            p.setProtocols(new String[] {"TLSv1.3", "TLSv1.2"});
            p.setApplicationProtocols(new String[] {"http/1.1"});
            t.setSSLParameters(p);
            t.setSoTimeout(12000);
            t.startHandshake();
            int n = ULTIMA.incrementAndGet();
            ABIERTAS.put(n, t);
            return n;
        } catch (SSLPeerUnverifiedException e) { cierra(s); return -3; } catch (IOException | RuntimeException e) {
            cierra(s);
            for (Throwable c = e; c != null; c = c.getCause()) if (c instanceof CertificateException) return -3;
            return -4;
        }
    }

    /** Lo que haya: cuánto, -1 si el otro lado ha terminado, -2 si no llega nada en ese rato y -3 si se ha cortado. */
    static int lee(int n, byte[] b, int espera) {
        SSLSocket t = ABIERTAS.get(n);
        if (t == null) return -3;
        try {
            t.setSoTimeout(espera);
            InputStream i = t.getInputStream();
            return i.read(b);
        } catch (SocketTimeoutException e) { return -2; } catch (IOException | RuntimeException e) { return -3; }
    }

    static int escribe(int n, byte[] b) {
        SSLSocket t = ABIERTAS.get(n);
        if (t == null) return -3;
        try { t.getOutputStream().write(b); return 0; } catch (IOException | RuntimeException e) { return -3; }
    }

    static int corta(int n) { SSLSocket t = ABIERTAS.remove(n); if (t != null) cierra(t); return 0; }
    private static void cierra(Socket s) { try { s.close(); } catch (IOException | RuntimeException e) { /* ya lo estaba */ } }
}
