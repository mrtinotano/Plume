#!/usr/bin/env python3
"""Builds Plume for Mac, iPhone and iPad without an Xcode project: rustc, swiftc and the tools that come with Xcode.

    python3 apple/build.py mac|ios|sim [--debug] [--sign IDENTITY] [--profile FILE.mobileprovision]

`sim` is the iPhone simulator. Without --sign, the Mac app is signed for this computer only and the iPhone one is not
signed at all: iOS will not run it until it is. With --sign, give the name of your certificate ("Developer ID
Application: …" for Mac, "Apple Development: …" or "Apple Distribution: …" for iPhone) and, for iPhone, the profile.

With the key of App Store Connect in $NOTARY ("--key FILE.p8 --key-id ID --issuer ID"), Apple notarizes the signed Mac app.
For iPhone, that key (it needs the Admin role) and $TEAM are enough: Apple keeps the certificate and makes the profile. The
.ipa is for TestFlight, and $TESTFLIGHT=1 sends it there.
"""
import datetime, os, plistlib, re, shlex, shutil, subprocess, sys, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent; ROOT = HERE.parent
what = next((a for a in sys.argv[1:] if a in ('mac', 'ios', 'sim')), None) or sys.exit(__doc__)
arg = lambda n: sys.argv[sys.argv.index(n) + 1] if n in sys.argv else None
debug, sign = '--debug' in sys.argv, arg('--sign'); lab = 'NAV_LAB' in os.environ
MAC = what == 'mac'; MIN = '12.0' if MAC else '17.0'; OUT = HERE / 'out' / what; ID = 'io.github.mrtinotano.plume'
SDK = {'mac': 'macosx', 'ios': 'iphoneos', 'sim': 'iphonesimulator'}[what]
# rustc target, swiftc target. The simulator only needs the architecture of this Mac.
ARCHS = {'mac': [('aarch64-apple-darwin', f'arm64-apple-macosx{MIN}'), ('x86_64-apple-darwin', f'x86_64-apple-macosx{MIN}')], 'ios': [('aarch64-apple-ios', f'arm64-apple-ios{MIN}')], 'sim': [('aarch64-apple-ios-sim', f'arm64-apple-ios{MIN}-simulator')]}[what]
if MAC and debug: ARCHS = ARCHS[:1]
version = re.search(r'^version = "([^"]+)"', (ROOT / 'rust/Cargo.toml').read_text(encoding='utf8'), re.M)[1]; code = str(sum(int(n) * k for n, k in zip(version.split('.'), (10000, 100, 1))))
LANGS = ['en', 'es', 'fr', 'de', 'it', 'pt', 'ru', 'ja', 'ko', 'zh-Hans', 'zh-Hant']


def run(*a, **k):
    r = subprocess.run([str(x) for x in a], **k)
    if r.returncode: sys.exit(f'failed: {" ".join(str(x) for x in a[:3])}')
    return r.stdout


sdk = run('xcrun', '--sdk', SDK, '--show-sdk-path', stdout=subprocess.PIPE, text=True).strip()


def build(rust, swift):
    """One architecture: the Rust side as a library and, over it, the Swift side."""
    d = OUT / rust; d.mkdir(parents=True, exist_ok=True); env = dict(os.environ, CARGO_PKG_VERSION=version, SDKROOT=sdk, **{'MACOSX_DEPLOYMENT_TARGET' if MAC else 'IPHONEOS_DEPLOYMENT_TARGET': MIN})
    how = ['-C', 'opt-level=2', '-C', 'codegen-units=64', '-C', f'incremental={d / "inc"}'] if debug else ['-C', 'opt-level=3', '-C', 'lto=fat', '-C', 'codegen-units=1', '-C', 'strip=symbols']
    lib = d / ('libplume.dylib' if MAC else 'libplume.a')
    run('rustc', '--edition', '2024', '--crate-name', 'plume', '--crate-type', 'cdylib' if MAC else 'staticlib', '--target', rust, *how, *(['-C', 'link-arg=-Wl,-install_name,@rpath/libplume.dylib'] if MAC else []), '-A', 'dead_code', '-o', lib, ROOT / 'rust/src/main.rs', env=env)
    flags = ['-sdk', sdk, '-target', swift, '-swift-version', '5', '-parse-as-library', '-import-objc-header', HERE / 'plume.h', '-L', d, '-lplume', *(['-Onone'] if debug else ['-O', '-wmo']), *(['-D', 'LAB'] if lab else [])]
    if MAC:
        flags += ['-Xlinker', '-rpath', '-Xlinker', '@executable_path/../Frameworks']
        run('xcrun', 'swiftc', *flags, '-module-name', 'nido', '-o', d / 'nido', HERE / 'Red.swift', HERE / 'nido.swift')
    run('xcrun', 'swiftc', *flags, '-module-name', 'Plume', '-framework', 'AudioToolbox', '-o', d / 'Plume', HERE / 'Comun.swift', HERE / 'Red.swift', HERE / ('Mac.swift' if MAC else 'iOS.swift'))
    for n in ('Plume', 'nido'):
        if (d / n).exists() and not debug: run('xcrun', 'strip', '-x', d / n)
    return d


def info():
    p = {'CFBundleName': 'Plume', 'CFBundleDisplayName': 'Plume', 'CFBundleIdentifier': ID, 'CFBundleExecutable': 'Plume', 'CFBundlePackageType': 'APPL', 'CFBundleInfoDictionaryVersion': '6.0', 'CFBundleShortVersionString': version, 'CFBundleVersion': code,
         'CFBundleDevelopmentRegion': 'en', 'CFBundleLocalizations': LANGS, 'CFBundleAllowMixedLocalizations': True, 'NSLocalNetworkUsageDescription': 'To open the pages of the devices in your home, when you visit one.', 'ITSAppUsesNonExemptEncryption': False}
    if MAC:
        p |= {'LSMinimumSystemVersion': MIN, 'NSHighResolutionCapable': True, 'NSPrincipalClass': 'NSApplication', 'NSSupportsAutomaticGraphicsSwitching': True, 'LSApplicationCategoryType': 'public.app-category.productivity', 'CFBundleIconFile': 'Plume',
              'CFBundleURLTypes': [{'CFBundleURLName': 'Web', 'CFBundleURLSchemes': ['http', 'https'], 'CFBundleTypeRole': 'Viewer'}],
              'CFBundleDocumentTypes': [{'CFBundleTypeName': n, 'LSItemContentTypes': t, 'CFBundleTypeRole': 'Viewer', 'LSHandlerRank': 'Alternate'} for n, t in (('HTML', ['public.html', 'public.xhtml']), ('PDF', ['com.adobe.pdf']))]}
    else:
        x = run('xcodebuild', '-version', '-sdk', SDK, stdout=subprocess.PIPE, text=True); at = lambda k: re.search(rf'^{k}: (.*)$', x, re.M)[1]; xc = run('xcodebuild', '-version', stdout=subprocess.PIPE, text=True).split(); major, minor, *_ = xc[1].split('.') + ['0']
        p |= {'DTPlatformName': SDK, 'DTPlatformVersion': at('SDKVersion'), 'DTPlatformBuild': at('ProductBuildVersion'), 'DTSDKName': SDK + at('SDKVersion'), 'DTSDKBuild': at('ProductBuildVersion'), 'DTXcode': f'{int(major):02}{minor}0', 'DTXcodeBuild': xc[-1], 'DTCompiler': 'com.apple.compilers.llvm.clang.1_0', 'BuildMachineOSBuild': run('sw_vers', '-buildVersion', stdout=subprocess.PIPE, text=True).strip()}
        p |= {'MinimumOSVersion': MIN, 'UIDeviceFamily': [1, 2], 'LSRequiresIPhoneOS': True, 'CFBundleSupportedPlatforms': ['iPhoneOS' if what == 'ios' else 'iPhoneSimulator'], 'UILaunchScreen': {'UIColorName': 'fondo'}, 'UIRequiredDeviceCapabilities': ['arm64'],
              'UIApplicationSceneManifest': {'UIApplicationSupportsMultipleScenes': False, 'UISceneConfigurations': {}}, 'UIApplicationSupportsIndirectInputEvents': True, 'UIFileSharingEnabled': True, 'LSSupportsOpeningDocumentsInPlace': True,
              'UISupportedInterfaceOrientations': [f'UIInterfaceOrientation{o}' for o in ('Portrait', 'PortraitUpsideDown', 'LandscapeLeft', 'LandscapeRight')], 'NSFaceIDUsageDescription': 'To show your saved passwords only to you.'}
    return p


def icons(to):
    """The icon, and on iPhone the background of the first instant."""
    if MAC:
        s = OUT / 'Plume.iconset'; s.mkdir(exist_ok=True)
        for n in (16, 32, 128, 256, 512):
            for k in (1, 2): run('sips', '-z', n * k, n * k, HERE / 'icono_mac.png', '--out', s / f'icon_{n}x{n}{"@2x" if k == 2 else ""}.png', stdout=subprocess.DEVNULL)
        run('iconutil', '-c', 'icns', s, '-o', to / 'Plume.icns'); return {}
    a = OUT / 'Assets.xcassets'; shutil.rmtree(a, ignore_errors=True); i = a / 'AppIcon.appiconset'; i.mkdir(parents=True); c = a / 'fondo.colorset'; c.mkdir(); who = '"info":{"author":"xcode","version":1}'
    shutil.copy(HERE / 'icono_ios.png', i / 'i.png'); (a / 'Contents.json').write_text('{%s}' % who); (i / 'Contents.json').write_text('{"images":[{"filename":"i.png","idiom":"universal","platform":"ios","size":"1024x1024"}],%s}' % who)
    (c / 'Contents.json').write_text('{"colors":[{"idiom":"universal","color":{"color-space":"srgb","components":{"red":"0x1B","green":"0x1C","blue":"0x1F","alpha":"1.000"}}}],%s}' % who)
    part = OUT / 'icon.plist'; run('xcrun', 'actool', a, '--compile', to, '--platform', SDK, '--minimum-deployment-target', MIN, '--app-icon', 'AppIcon', '--target-device', 'iphone', '--target-device', 'ipad', '--output-partial-info-plist', part, stdout=subprocess.DEVNULL); return plistlib.loads(part.read_bytes())


def notarize(f):
    """Apple looks at it and the answer is stapled to it, so that a Mac without internet trusts it too."""
    if MAC and 'NOTARY' in os.environ: run('codesign', '--force', '--timestamp', '--sign', sign, f); run('xcrun', 'notarytool', 'submit', f, *shlex.split(os.environ['NOTARY']), '--wait'); [run('xcrun', 'stapler', 'staple', x) for x in (f, app)]


def export(ipa):
    """Signs the iPhone app with the certificate that Apple keeps, the way Xcode does: from an archive."""
    a = OUT / 'Plume.xcarchive'; shutil.rmtree(a, ignore_errors=True); (a / 'Products/Applications').mkdir(parents=True); run('ditto', app, a / 'Products/Applications/Plume.app'); key = dict(zip(*[iter(shlex.split(os.environ.get('NOTARY', '')))] * 2)); who = ['-authenticationKeyPath', key['--key'], '-authenticationKeyID', key['--key-id'], '-authenticationKeyIssuerID', key['--issuer']] if key else []; to = OUT / 'export'; shutil.rmtree(to, ignore_errors=True)
    (a / 'Info.plist').write_bytes(plistlib.dumps({'ArchiveVersion': 2, 'CreationDate': datetime.datetime.now(), 'Name': 'Plume', 'SchemeName': 'Plume', 'ApplicationProperties': {'ApplicationPath': 'Applications/Plume.app', 'Architectures': ['arm64'], 'CFBundleIdentifier': ID, 'CFBundleShortVersionString': version, 'CFBundleVersion': code, 'SigningIdentity': '', 'Team': os.environ['TEAM']}}))
    o = OUT / 'export.plist'; o.write_bytes(plistlib.dumps({'method': 'app-store-connect', 'destination': 'upload' if os.environ.get('TESTFLIGHT') else 'export', 'signingStyle': 'automatic', 'teamID': os.environ['TEAM'], 'testFlightInternalTestingOnly': True, 'manageAppVersionAndBuildNumber': False}))
    run('xcodebuild', '-exportArchive', '-archivePath', a, '-exportPath', to, '-exportOptionsPlist', o, '-allowProvisioningUpdates', *who)
    if not os.environ.get('TESTFLIGHT'): shutil.copy(next(to.glob('*.ipa')), ipa)


def seal(app):
    if MAC:
        hard = ['--options', 'runtime', '--timestamp'] if sign else []
        for f in (app / 'Contents/Frameworks/libplume.dylib', app / 'Contents/MacOS/nido', app): run('codesign', '--force', *hard, '--sign', sign or '-', *(['--identifier', f'{ID}.nido'] if f.name == 'nido' else []), f)
        return
    if what == 'sim': return run('codesign', '--force', '--sign', '-', app)
    if not sign: return
    prof = Path(arg('--profile')); shutil.copy(prof, app / 'embedded.mobileprovision'); d = plistlib.loads(run('security', 'cms', '-D', '-i', prof, stdout=subprocess.PIPE)); e = OUT / 'rights.plist'; e.write_bytes(plistlib.dumps(d['Entitlements'])); run('codesign', '--force', '--sign', sign, '--entitlements', e, '--timestamp=none', app)


dirs = [build(*a) for a in ARCHS]; app = OUT / 'Plume.app'; shutil.rmtree(app, ignore_errors=True)
home = app / 'Contents' if MAC else app; bins, res = (home / 'MacOS', home / 'Resources') if MAC else (app, app)
for p in (bins, res, home / 'Frameworks') if MAC else (app,): p.mkdir(parents=True, exist_ok=True)
for n, to in [('Plume', bins), *([('nido', bins), ('libplume.dylib', home / 'Frameworks')] if MAC else [])]: run('lipo', '-create', *[d / n for d in dirs], '-output', to / n)
if MAC:
    for l in LANGS: (res / f'{l}.lproj').mkdir(); (res / f'{l}.lproj/InfoPlist.strings').write_text('/* */\n')
(home / 'Info.plist').write_bytes(plistlib.dumps(info() | icons(res))); (home / 'PkgInfo').write_text('APPL????'); seal(app)
if MAC:
    dmg = OUT / f'Plume-{version}.dmg'; tray = OUT / 'dmg'; shutil.rmtree(tray, ignore_errors=True); tray.mkdir(); run('ditto', app, tray / 'Plume.app'); (tray / 'Applications').symlink_to('/Applications')
    run('hdiutil', 'create', '-quiet', '-ov', '-volname', 'Plume', '-srcfolder', tray, '-format', 'ULFO', dmg); notarize(dmg); print(dmg, dmg.stat().st_size)
    # the one Plume takes to update itself: a zip it can read, which has no links or modes
    with zipfile.ZipFile(OUT / 'update-macos.zip', 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z: [z.write(f, f.relative_to(OUT)) for f in sorted(app.rglob('*')) if f.is_file()]
elif what == 'ios':
    box = OUT / 'Payload'; shutil.rmtree(box, ignore_errors=True); box.mkdir(); run('ditto', app, box / 'Plume.app'); ipa = OUT / f'Plume-{version}.ipa'; ipa.unlink(missing_ok=True); run('ditto', '-c', '-k', '--keepParent', box, ipa); print(ipa, ipa.stat().st_size)
    if 'TEAM' in os.environ: export(OUT / f'Plume-{version}-signed.ipa')
print(app, sum(f.stat().st_size for f in app.rglob('*') if f.is_file()))
