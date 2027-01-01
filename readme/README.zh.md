<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>轻如羽毛的浏览器。</b><br>
  自有引擎，用 Rust 从零编写。没有 Chromium，没有遥测，内置广告拦截器。
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/zh/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="网站"></a>
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><img src="https://img.shields.io/github/v/release/mrtinotano/Plume?style=flat-square&color=7a5cff" alt="release"></a>
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmrtinotano.github.io%2FPlume%2Fdownloads.json&style=flat-square" alt="downloads"></a>
  <img src="https://img.shields.io/badge/languages-11-4a4a4a?style=flat-square" alt="11">
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/mrtinotano/Plume?style=flat-square&color=4a4a4a" alt="MIT"></a>
  <a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center">
  <a href="../README.md">English</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.it.md">Italiano</a> ·
  <a href="README.pt.md">Português (Brasil)</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <b>简体中文</b> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>下载</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/zh/">网站</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">报告问题</a> ·
  <a href="https://ko-fi.com/adriamartin">捐助</a>
</p>

<p align="center">
  <img src="../docs/img/zh.png" width="820" alt="显示新标签页的 Plume">
</p>

## 功能特点
- **自有引擎.** HTML、CSS、JavaScript、WebAssembly、3D 图形、视频和声音，全部从零编写。没有 Chromium、Gecko、WebKit，也没有第三方库：只有 Rust 和各系统自带的功能。
- **快速小巧.** 在 Windows 上大约十分之一秒即可打开，空白标签页仅占用约 9 MB 内存。后台标签页会休眠以释放内存。
- **告别广告.** 内置拦截器，使用 EasyList 列表。点击盾牌即可在某个网站上关闭。
- **每个网站各自隔离.** 每个网站都在单独的进程中运行，无法访问你的文件。iPhone 和 iPad 例外：在那里，整个 Plume 在同一个进程中运行。
- **不向任何人透露.** 没有遥测，没有账号，也没有自己的服务器。历史记录、登录状态和密码都加密保存在你的设备上。
- **扩展程序.** 可加载 Manifest V2 和 V3 扩展程序：从文件夹加载；在手机和 Mac 上则从 .zip 或 .crx 文件加载。API 尚未齐全，因此有些无法使用。
- **日常功能.** PDF 阅读器、打印、下载、保存密码、隐私窗口、收藏、恢复标签页、深色主题、按网站缩放，以及从其他浏览器导入。
- **使用您的语言.** 支持 11 种语言，跟随系统或您选择的语言。

## 安装
- **Windows**：下载 [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest)，解压到你自己的文件夹（例如“文档”里），然后打开 `Plume.exe`。无需安装。
- **Mac**（macOS 12 或更高版本）：打开 [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) 文件，把 Plume 拖到“应用程序”。
- **Linux**（Ubuntu 22.04、Debian 12 或同样新的版本，Intel、AMD 或 ARM）：解压 [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) 文件，打开 `plume`。
- **Android**（11 或更高版本）：在手机上打开 [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) 文件并允许安装。
- **iPhone 和 iPad**（iOS 17 或更高版本）：不在 App Store 中，但只要有免费的 Apple 账户，就能用 AltStore 或 Sideloadly 这类替你签名的程序，把 [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) 文件装到自己的设备上。Apple 要求每 7 天续签一次，付费开发者账号则每年一次。尚未在真正的 iPhone 上试过。

有新版本时 Plume 会告诉你：点同意，它就会下载、验证真伪并安装，标签页、密码和设置都会保留。在 iPhone 和 iPad 上只会通知。为此它每天向 GitHub 查询一次，可以在设置中关闭。

可以在设置中把它设为默认浏览器（iPhone 和 iPad 除外）。 Mac 应用已签名并经 Apple 公证。在 Windows 和 Android 上，第一次打开时系统可能会警告。请只从本仓库下载 Plume：每个版本都列出文件的 SHA-256，方便你核对。

## 数据一览
| | |
|---|---|
| 打开时间 | 0.1 s |
| 内存，空白标签页 | 9 MB |
| 内存，一篇维基百科条目 | 48 MB |
| 内存，十个标签页 | 227 MB |

在一台 Windows 11 台式机上测得，为 Plume 所有进程专用内存之和。您的结果会有所不同。

## 目前还做不到的
- Mac、Linux、Android 和 iPhone 版刚刚推出：在虚拟机、模拟器中试过，没有在很多真实设备上试过。在这些系统上，3D 图形由处理器绘制，因此大型游戏会很慢。
- 不支持受版权保护的视频（如 Netflix）和视频通话。
- YouTube 视频可能在约 45 秒后停止。
- 部分网站的显示可能不同，或有功能无法使用。如发现请提交 issue。
- 它还很年轻，尚未经过外部团队的安全审计。

## 开发者
安装 Rust 后，这会在 `listas` 和 `extensiones` 文件夹旁生成 `Plume.exe`。Linux 请在 `rust` 中运行 `cargo build --release`；Mac、iPhone 和 Android 请用 `apple/build.py` 和 `android/build.py`。没有需要下载的依赖。代码注释是西班牙语。

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 支持
Plume 免费且没有广告。如果您喜欢它并想表示感谢，可以[在 Ko-fi 请我喝杯咖啡](https://ko-fi.com/adriamartin)。谢谢！

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
