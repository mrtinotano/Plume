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
  <b>Italiano</b> ·
  <a href="README.pt.md">Português (Brasil)</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Scarica</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/it/">Sito web</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Segnala un problema</a> ·
  <a href="https://ko-fi.com/adriamartin">Dona</a>
</p>

<p align="center">
  <img src="../docs/img/it.png" width="820" alt="Plume con la pagina della nuova scheda">
</p>

## Cosa offre
- **Motore proprio.** HTML, CSS, JavaScript, WebAssembly, grafica 3D, video e audio, tutto scritto da zero. Niente Chromium, Gecko o WebKit e nessuna libreria di terzi: solo Rust e ciò che ogni sistema ha già.
- **Veloce e piccolo.** Su Windows si apre in circa un decimo di secondo e usa circa 9 MB di memoria con una scheda vuota. Le schede in background vanno a dormire per liberare memoria.
- **Niente annunci.** Il blocco è integrato e usa gli elenchi di EasyList. Si disattiva per un sito con un clic sullo scudo.
- **Ogni sito nella sua scatola.** Ogni sito gira in un processo separato, senza accesso ai tuoi file. iPhone e iPad sono l'eccezione: lì tutto Plume gira in un solo processo.
- **Non dice niente a nessuno.** Senza telemetria, senza account e senza server propri. Cronologia, sessioni e password restano sul tuo dispositivo, cifrate.
- **Estensioni.** Carica estensioni Manifest V2 e V3: da una cartella oppure, su telefoni e Mac, dal loro file .zip o .crx. Non ci sono ancora tutte le API, quindi alcune non funzioneranno.
- **Le cose di ogni giorno.** Lettore PDF, stampa, download, password salvate, finestre private, preferiti, ripristino delle schede, tema scuro, zoom per sito e importazione da un altro browser.
- **Nella tua lingua.** Il browser parla 11 lingue e segue quella del tuo sistema, o quella che scegli.

## Installazione
- **Windows**: scarica [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest), estrailo in una tua cartella, per esempio dentro Documenti, e apri `Plume.exe`. Non c'è niente da installare.
- **Mac** (macOS 12 o successivo): apri il file [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) e trascina Plume in Applicazioni.
- **Linux** (Ubuntu 22.04, Debian 12 o altrettanto recente, con Intel, AMD o ARM): estrai il file [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) e apri `plume`.
- **Android** (11 o successivo): apri il file [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) sul telefono e consenti l'installazione.
- **iPhone e iPad** (iOS 17 o successivo): non è sull'App Store, ma basta un account Apple gratuito per mettere il file [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) sul tuo dispositivo, con un programma come AltStore o Sideloadly che lo firma per te. Apple obbliga a rinnovarlo ogni 7 giorni, o una volta all'anno con un account sviluppatore a pagamento. Non è ancora stato provato su un vero iPhone.

Plume ti avvisa quando c'è una nuova versione: di' di sì e la scarica, verifica che sia autentica e la installa, mantenendo schede, password e impostazioni. Su iPhone e iPad avvisa soltanto. Per saperlo chiede a GitHub una volta al giorno; puoi disattivarlo nelle impostazioni.

Nelle impostazioni puoi renderlo il tuo browser predefinito, tranne su iPhone e iPad. L'app per Mac è firmata e autenticata da Apple. Su Windows e Android il sistema può avvisarti la prima volta. Scarica Plume solo da questo repository: ogni versione riporta lo SHA-256 dei suoi file, così puoi verificarli.

## In numeri
| | |
|---|---|
| Tempo di apertura | 0.1 s |
| Memoria, scheda vuota | 9 MB |
| Memoria, una voce di Wikipedia | 48 MB |
| Memoria, dieci schede | 227 MB |

Misurato su un PC desktop con Windows 11, sommando la memoria privata di tutti i processi di Plume. Sul tuo varierà.

## Cosa non fa ancora
- Su Mac, Linux, Android e iPhone è appena arrivato: è stato provato su macchine virtuali, un emulatore e un simulatore, non su molti dispositivi reali. Lì la grafica 3D la disegna il processore, quindi i giochi pesanti vanno piano.
- Niente video con protezione anticopia (Netflix e simili) né videochiamate.
- I video di YouTube possono fermarsi dopo circa 45 secondi.
- Alcuni siti appaiono diversi o hanno parti che non funzionano. Se ne trovi uno, segnalalo.
- È giovane e nessun team esterno ne ha verificato la sicurezza.

## Per sviluppatori
Con Rust installato, questo crea `Plume.exe` accanto alle cartelle `listas` ed `extensiones`. Per Linux, `cargo build --release` in `rust`; per Mac, iPhone e Android, `apple/build.py` e `android/build.py`. Non ci sono dipendenze da scaricare. I commenti del codice sono in spagnolo.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Sostieni
Plume è gratuito e senza pubblicità. Se ti piace e vuoi ringraziare il lavoro, puoi [offrirmi un caffè su Ko-fi](https://ko-fi.com/adriamartin). Grazie!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
