<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>輕如羽毛的瀏覽器。</b><br>
  自有引擎，以 Rust 從零編寫。沒有 Chromium，沒有遙測，內建廣告封鎖器。
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/zh-tw/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="網站"></a>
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
  <a href="README.zh.md">简体中文</a> ·
  <b>繁體中文</b>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>下載</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/zh-tw/">網站</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">回報問題</a> ·
  <a href="https://ko-fi.com/adriamartin">贊助</a>
</p>

<p align="center">
  <img src="../docs/img/zh-TW.png" width="820" alt="顯示新分頁的 Plume">
</p>

## 功能特色
- **自有引擎.** HTML、CSS、JavaScript、WebAssembly、3D 圖形、影片和聲音，全部從零編寫。沒有 Chromium、Gecko、WebKit，也沒有第三方函式庫：只有 Rust 和各系統內建的功能。
- **快速小巧.** 在 Windows 上大約十分之一秒即可開啟，空白分頁僅占用約 9 MB 記憶體。背景分頁會休眠以釋放記憶體。
- **告別廣告.** 內建封鎖器，使用 EasyList 清單。按一下盾牌即可在某個網站上關閉。
- **每個網站各自隔離.** 每個網站都在單獨的處理程序中執行，無法存取你的檔案。iPhone 和 iPad 例外：在那裡，整個 Plume 在同一個處理程序中執行。
- **不向任何人透露.** 沒有遙測，沒有帳號，也沒有自己的伺服器。歷史記錄、登入狀態和密碼都加密保存在你的裝置上。
- **擴充功能.** 可載入 Manifest V2 和 V3 擴充功能：從資料夾載入；在手機和 Mac 上則從 .zip 或 .crx 檔案載入。API 尚未齊全，因此有些無法使用。
- **日常功能.** PDF 檢視器、列印、下載、儲存密碼、私密視窗、我的最愛、還原分頁、深色主題、依網站縮放，以及從其他瀏覽器匯入。
- **使用您的語言.** 支援 11 種語言，跟隨系統或您選擇的語言。

## 安裝
- **Windows**：下載 [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest)，解壓縮到你自己的資料夾（例如「文件」裡），然後開啟 `Plume.exe`。無需安裝。
- **Mac**（macOS 12 或更新版本）：打開 [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) 檔案，把 Plume 拖到「應用程式」。
- **Linux**（Ubuntu 22.04、Debian 12 或同樣新的版本，Intel、AMD 或 ARM）：解壓縮 [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) 檔案，開啟 `plume`。
- **Android**（11 或更新版本）：在手機上開啟 [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) 檔案並允許安裝。
- **iPhone 和 iPad**（iOS 17 或更新版本）：不在 App Store 中，但只要有免費的 Apple 帳號，就能用 AltStore 或 Sideloadly 這類替你簽署的程式，把 [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) 檔案裝到自己的裝置上。Apple 要求每 7 天續簽一次，付費開發者帳號則每年一次。尚未在真正的 iPhone 上試過。

有新版本時 Plume 會告訴你：按同意，它就會下載、驗證真偽並安裝，分頁、密碼和設定都會保留。在 iPhone 和 iPad 上只會通知。為此它每天向 GitHub 查詢一次，可以在設定中關閉。

可以在設定中把它設為預設瀏覽器（iPhone 和 iPad 除外）。 Mac 應用程式已簽署並經 Apple 公證。在 Windows 和 Android 上，第一次開啟時系統可能會警告。請只從本儲存庫下載 Plume：每個版本都列出檔案的 SHA-256，方便你核對。

## 數據一覽
| | |
|---|---|
| 開啟時間 | 0.1 s |
| 記憶體，空白分頁 | 9 MB |
| 記憶體，一篇維基百科條目 | 48 MB |
| 記憶體，十個分頁 | 227 MB |

在一部 Windows 11 桌上型電腦上測得，為 Plume 所有處理程序私用記憶體之和。您的結果會有所不同。

## 目前還做不到的
- Mac、Linux、Android 和 iPhone 版剛剛推出：在虛擬機器、模擬器中試過，沒有在很多真實裝置上試過。在這些系統上，3D 圖形由處理器繪製，因此大型遊戲會很慢。
- 不支援受版權保護的影片（如 Netflix）和視訊通話。
- YouTube 影片可能在約 45 秒後停止。
- 部分網站的顯示可能不同，或有功能無法使用。如發現請提交 issue。
- 它還很年輕，尚未經過外部團隊的安全稽核。

## 開發者
安裝 Rust 後，這會在 `listas` 和 `extensiones` 資料夾旁產生 `Plume.exe`。Linux 請在 `rust` 中執行 `cargo build --release`；Mac、iPhone 和 Android 請用 `apple/build.py` 和 `android/build.py`。沒有需要下載的相依套件。程式碼註解是西班牙文。

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 支持
Plume 免費且沒有廣告。如果您喜歡它並想表示感謝，可以[在 Ko-fi 請我喝杯咖啡](https://ko-fi.com/adriamartin)。謝謝！

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
