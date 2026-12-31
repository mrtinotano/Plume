<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>羽のように軽いブラウザ。</b><br>
  Rust でゼロから書かれた独自エンジン。Chromium なし、テレメトリなし、広告ブロッカー付き。
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/ja/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="ウェブサイト"></a>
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
  <b>日本語</b> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Windows 版をダウンロード</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/ja/">ウェブサイト</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">問題を報告</a> ·
  <a href="https://ko-fi.com/adriamartin">寄付する</a>
</p>

<p align="center">
  <img src="../docs/img/ja.png" width="820" alt="新しいタブを表示した Plume">
</p>

## 特長
- **独自エンジン.** HTML、CSS、JavaScript、WebAssembly、3D グラフィックス、動画、音声まで、すべてゼロから作られています。Chromium も Gecko も WebKit も外部ライブラリもなく、Rust と Windows の標準機能だけです。
- **速くて小さい.** 約 0.1 秒で起動し、空のタブなら約 9 MB のメモリしか使いません。背後のタブは休止してメモリを解放します。
- **広告なし.** 広告ブロッカーを内蔵し、EasyList のリストを使います。盾をクリックすればサイトごとに無効にできます。
- **サイトごとに隔離.** 各サイトは、ファイルに触れられない別々のプロセスで動きます。ネットワークとグラフィックスも専用プロセスです。
- **誰にも何も送らない.** テレメトリもアカウントも独自サーバーもありません。履歴、ログイン、パスワードは Windows アカウントで暗号化され、PC の中にとどまります。
- **拡張機能.** Manifest V2 と V3 の拡張機能をフォルダから読み込みます。未対応の API があるため、動かないものもあります。
- **毎日使う機能.** PDF 表示、印刷、ダウンロード、パスワード保存、プライベートウィンドウ、お気に入り、タブの復元、ダークテーマ、サイトごとの拡大率、他のブラウザからの取り込み。
- **あなたの言語で.** 11 言語に対応し、Windows の言語か、選んだ言語で表示します。

## インストール
1. [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) をダウンロードし、「ドキュメント」など自分のフォルダに展開します。
2. `Plume.exe` を開きます。インストール作業は不要です。
3. 「設定」でショートカットの作成と既定のブラウザへの変更ができます。

デジタル署名がないため、初回に Windows の警告が出ることがあります。必ずこのリポジトリからダウンロードしてください。各リリースに確認用の SHA-256 を記載しています。

## 数字で見る Plume
| | |
|---|---|
| 起動時間 | 0.1 s |
| メモリ (空のタブ) | 9 MB |
| メモリ (Wikipedia の記事) | 48 MB |
| メモリ (10 タブ) | 227 MB |

Windows 11 のデスクトップ PC 1 台で、Plume の全プロセスのプライベートメモリを合計して測定。環境により変わります。

## まだできないこと
- 64 ビット版 Windows のみ対応で、Windows 11 で確認しています。エンジンは Linux でもテストに合格しますが、ウィンドウはまだなく、macOS、Android、iOS 版もありません。
- コピー防止付き動画 (Netflix など) とビデオ通話には対応していません。
- YouTube の動画は 45 秒ほどで止まることがあります。
- 表示が違ったり一部が動かなかったりするサイトがあります。見つけたら Issue でお知らせください。
- まだ新しく、外部チームによるセキュリティ監査は受けていません。

## 開発者向け
Rust があれば、次のコマンドで `listas` と `extensiones` フォルダの隣に `Plume.exe` ができます。ダウンロードする依存関係はありません。コード内のコメントはスペイン語です。

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 応援する
Plume は無料で広告もありません。気に入って応援したいと思ったら、[Ko-fi でコーヒーをおごって](https://ko-fi.com/adriamartin)ください。ありがとうございます！

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
