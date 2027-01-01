<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>Ein Browser, leicht wie eine Feder.</b><br>
  Eigene Engine, von Grund auf in Rust geschrieben. Kein Chromium, keine Telemetrie, Werbeblocker inklusive.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/de/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Website"></a>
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
  <b>Deutsch</b> ·
  <a href="README.it.md">Italiano</a> ·
  <a href="README.pt.md">Português (Brasil)</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Herunterladen</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/de/">Website</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Problem melden</a> ·
  <a href="https://ko-fi.com/adriamartin">Spenden</a>
</p>

<p align="center">
  <img src="../docs/img/de.png" width="820" alt="Plume mit der Seite für neue Tabs">
</p>

## Was drin ist
- **Eigene Engine.** HTML, CSS, JavaScript, WebAssembly, 3D-Grafik, Video und Ton, alles von Grund auf geschrieben. Kein Chromium, kein Gecko, kein WebKit und keine fremden Bibliotheken: nur Rust und was jedes System schon mitbringt.
- **Schnell und klein.** Unter Windows öffnet er sich in etwa einer Zehntelsekunde und braucht mit einem leeren Tab rund 9 MB Speicher. Tabs im Hintergrund schlafen ein und geben Speicher frei.
- **Werbung raus.** Der Blocker ist eingebaut und nutzt die Listen von EasyList. Ein Klick auf den Schild schaltet ihn für eine Website aus.
- **Jede Website in ihrer eigenen Box.** Jede Website läuft in einem eigenen Prozess ohne Zugriff auf deine Dateien. Ausnahme sind iPhone und iPad: Dort läuft ganz Plume in einem einzigen Prozess.
- **Er verrät niemandem etwas.** Keine Telemetrie, keine Konten und keine eigenen Server. Verlauf, Sitzungen und Passwörter bleiben verschlüsselt auf deinem Gerät.
- **Erweiterungen.** Lädt Erweiterungen mit Manifest V2 und V3: aus einem Ordner oder, auf Handys und Mac, aus ihrer .zip- oder .crx-Datei. Noch sind nicht alle APIs da, manche funktionieren also nicht.
- **Für jeden Tag.** PDF-Ansicht, Drucken, Downloads, gespeicherte Passwörter, private Fenster, Favoriten, Tabs wiederherstellen, dunkles Design, Zoom pro Website und Import aus einem anderen Browser.
- **In deiner Sprache.** Der Browser spricht 11 Sprachen und richtet sich nach deinem System oder nach deiner Wahl.

## Installieren
- **Windows**: Lade [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) herunter, entpacke es in einen eigenen Ordner, zum Beispiel in Dokumente, und öffne `Plume.exe`. Es gibt nichts zu installieren.
- **Mac** (ab macOS 12): Öffne die [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest)-Datei und ziehe Plume in den Ordner Programme.
- **Linux** (Ubuntu 22.04, Debian 12 oder ähnlich neu, mit Intel, AMD oder ARM): Entpacke die [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest)-Datei und öffne `plume`.
- **Android** (ab 11): Öffne die [`.apk`](https://github.com/mrtinotano/Plume/releases/latest)-Datei auf dem Handy und erlaube die Installation.
- **iPhone und iPad** (ab iOS 17): nicht im App Store, aber ein kostenloser Apple Account genügt, um die [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest)-Datei auf dein eigenes Gerät zu bringen, mit einem Programm wie AltStore oder Sideloadly, das sie für dich signiert. Apple verlangt, sie alle 7 Tage zu erneuern, oder einmal im Jahr mit einem bezahlten Entwicklerkonto. Auf einem echten iPhone wurde sie noch nicht ausprobiert.

Plume sagt dir, wenn es eine neue Version gibt: Sag ja, und er lädt sie, prüft ihre Echtheit und installiert sie; Tabs, Passwörter und Einstellungen bleiben. Auf iPhone und iPad sagt er nur Bescheid. Dafür fragt er einmal am Tag bei GitHub nach; in den Einstellungen kannst du das abschalten.

In den Einstellungen kannst du ihn zum Standardbrowser machen, außer auf iPhone und iPad. Die Mac-App ist signiert und von Apple notariell beglaubigt. Unter Windows und Android kann das System beim ersten Mal warnen. Lade Plume nur aus diesem Repository: Jede Version nennt den SHA-256 ihrer Dateien, damit du sie prüfen kannst.

## In Zahlen
| | |
|---|---|
| Zeit zum Öffnen | 0.1 s |
| Speicher, leerer Tab | 9 MB |
| Speicher, ein Wikipedia-Artikel | 48 MB |
| Speicher, zehn Tabs | 227 MB |

Gemessen auf einem Desktop-PC mit Windows 11, als Summe des privaten Speichers aller Plume-Prozesse. Bei dir kann es abweichen.

## Was er noch nicht kann
- Auf Mac, Linux, Android und iPhone ist er ganz neu: getestet auf virtuellen Maschinen, einem Emulator und einem Simulator, nicht auf vielen echten Geräten. Dort zeichnet der Prozessor die 3D-Grafik, aufwendige Spiele laufen also langsam.
- Keine kopiergeschützten Videos (Netflix und Ähnliches) und keine Videoanrufe.
- YouTube-Videos können nach etwa 45 Sekunden stehen bleiben.
- Manche Websites sehen anders aus oder haben Teile, die nicht funktionieren. Wenn du eine findest, melde sie.
- Er ist jung, und kein externes Team hat seine Sicherheit geprüft.

## Für Entwickler
Mit installiertem Rust erzeugt dies `Plume.exe` neben den Ordnern `listas` und `extensiones`. Für Linux `cargo build --release` in `rust`; für Mac, iPhone und Android `apple/build.py` und `android/build.py`. Es müssen keine Abhängigkeiten geladen werden. Die Kommentare im Code sind auf Spanisch.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Unterstützen
Plume ist kostenlos und werbefrei. Wenn er dir gefällt und du dich bedanken möchtest, kannst du [mir auf Ko-fi einen Kaffee spendieren](https://ko-fi.com/adriamartin). Danke!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
