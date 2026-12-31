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
  <a href="README.zh.md">简体中文</a> ·
  <b>繁體中文</b>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>下載 Windows 版</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/zh-tw/">網站</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">回報問題</a> ·
  <a href="https://ko-fi.com/adriamartin">贊助</a>
</p>

<p align="center">
  <img src="../docs/img/zh-TW.png" width="820" alt="顯示新分頁的 Plume">
</p>

## 功能特色
- **自有引擎.** HTML、CSS、JavaScript、WebAssembly、3D 圖形、影片和聲音，全部從零編寫。沒有 Chromium、Gecko、WebKit，也沒有第三方函式庫：只有 Rust 和 Windows 內建的功能。
- **快速小巧.** 大約十分之一秒即可開啟，空白分頁僅占用約 9 MB 記憶體。背景分頁會休眠以釋放記憶體。
- **告別廣告.** 內建封鎖器，使用 EasyList 清單。按一下盾牌即可在某個網站上關閉。
- **每個網站獨立沙箱.** 每個網站都在獨立的處理程序中執行，無法存取您的檔案；網路和顯示卡也各有獨立的處理程序。
- **不向任何人透露.** 沒有遙測，沒有帳戶，也沒有自己的伺服器。歷史記錄、登入狀態和密碼都留在您的電腦上，並以 Windows 帳戶加密。
- **擴充功能.** 可從資料夾載入 Manifest V2 和 V3 擴充功能。尚未支援所有 API，因此部分擴充功能無法使用。
- **日常功能.** PDF 檢視器、列印、下載、儲存密碼、私密視窗、我的最愛、還原分頁、深色主題、依網站縮放，以及從其他瀏覽器匯入。
- **使用您的語言.** 支援 11 種語言，跟隨 Windows 或您選擇的語言。

## 安裝
1. 下載 [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest)，解壓縮到您自己的資料夾，例如「文件」中。
2. 開啟 `Plume.exe`，無需安裝。
3. 在「設定」中可以建立捷徑並將其設為預設瀏覽器。

程式沒有數位簽章，首次開啟時 Windows 可能會發出警告。請僅從此儲存庫下載：每個版本都附有檔案的 SHA-256 供您核對。

## 數據一覽
| | |
|---|---|
| 開啟時間 | 0.1 s |
| 記憶體，空白分頁 | 9 MB |
| 記憶體，一篇維基百科條目 | 48 MB |
| 記憶體，十個分頁 | 227 MB |

在一部 Windows 11 桌上型電腦上測得，為 Plume 所有處理程序私用記憶體之和。您的結果會有所不同。

## 目前還做不到的
- 僅支援 64 位元 Windows，已在 Windows 11 上測試。引擎在 Linux 上也能通過測試，但還沒有視窗介面；macOS、Android 和 iOS 尚無版本。
- 不支援受版權保護的影片（如 Netflix）和視訊通話。
- YouTube 影片可能在約 45 秒後停止。
- 部分網站的顯示可能不同，或有功能無法使用。如發現請提交 issue。
- 它還很年輕，尚未經過外部團隊的安全稽核。

## 開發者
安裝 Rust 後，執行以下命令即可在 `listas` 和 `extensiones` 資料夾旁產生 `Plume.exe`。無需下載任何相依套件。程式碼註解為西班牙文。

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 支持
Plume 免費且沒有廣告。如果您喜歡它並想表示感謝，可以[在 Ko-fi 請我喝杯咖啡](https://ko-fi.com/adriamartin)。謝謝！

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
