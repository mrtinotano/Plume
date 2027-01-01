<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>A web browser as light as a feather.</b><br>
  Its own engine, written from scratch in Rust. No Chromium, no telemetry, ad blocker included.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Website"></a>
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><img src="https://img.shields.io/github/v/release/mrtinotano/Plume?style=flat-square&color=7a5cff" alt="release"></a>
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmrtinotano.github.io%2FPlume%2Fdownloads.json&style=flat-square" alt="downloads"></a>
  <img src="https://img.shields.io/badge/languages-11-4a4a4a?style=flat-square" alt="11">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/mrtinotano/Plume?style=flat-square&color=4a4a4a" alt="MIT"></a>
  <a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center">
  <b>English</b> ·
  <a href="readme/README.es.md">Español</a> ·
  <a href="readme/README.fr.md">Français</a> ·
  <a href="readme/README.de.md">Deutsch</a> ·
  <a href="readme/README.it.md">Italiano</a> ·
  <a href="readme/README.pt.md">Português (Brasil)</a> ·
  <a href="readme/README.ru.md">Русский</a> ·
  <a href="readme/README.ja.md">日本語</a> ·
  <a href="readme/README.ko.md">한국어</a> ·
  <a href="readme/README.zh.md">简体中文</a> ·
  <a href="readme/README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Download</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/">Website</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Report a problem</a> ·
  <a href="https://ko-fi.com/adriamartin">Donate</a>
</p>

<p align="center">
  <img src="docs/img/en.png" width="820" alt="Plume showing its new tab page">
</p>

## What it brings
- **Its own engine.** HTML, CSS, JavaScript, WebAssembly, 3D graphics, video and sound, all written from scratch. No Chromium, no Gecko, no WebKit and no third-party libraries: just Rust and what each system already has.
- **Fast and small.** On Windows, it opens in about a tenth of a second and uses about 9 MB of memory with an empty tab. Background tabs go to sleep to free memory.
- **Ads out.** The blocker is built in and uses the EasyList lists. Turn it off for a site with one click on the shield.
- **Every site in its own box.** Each site runs in a separate process with no access to your files. iPhone and iPad are the exception: there, all of Plume runs in a single process.
- **It tells no one.** No telemetry, no accounts and no servers of its own. History, sessions and passwords stay on your device, encrypted.
- **Extensions.** Loads Manifest V2 and V3 extensions: from a folder or, on phones and Mac, from their .zip or .crx file. Not every API is there yet, so some won't work.
- **Everyday things.** PDF viewer, printing, downloads, saved passwords, private windows, favorites, session restore, dark theme, zoom per site and importing from another browser.
- **In your language.** The browser speaks 11 languages and follows the one in your system, or the one you choose.

## Install
- **Windows**: download [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest), unzip it in a folder of your own, for example inside Documents, and open `Plume.exe`. There is nothing to install.
- **Mac** (macOS 12 or later): open the [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) file and drag Plume to Applications.
- **Linux** (Ubuntu 22.04, Debian 12 or as recent, on Intel, AMD or ARM): unpack the [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) file and open `plume`.
- **Android** (11 or later): open the [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) file on the phone and allow installing it.
- **iPhone and iPad** (iOS 17 or later): it is not in the App Store, but a free Apple Account is enough to put the [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) file on your own device, with a program such as AltStore or Sideloadly that signs it for you. Apple makes you renew it every 7 days, or once a year with a paid developer account. It has not been tried on a real iPhone yet.

Plume tells you when there is a new version: say yes and it downloads it, checks that it is genuine and installs it, keeping your tabs, passwords and settings. On iPhone and iPad it only tells you. To know, it asks GitHub once a day; you can turn that off in Settings.

In Settings you can make it your default browser, except on iPhone and iPad. The Mac app is signed and notarized by Apple. On Windows and Android the system may warn you the first time. Download Plume only from this repository: each release lists the SHA-256 of its files so you can check them.

## In numbers
| | |
|---|---|
| Time to open | 0.1 s |
| Memory, empty tab | 9 MB |
| Memory, a Wikipedia article | 48 MB |
| Memory, ten tabs | 227 MB |

Measured on one desktop PC with Windows 11, adding up the private memory of all of Plume's processes. Yours will vary.

## What it can't do yet
- On Mac, Linux, Android and iPhone it is brand new: it has been tried on virtual machines, an emulator and a simulator, not on many real devices. There the processor draws the 3D graphics, so heavy games run slowly.
- No copy-protected video (Netflix and similar) and no video calls.
- YouTube videos can stop after about 45 seconds.
- Some sites look different or have parts that don't work. If you find one, open an issue.
- It is young and no outside team has audited its security.

## For developers
With Rust installed, this builds `Plume.exe` next to the `listas` and `extensiones` folders. For Linux, run `cargo build --release` in `rust`; for Mac, iPhone and Android, `apple/build.py` and `android/build.py`. There are no dependencies to download. The code comments are in Spanish.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Support
Plume is free and has no ads. If you like it and want to thank the work, you can [buy me a coffee on Ko-fi](https://ko-fi.com/adriamartin). Thank you!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
