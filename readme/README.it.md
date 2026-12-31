<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>Un browser leggero come una piuma.</b><br>
  Motore proprio, scritto da zero in Rust. Niente Chromium, niente telemetria, blocco degli annunci incluso.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/it/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Sito web"></a>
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
  <b>Italiano</b> ·
  <a href="README.pt.md">Português (Brasil)</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Scarica per Windows</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/it/">Sito web</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Segnala un problema</a> ·
  <a href="https://ko-fi.com/adriamartin">Dona</a>
</p>

<p align="center">
  <img src="../docs/img/it.png" width="820" alt="Plume con la pagina della nuova scheda">
</p>

## Cosa offre
- **Motore proprio.** HTML, CSS, JavaScript, WebAssembly, grafica 3D, video e audio, tutto scritto da zero. Niente Chromium, Gecko o WebKit e nessuna libreria di terzi: solo Rust e ciò che Windows ha già.
- **Veloce e piccolo.** Si apre in circa un decimo di secondo e usa circa 9 MB di memoria con una scheda vuota. Le schede in background vanno a dormire per liberare memoria.
- **Niente annunci.** Il blocco è integrato e usa gli elenchi di EasyList. Si disattiva per un sito con un clic sullo scudo.
- **Ogni sito nella sua scatola.** Ogni sito gira in un processo separato senza accesso ai tuoi file; la rete e la scheda grafica hanno il loro.
- **Non racconta niente a nessuno.** Niente telemetria, account o server propri. Cronologia, sessioni e password restano sul tuo PC, cifrate con il tuo account Windows.
- **Estensioni.** Carica estensioni Manifest V2 e V3 da una cartella. Non ci sono ancora tutte le API, quindi alcune non funzioneranno.
- **Le cose di ogni giorno.** Lettore PDF, stampa, download, password salvate, finestre private, preferiti, ripristino delle schede, tema scuro, zoom per sito e importazione da un altro browser.
- **Nella tua lingua.** Il browser parla 11 lingue e segue quella di Windows, o quella che scegli.

## Installazione
1. Scarica [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) ed estrailo in una tua cartella, per esempio in Documenti.
2. Apri `Plume.exe`. Non c'è nulla da installare.
3. In Impostazioni puoi creare i collegamenti e renderlo il browser predefinito.

Il programma non ha firma digitale, quindi Windows potrebbe avvisarti la prima volta. Scaricalo solo da questo repository: ogni versione riporta lo SHA-256 del file per verificarlo.

## In numeri
| | |
|---|---|
| Tempo di apertura | 0.1 s |
| Memoria, scheda vuota | 9 MB |
| Memoria, una voce di Wikipedia | 48 MB |
| Memoria, dieci schede | 227 MB |

Misurato su un PC desktop con Windows 11, sommando la memoria privata di tutti i processi di Plume. Sul tuo varierà.

## Cosa non fa ancora
- Solo Windows a 64 bit. È provato su Windows 11. Il motore supera i test anche su Linux, ma lì non ha ancora una finestra, e non c'è nulla per macOS, Android o iOS.
- Niente video con protezione anticopia (Netflix e simili) né videochiamate.
- I video di YouTube possono fermarsi dopo circa 45 secondi.
- Alcuni siti appaiono diversi o hanno parti che non funzionano. Se ne trovi uno, segnalalo.
- È giovane e nessun team esterno ne ha verificato la sicurezza.

## Per sviluppatori
Con Rust installato, questo crea `Plume.exe` accanto alle cartelle `listas` ed `extensiones`. Non ci sono dipendenze da scaricare. I commenti del codice sono in spagnolo.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Sostieni
Plume è gratuito e senza pubblicità. Se ti piace e vuoi ringraziare il lavoro, puoi [offrirmi un caffè su Ko-fi](https://ko-fi.com/adriamartin). Grazie!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
