#!/usr/bin/env python3
"""Builds the Android app without Gradle: rustc, javac and the tools of the Android SDK.

    python android/build.py [--debug] [--abi arm64-v8a,x86_64] [--aab] [--key file.jks]

Needs ANDROID_HOME, ANDROID_NDK_HOME and JAVA_HOME (or the tools in PATH). Without --key it signs with the debug key,
which is fine to try it on your own phone. With --key, apksigner asks for the password. For Google Play use --aab
(BUNDLETOOL must point to bundletool.jar) and sign the bundle with `jarsigner`.
"""
import os, re, shutil, subprocess, sys, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent; ROOT = HERE.parent; OUT = HERE / 'out'
ABIS = {'arm64-v8a': 'aarch64-linux-android', 'x86_64': 'x86_64-linux-android'}; API = 30; WIN = os.name == 'nt'
arg = lambda n, d=None: sys.argv[sys.argv.index(n) + 1] if n in sys.argv else d
debug = '--debug' in sys.argv; abis = arg('--abi', ','.join(ABIS)).split(',')
sdk = Path(os.environ.get('ANDROID_HOME') or Path.home() / 'AppData/Local/Android/Sdk'); tools = max((sdk / 'build-tools').glob('[0-9]*.[0-9]*.[0-9]')); jar = max((sdk / 'platforms').glob('android-*'), key=lambda p: int(re.sub(r'\D', '', p.name.split('.')[0]) or 0)) / 'android.jar'
ndk = Path(os.environ['ANDROID_NDK_HOME']); host = next((ndk / 'toolchains/llvm/prebuilt').iterdir()); clang = host / ('bin/clang.exe' if WIN else 'bin/clang')
java = lambda n: str(Path(os.environ['JAVA_HOME']) / 'bin' / n) if 'JAVA_HOME' in os.environ else n
tool = lambda n, bat='.bat': str(tools / (n + (bat if WIN else '')))
version = re.search(r'^version = "([^"]+)"', (ROOT / 'rust/Cargo.toml').read_text(encoding='utf8'), re.M)[1]; code = sum(int(n) * k for n, k in zip(version.split('.'), (10000, 100, 1)))


def run(*a, **k):
    r = subprocess.run([str(x) for x in a], **k)
    if r.returncode: sys.exit(f'failed: {Path(str(a[0])).name}')


def native(abi):
    lib = OUT / 'lib' / abi; lib.mkdir(parents=True, exist_ok=True); t = ABIS[abi]; env = dict(os.environ, CARGO_PKG_VERSION=version)
    link = ['-C', f'linker={clang}', '-C', f'link-arg=--target={t}{API}', '-C', 'link-arg=-Wl,-z,max-page-size=16384']
    how = ['-C', 'opt-level=2', '-C', 'codegen-units=64', '-C', f'incremental={OUT / "inc" / abi}', '-C', 'strip=symbols'] if debug else ['-C', 'opt-level=3', '-C', 'lto=fat', '-C', 'codegen-units=1', '-C', 'strip=symbols']
    run('rustc', '--edition', '2024', '--crate-name', 'plume', '--crate-type', 'cdylib', '--target', t, *how, *link, '--remap-path-prefix', f'{ROOT}=.', '-C', 'link-arg=-Wl,-soname,libplume.so', '-A', 'dead_code', '-o', lib / 'libplume.so', ROOT / 'rust/src/main.rs', env=env)
    run('rustc', '--edition', '2024', '--crate-name', 'nido', '--target', t, '-C', 'panic=abort', '-C', 'opt-level=s', '-C', 'strip=symbols', *link, '-L', lib, '-l', 'dylib=plume', '-C', 'link-arg=-lc', '-C', 'link-arg=-Wl,-rpath,$ORIGIN', '-o', lib / 'libnido.so', HERE / 'nido.rs')


def pack(proto):
    m = OUT / 'AndroidManifest.xml'; t = (HERE / 'AndroidManifest.xml').read_text(encoding='utf8'); net = '<uses-permission android:name="android.permission.INTERNET"/>'; assert net in t
    # the one people download can update itself; the one in a store is updated by the store, and may not ask for this
    m.write_text(t if proto else t.replace(net, net + net.replace('INTERNET', 'REQUEST_INSTALL_PACKAGES')), encoding='utf8')
    z = OUT / 'res.zip'; base = OUT / ('base.pb.apk' if proto else 'base.apk'); run(tool('aapt2', '.exe'), 'compile', '--dir', HERE / 'res', '-o', z)
    run(tool('aapt2', '.exe'), 'link', *(['--proto-format', '--exclude-sources'] if proto else []), '-I', jar, '--manifest', m, '--version-code', code, '--version-name', version, *(['--debug-mode'] if debug else []), '--auto-add-overlay', '-o', base, z); return base


def main():
    if '--java' not in sys.argv:
        for a in abis: native(a)
    shutil.rmtree(OUT / 'classes', ignore_errors=True); (OUT / 'classes').mkdir(parents=True)
    run(java('javac'), '-Xlint:-options', '-encoding', 'UTF-8', '-source', '17', '-target', '17', '-cp', jar, '-d', OUT / 'classes', *HERE.glob('java/**/*.java'))
    run(java('java'), '-cp', tools / 'lib/d8.jar', 'com.android.tools.r8.D8', '--release', '--min-api', API, '--lib', jar, '--output', OUT, *OUT.glob('classes/**/*.class'))
    libs = [(a, f) for a in abis for f in (OUT / 'lib' / a).glob('*.so')]; apk = OUT / f'Plume-{version}.apk'; raw = OUT / 'raw.apk'; shutil.copy(pack(False), raw)
    with zipfile.ZipFile(raw, 'a', zipfile.ZIP_DEFLATED) as z:
        z.write(OUT / 'classes.dex', 'classes.dex')
        for a, f in libs: z.write(f, f'lib/{a}/{f.name}')
    run(tool('zipalign', '.exe'), '-f', '-P', '16', '4', raw, apk); key = arg('--key'); mine = ['--ks', key] if key else ['--ks', Path.home() / '.android/debug.keystore', '--ks-pass', 'pass:android']
    run(java('java'), '-jar', tools / 'lib/apksigner.jar', 'sign', *mine, apk); print(apk, apk.stat().st_size)
    if '--aab' in sys.argv:
        m = OUT / 'base.zip'; aab = OUT / f'Plume-{version}.aab'; aab.unlink(missing_ok=True)
        with zipfile.ZipFile(pack(True)) as i, zipfile.ZipFile(m, 'w', zipfile.ZIP_DEFLATED) as o:
            for n in i.namelist(): o.writestr('manifest/AndroidManifest.xml' if n == 'AndroidManifest.xml' else n, i.read(n))
            o.write(OUT / 'classes.dex', 'dex/classes.dex')
            for a, f in libs: o.write(f, f'lib/{a}/{f.name}')
        run(java('java'), '-jar', os.environ['BUNDLETOOL'], 'build-bundle', f'--modules={m}', f'--output={aab}'); print(aab, aab.stat().st_size)


main()
