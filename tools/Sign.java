import java.io.FileInputStream;
import java.math.BigInteger;
import java.nio.file.*;
import java.security.*;
import java.security.interfaces.RSAPublicKey;
import java.util.HexFormat;

/** What tools/sign.py needs from the key: `key` prints its public half; `sign FILE`, the signature of that file (RSA, SHA-256). The password comes in PLUME_PASS. */
class Sign {
    public static void main(String[] a) throws Exception {
        char[] pass = System.getenv("PLUME_PASS").toCharArray(); KeyStore k = KeyStore.getInstance("PKCS12"); try (var f = new FileInputStream(a[0])) { k.load(f, pass); } String who = k.aliases().nextElement(); HexFormat hex = HexFormat.of();
        if (a[1].equals("key")) { BigInteger n = ((RSAPublicKey) k.getCertificate(who).getPublicKey()).getModulus(); byte[] b = n.toByteArray(); System.out.println(hex.formatHex(b, b[0] == 0 ? 1 : 0, b.length)); return; }
        Signature s = Signature.getInstance("SHA256withRSA"); s.initSign((PrivateKey) k.getKey(who, pass)); s.update(Files.readAllBytes(Path.of(a[2]))); System.out.println(hex.formatHex(s.sign()));
    }
}
