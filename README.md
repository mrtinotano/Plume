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
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/github/downloads/mrtinotano/Plume/total?style=flat-square&color=4a4a4a" alt="downloads"></a>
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
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Download for Windows</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/">Website</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Report a problem</a> ·
  <a href="https://ko-fi.com/adriamartin">Donate</a>
</p>

<p align="center">
  <img src="docs/img/en.png" width="820" alt="Plume showing its new tab page">
</p>

## What it brings
- **Its own engine.** HTML, CSS, JavaScript, WebAssembly, 3D graphics, video and sound, all written from scratch. No Chromium, no Gecko, no WebKit and no third-party libraries: just Rust and what Windows already has.
- **Fast and small.** It opens in about a tenth of a second and uses about 9 MB of memory with an empty tab. Background tabs go to sleep to free memory.
- **Ads out.** The blocker is built in and uses the EasyList lists. Turn it off for a site with one click on the shield.
- **Every site in its own box.** Each site and each extension runs in a separate process with no access to your files, and the network and the graphics card have their own.
- **It tells no one.** No telemetry, no accounts and no servers of its own. History, sessions and passwords stay on your PC, encrypted with your Windows account. Passwords can have a master password too.
- **Extensions.** Loads Manifest V2 and V3 extensions from a folder. Not every API is there yet, so some won't work.
- **Everyday things.** PDF viewer, printing, downloads, saved passwords, private windows, favorites, session restore, dark theme, zoom per site and importing from another browser.
- **In your language.** The browser speaks 11 languages and follows the one in Windows, or the one you choose.

## Install
1. Download [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) and unzip it in a folder of your own, for example inside Documents.
2. Open `Plume.exe`. There is nothing to install.
3. In Settings you can create shortcuts and make it your default browser.

The program is not digitally signed, so Windows may warn you the first time. Download it only from this repository: each release lists the SHA-256 of its file so you can check it.

## In numbers
| | |
|---|---|
| Time to open | 0.1 s |
| Memory, empty tab | 9 MB |
| Memory, a Wikipedia article | 48 MB |
| Memory, ten tabs | 227 MB |

Measured on one desktop PC with Windows 11, adding up the private memory of all of Plume's processes. Yours will vary.

## What it can't do yet
- Only Windows, 64-bit. It is tested on Windows 11. The engine also passes its tests on Linux, but there is no window there yet, and nothing for macOS, Android or iOS.
- No copy-protected video (Netflix and similar) and no video calls.
- YouTube videos can stop after about 45 seconds.
- Some sites look different or have parts that don't work. If you find one, open an issue.
- It is young and no outside team has audited its security.

## For developers
With Rust installed, this builds `Plume.exe` next to the `listas` and `extensiones` folders. There are no dependencies to download. The code comments are in Spanish.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Support
Plume is free and has no ads. If you like it and want to thank the work, you can [buy me a coffee on Ko-fi](https://ko-fi.com/adriamartin). Thank you!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
