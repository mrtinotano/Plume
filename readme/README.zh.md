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
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/github/downloads/mrtinotano/Plume/total?style=flat-square&color=4a4a4a" alt="downloads"></a>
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
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>下载 Windows 版</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/zh/">网站</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">报告问题</a> ·
  <a href="https://ko-fi.com/adriamartin">捐助</a>
</p>

<p align="center">
  <img src="../docs/img/zh.png" width="820" alt="显示新标签页的 Plume">
</p>

## 功能特点
- **自有引擎.** HTML、CSS、JavaScript、WebAssembly、3D 图形、视频和声音，全部从零编写。没有 Chromium、Gecko、WebKit，也没有第三方库：只有 Rust 和 Windows 自带的功能。
- **快速小巧.** 大约十分之一秒即可打开，空白标签页仅占用约 9 MB 内存。后台标签页会休眠以释放内存。
- **告别广告.** 内置拦截器，使用 EasyList 列表。点击盾牌即可在某个网站上关闭。
- **每个网站独立沙盒.** 每个网站都在单独的进程中运行，无法访问您的文件；网络和显卡也各有独立进程。
- **不向任何人透露.** 没有遥测，没有帐户，也没有自己的服务器。历史记录、登录状态和密码都留在您的电脑上，并用 Windows 帐户加密。
- **扩展程序.** 可从文件夹加载 Manifest V2 和 V3 扩展程序。尚未支持所有 API，因此部分扩展无法使用。
- **日常功能.** PDF 阅读器、打印、下载、保存密码、隐私窗口、收藏、恢复标签页、深色主题、按网站缩放，以及从其他浏览器导入。
- **使用您的语言.** 支持 11 种语言，跟随 Windows 或您选择的语言。

## 安装
1. 下载 [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest)，解压到您自己的文件夹，例如“文档”中。
2. 打开 `Plume.exe`，无需安装。
3. 在“设置”中可以创建快捷方式并将其设为默认浏览器。

程序没有数字签名，首次打开时 Windows 可能会发出警告。请仅从此仓库下载：每个版本都附有文件的 SHA-256 供您核对。

## 数据一览
| | |
|---|---|
| 打开时间 | 0.1 s |
| 内存，空白标签页 | 9 MB |
| 内存，一篇维基百科条目 | 48 MB |
| 内存，十个标签页 | 227 MB |

在一台 Windows 11 台式机上测得，为 Plume 所有进程专用内存之和。您的结果会有所不同。

## 目前还做不到的
- 仅支持 64 位 Windows，已在 Windows 11 上测试。引擎在 Linux 上也能通过测试，但还没有窗口界面；macOS、Android 和 iOS 暂无版本。
- 不支持受版权保护的视频（如 Netflix）和视频通话。
- YouTube 视频可能在约 45 秒后停止。
- 部分网站的显示可能不同，或有功能无法使用。如发现请提交 issue。
- 它还很年轻，尚未经过外部团队的安全审计。

## 开发者
安装 Rust 后，运行以下命令即可在 `listas` 和 `extensiones` 文件夹旁生成 `Plume.exe`。无需下载任何依赖。代码注释为西班牙语。

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 支持
Plume 免费且没有广告。如果您喜欢它并想表示感谢，可以[在 Ko-fi 请我喝杯咖啡](https://ko-fi.com/adriamartin)。谢谢！

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
