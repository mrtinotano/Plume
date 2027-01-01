"""Tries the whole update on Mac or Linux: an old Plume, a server of its own with a new one, and a key made for the occasion.
Plume answers its own notes ($NAV_SI), so it has to be a lab build (NAV_LAB=1).

    python3 tools/try_update.py apple/out/mac/Plume.app | path/to/plume"""
import functools, hashlib, http.server, os, shutil, subprocess, sys, tempfile, threading, time, zipfile
from pathlib import Path

was = Path(sys.argv[1]).resolve(); mac = was.suffix == ".app"; T = Path(tempfile.mkdtemp()).resolve(); web = T / "web"; web.mkdir(); app = T / was.name; who = "macos" if mac else "linux-arm64" if os.uname().machine == "aarch64" else "linux-x64"
run = lambda *a, **k: subprocess.run([str(x) for x in a], check=True, stdout=subprocess.PIPE, **k).stdout
copy = lambda a, b: run("ditto", a, b) if mac else shutil.copy2(a, b)
key, pub = T / "key.pem", None; run("openssl", "genrsa", "-out", key, "4096", stderr=subprocess.DEVNULL); pub = run("openssl", "rsa", "-in", key, "-noout", "-modulus", stderr=subprocess.DEVNULL).decode().strip().split("=")[1].lower()
mark = app / "Contents/Resources/new.txt" if mac else app; inside = (lambda: mark.exists()) if mac else (lambda: app.exists() and app.read_bytes().endswith(b"new one"))


def offer(v, spoil=False):
    """Leaves in the server a new version and the paper that announces it."""
    z = web / f"update-{who}.zip"; n = T / "new" / was.name; shutil.rmtree(T / "new", ignore_errors=True); n.parent.mkdir(); copy(was, n)
    with zipfile.ZipFile(z, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as w:
        if mac: (n / "Contents/Resources/new.txt").write_text("new one"); run("codesign", "--force", "--sign", "-", n, stderr=subprocess.DEVNULL); [w.write(f, f.relative_to(n.parent)) for f in sorted(n.rglob("*")) if f.is_file()]
        else: w.writestr("Plume/plume", n.read_bytes() + b"new one")
    b = z.read_bytes(); t = f"plume {v}\n{who} {z.name} {len(b)} {hashlib.sha256(b).hexdigest()}\n".encode(); (T / "t").write_bytes(t); (web / "update.txt").write_bytes(t + run("openssl", "dgst", "-sha256", "-sign", key, T / "t").hex().encode() + b"\n")
    if spoil: z.write_bytes(b[:-1] + b"x")


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a): pass


def mine():
    """The Plumes opened from here."""
    l = run("ps", "-axo", "pid,args").decode().split("\n"); return [x for x in l if str(app) in x and "try_update" not in x]


def go(say, want, secs):
    (T / "home").mkdir(exist_ok=True); p = subprocess.Popen([str(app / "Contents/MacOS/Plume" if mac else app), f"http://127.0.0.1:{srv.server_address[1]}/t.html"], env=dict(os.environ, NAV_SI="1", NAV_MUDO="1", NAV_LLAVE=pub, NAV_NUEVA=f"http://127.0.0.1:{srv.server_address[1]}/", NAV_CARPETA=str(T / "home"), XDG_DATA_HOME=str(T / "home"), XDG_CONFIG_HOME=str(T / "home")))
    for _ in range(secs * 10):
        if p.poll() is not None: break
        time.sleep(.1)
    time.sleep(3); out, new, left = p.poll(), inside(), mine(); print(f"{say}: closed {out is not None}, new {new}, open now {len(left)}", *left, sep="\n  ", flush=True)
    for x in left: subprocess.run(["kill", x.split()[0]])
    p.wait(20); time.sleep(1); assert (out is not None, new, bool(left)) == want, say


(web / "t.html").write_text("<title>t</title><p id=p>0</p><script>setInterval(() => p.textContent++, 200)</script>"); srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=web)); threading.Thread(target=srv.serve_forever, daemon=True).start()
try:
    copy(was, app); offer("99.0.0", True); go("a spoiled file", (False, False, True), 12); shutil.rmtree(T / "home")
    offer("99.0.0"); go("a good one", (True, True, True), 40)
    if mac: run("codesign", "--verify", "--deep", "--strict", app)
    print("It updates itself.")
finally: [subprocess.run(["kill", x.split()[0]]) for x in mine()]; shutil.rmtree(T, ignore_errors=True)
