<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>Браузер, лёгкий как пёрышко.</b><br>
  Собственный движок, написанный с нуля на Rust. Без Chromium, без телеметрии, с блокировщиком рекламы.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/ru/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Сайт"></a>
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
  <b>Русский</b> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Скачать</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/ru/">Сайт</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Сообщить о проблеме</a> ·
  <a href="https://ko-fi.com/adriamartin">Поддержать</a>
</p>

<p align="center">
  <img src="../docs/img/ru.png" width="820" alt="Plume со страницей новой вкладки">
</p>

## Что внутри
- **Собственный движок.** HTML, CSS, JavaScript, WebAssembly, 3D-графика, видео и звук — всё написано с нуля. Без Chromium, Gecko, WebKit и сторонних библиотек: только Rust и то, что уже есть в каждой системе.
- **Быстрый и маленький.** В Windows открывается примерно за десятую долю секунды и занимает около 9 МБ памяти с пустой вкладкой. Фоновые вкладки засыпают и освобождают память.
- **Без рекламы.** Блокировщик встроен и использует списки EasyList. Отключить его для сайта можно одним щелчком по щиту.
- **Каждый сайт в своей песочнице.** Каждый сайт работает в отдельном процессе без доступа к вашим файлам. Исключение — iPhone и iPad: там весь Plume работает в одном процессе.
- **Никому ничего не рассказывает.** Без телеметрии, учётных записей и собственных серверов. История, сеансы и пароли хранятся на вашем устройстве в зашифрованном виде.
- **Расширения.** Загружает расширения Manifest V2 и V3: из папки или, на телефонах и Mac, из файла .zip или .crx. Пока есть не все API, поэтому некоторые работать не будут.
- **На каждый день.** Просмотр PDF, печать, загрузки, сохранённые пароли, приватные окна, закладки, восстановление вкладок, тёмная тема, масштаб для каждого сайта и перенос из другого браузера.
- **На вашем языке.** Браузер говорит на 11 языках и следует языку системы или тому, который вы выберете.

## Установка
- **Windows**: скачайте [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest), распакуйте в свою папку, например в «Документы», и откройте `Plume.exe`. Устанавливать ничего не нужно.
- **Mac** (macOS 12 или новее): откройте файл [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) и перетащите Plume в «Программы».
- **Linux** (Ubuntu 22.04, Debian 12 или столь же новый, на Intel, AMD или ARM): распакуйте файл [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) и откройте `plume`.
- **Android** (11 или новее): откройте файл [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) на телефоне и разрешите установку.
- **iPhone и iPad** (iOS 17 или новее): в App Store его нет, но бесплатной учётной записи Apple достаточно, чтобы установить файл [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) на своё устройство с помощью программы вроде AltStore или Sideloadly, которая подпишет его за вас. Apple требует обновлять подпись каждые 7 дней или раз в год с платной учётной записью разработчика. На настоящем iPhone его ещё не проверяли.

Plume сообщает о новой версии: согласитесь, и он загрузит её, проверит подлинность и установит, сохранив вкладки, пароли и настройки. На iPhone и iPad он только сообщает. Для этого он раз в день обращается к GitHub; это можно отключить в настройках.

В настройках его можно сделать браузером по умолчанию, кроме iPhone и iPad. Приложение для Mac подписано и заверено Apple. В Windows и Android система может предупредить в первый раз. Скачивайте Plume только из этого репозитория: в каждом выпуске указан SHA-256 файлов, чтобы вы могли их проверить.

## В цифрах
| | |
|---|---|
| Время запуска | 0.1 s |
| Память, пустая вкладка | 9 MB |
| Память, статья в Википедии | 48 MB |
| Память, десять вкладок | 227 MB |

Измерено на одном настольном ПК с Windows 11 как сумма частной памяти всех процессов Plume. У вас значения могут отличаться.

## Чего он пока не умеет
- На Mac, Linux, Android и iPhone он совсем новый: проверен на виртуальных машинах, эмуляторе и симуляторе, но не на множестве настоящих устройств. 3D-графику там рисует процессор, поэтому тяжёлые игры идут медленно.
- Нет видео с защитой от копирования (Netflix и подобные) и видеозвонков.
- Видео на YouTube может остановиться примерно через 45 секунд.
- Некоторые сайты выглядят иначе или работают не полностью. Если нашли такой, создайте issue.
- Он молод, и независимого аудита безопасности не было.

## Для разработчиков
При установленном Rust эта команда создаёт `Plume.exe` рядом с папками `listas` и `extensiones`. Для Linux — `cargo build --release` в папке `rust`; для Mac, iPhone и Android — `apple/build.py` и `android/build.py`. Зависимостей нет. Комментарии в коде на испанском.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Поддержка
Plume бесплатен и без рекламы. Если он вам понравился и вы хотите поблагодарить, можно [угостить меня кофе на Ko-fi](https://ko-fi.com/adriamartin). Спасибо!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
