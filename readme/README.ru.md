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
  <b>Русский</b> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Скачать для Windows</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/ru/">Сайт</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Сообщить о проблеме</a> ·
  <a href="https://ko-fi.com/adriamartin">Поддержать</a>
</p>

<p align="center">
  <img src="../docs/img/ru.png" width="820" alt="Plume со страницей новой вкладки">
</p>

## Что внутри
- **Собственный движок.** HTML, CSS, JavaScript, WebAssembly, 3D-графика, видео и звук — всё написано с нуля. Без Chromium, Gecko, WebKit и сторонних библиотек: только Rust и то, что уже есть в Windows.
- **Быстрый и маленький.** Открывается примерно за десятую долю секунды и занимает около 9 МБ памяти с пустой вкладкой. Фоновые вкладки засыпают и освобождают память.
- **Без рекламы.** Блокировщик встроен и использует списки EasyList. Отключить его для сайта можно одним щелчком по щиту.
- **Каждый сайт в своей коробке.** Каждый сайт работает в отдельном процессе без доступа к вашим файлам, а у сети и видеокарты — свои процессы.
- **Никому ничего не рассказывает.** Ни телеметрии, ни учётных записей, ни своих серверов. История, сеансы и пароли остаются на вашем ПК и зашифрованы вашей учётной записью Windows.
- **Расширения.** Загружает расширения Manifest V2 и V3 из папки. Пока есть не все API, поэтому некоторые не заработают.
- **На каждый день.** Просмотр PDF, печать, загрузки, сохранённые пароли, приватные окна, закладки, восстановление вкладок, тёмная тема, масштаб для каждого сайта и перенос из другого браузера.
- **На вашем языке.** Браузер говорит на 11 языках и следует языку Windows или тому, который вы выберете.

## Установка
1. Скачайте [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) и распакуйте в свою папку, например в «Документы».
2. Откройте `Plume.exe`. Устанавливать ничего не нужно.
3. В настройках можно создать ярлыки и сделать его браузером по умолчанию.

Программа не имеет цифровой подписи, поэтому при первом запуске Windows может показать предупреждение. Скачивайте только из этого репозитория: в каждом выпуске указан SHA-256 файла для проверки.

## В цифрах
| | |
|---|---|
| Время запуска | 0.1 s |
| Память, пустая вкладка | 9 MB |
| Память, статья в Википедии | 48 MB |
| Память, десять вкладок | 227 MB |

Измерено на одном настольном ПК с Windows 11 как сумма частной памяти всех процессов Plume. У вас значения могут отличаться.

## Чего он пока не умеет
- Только 64-разрядная Windows. Проверено на Windows 11. Движок проходит тесты и на Linux, но окна там пока нет, а для macOS, Android и iOS нет ничего.
- Нет видео с защитой от копирования (Netflix и подобные) и видеозвонков.
- Видео на YouTube может остановиться примерно через 45 секунд.
- Некоторые сайты выглядят иначе или работают не полностью. Если нашли такой, создайте issue.
- Он молод, и независимого аудита безопасности не было.

## Для разработчиков
Если установлен Rust, эта команда создаст `Plume.exe` рядом с папками `listas` и `extensiones`. Зависимостей для загрузки нет. Комментарии в коде на испанском.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Поддержка
Plume бесплатен и без рекламы. Если он вам понравился и вы хотите поблагодарить, можно [угостить меня кофе на Ko-fi](https://ko-fi.com/adriamartin). Спасибо!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
