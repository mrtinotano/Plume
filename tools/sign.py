"""Signs a version, so that Plume can update itself and Android accepts it. One key for both; it stays on your computer, and its password is only asked here.

    python tools/sign.py new          makes the key (only once) and writes its public half in rust/src/datos/firma.txt
    python tools/sign.py FOLDER       signs the .apk in that folder and makes update.txt and the update-* files
    python tools/sign.py check FOLDER checks them, without the password

The key is plume.jks in Documents; --key FILE for another place. Keep a copy of it: without it there are no more updates, neither here nor on Android."""
import getpass, hashlib, os, re, shutil, subprocess, sys, tarfile, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent; ROOT = HERE.parent; PUBLIC = ROOT / "rust/src/datos/firma.txt"
arg = lambda n, d: Path(sys.argv[sys.argv.index(n) + 1]) if n in sys.argv else d
KEY = arg("--key", Path.home() / "Documents/plume.jks"); PUB = arg("--public", PUBLIC)
VERSION = re.search(r'^version = "([^"]+)"', (ROOT / "rust/Cargo.toml").read_text(encoding="utf8"), re.M)[1]


def run(*a): return subprocess.run([str(x) for x in a], check=True, stdout=subprocess.PIPE, text=True).stdout.strip()
def java(*a): return run("java", HERE / "Sign.java", KEY, *a)
def sha(f): return hashlib.sha256(f.read_bytes()).hexdigest()


def password(twice=False):
    p = os.environ.get("PLUME_PASS") or getpass.getpass("Password of the key: ")
    if twice and "PLUME_PASS" not in os.environ and p != getpass.getpass("Again: "): sys.exit("They are not the same.")
    if len(p) < 8: sys.exit("At least 8 characters.")
    os.environ["PLUME_PASS"] = p


def new():
    if KEY.exists(): password()
    else: password(True); run("keytool", "-genkeypair", "-keystore", KEY, "-storetype", "PKCS12", "-alias", "plume", "-keyalg", "RSA", "-keysize", "4096", "-validity", "10000", "-dname", "CN=Plume", "-storepass:env", "PLUME_PASS")
    PUB.write_text(java("key") + "\n"); print("Key:", KEY, "\nPublic half:", PUB, "\nKeep a copy of the key and remember its password.")


def good(text, sign):
    """The same check that Plume does."""
    n = int(PUB.read_text(), 16); k = (n.bit_length() + 7) // 8
    want = b"\0\1" + b"\xff" * (k - 54) + b"\0" + bytes.fromhex("3031300d060960864801650304020105000420") + hashlib.sha256(text).digest()
    return pow(int(sign, 16), 65537, n).to_bytes(k, "big") == want


def files(d):
    """Name of the system, file people download, file Plume takes."""
    return [("windows-x64", d / "Plume.zip", d / "update-windows-x64.zip"), *[(f"linux-{a}", d / f"Plume-{VERSION}-linux-{a}.tar.gz", d / f"update-linux-{a}.zip") for a in ("x64", "arm64")],
            ("macos", d / f"Plume-{VERSION}.dmg", d / "update-macos.zip"), ("android", d / f"Plume-{VERSION}.apk", d / "update-android.apk"), ("ios", d / f"Plume-{VERSION}.ipa", d / f"Plume-{VERSION}.ipa")]


def sign(d):
    lost = [f.name for _, f, _ in files(d) if not f.exists()] + [f.name for f in [d / "update-macos.zip"] if not f.exists()]
    if lost: sys.exit(f"Not in {d}: {', '.join(lost)}")
    password(); pub = java("key")
    if pub != PUB.read_text().strip(): sys.exit("This is not the key Plume was built with: nobody could update.")
    sdk = Path(os.environ.get("ANDROID_HOME") or Path(os.environ.get("LOCALAPPDATA", "")) / "Android/Sdk"); jar = max((sdk / "build-tools").glob("*/lib/apksigner.jar"))
    run("java", "-jar", jar, "sign", "--ks", KEY, "--ks-pass", "env:PLUME_PASS", d / f"Plume-{VERSION}.apk"); (d / f"Plume-{VERSION}.apk.idsig").unlink(missing_ok=True)
    for who, f, to in files(d):
        if who.startswith("linux"):
            with tarfile.open(f) as t: b = t.extractfile("Plume/plume").read()
            with zipfile.ZipFile(to, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z: z.writestr("Plume/plume", b)
        elif who in ("windows-x64", "android"): shutil.copyfile(f, to)
    text = f"plume {VERSION}\n" + "".join(f"{who} {to.name} {to.stat().st_size} {sha(to)}\n" for who, _, to in files(d)); paper = d / "update.txt"; paper.write_bytes(text.encode()); s = java("sign", paper); paper.write_bytes(f"{text}{s}\n".encode()); check(d)


def check(d):
    b = (d / "update.txt").read_bytes(); *text, s = b.decode().strip().split("\n"); t = ("\n".join(text) + "\n").encode(); assert good(t, s), "the signature is wrong"; assert text[0] == f"plume {VERSION}", text[0]
    for l in text[1:]:
        who, name, size, h = l.split(" "); f = d / name; assert f.stat().st_size == int(size) < 30 << 20 and sha(f) == h, name
        if f.suffix == ".zip": n = zipfile.ZipFile(f).namelist(); assert {"windows-x64": "Plume/Plume.exe", "macos": "Plume.app/Contents/MacOS/Plume"}.get(who, "Plume/plume") in n, name
    assert len(text) == 7; print("\n".join(text)); print("Signed and checked.")


if __name__ == "__main__":
    a = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not sys.argv[i - 1] in ("--key", "--public")]
    new() if a == ["new"] else check(Path(a[1])) if a[:1] == ["check"] else sign(Path(a[0])) if a else sys.exit(__doc__)
