<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>Un navegador ligero como una pluma.</b><br>
  Con motor propio, escrito desde cero en Rust. Sin Chromium, sin telemetría y con bloqueador de anuncios.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/es/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Web"></a>
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><img src="https://img.shields.io/github/v/release/mrtinotano/Plume?style=flat-square&color=7a5cff" alt="release"></a>
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmrtinotano.github.io%2FPlume%2Fdownloads.json&style=flat-square" alt="downloads"></a>
  <img src="https://img.shields.io/badge/languages-11-4a4a4a?style=flat-square" alt="11">
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/mrtinotano/Plume?style=flat-square&color=4a4a4a" alt="MIT"></a>
  <a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center">
  <a href="../README.md">English</a> ·
  <b>Español</b> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.it.md">Italiano</a> ·
  <a href="README.pt.md">Português (Brasil)</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Descargar</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/es/">Web</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Avisar de un fallo</a> ·
  <a href="https://ko-fi.com/adriamartin">Donar</a>
</p>

<p align="center">
  <img src="../docs/img/es.png" width="820" alt="Plume con su página de nueva pestaña">
</p>

## Qué trae
- **Motor propio.** HTML, CSS, JavaScript, WebAssembly, gráficos 3D, vídeo y sonido, todo escrito desde cero. Sin Chromium, sin Gecko, sin WebKit y sin librerías de terceros: solo Rust y lo que ya trae cada sistema.
- **Rápido y pequeño.** En Windows se abre en una décima de segundo, más o menos, y gasta unos 9 MB de memoria con una pestaña vacía. Las pestañas de fondo se duermen para liberar memoria.
- **Anuncios fuera.** El bloqueador viene dentro y usa las listas de EasyList. Se quita en una web con un clic en el escudo.
- **Cada web en su caja.** Cada web funciona en un proceso aparte sin acceso a tus archivos. El iPhone y el iPad son la excepción: allí todo Plume va en un solo proceso.
- **No le cuenta nada a nadie.** Sin telemetría, sin cuentas y sin servidores propios. Historial, sesiones y contraseñas se quedan en tu equipo, cifrados.
- **Extensiones.** Carga extensiones Manifest V2 y V3: desde una carpeta o, en teléfonos y Mac, desde su archivo .zip o .crx. Aún no están todas las funciones, así que algunas no irán.
- **Lo de cada día.** Lector de PDF, imprimir, descargas, contraseñas guardadas, ventana privada, favoritos, recuperar pestañas, tema oscuro, tamaño por web y traer tus cosas de otro navegador.
- **En tu idioma.** El navegador habla 11 idiomas y sigue el de tu sistema, o el que elijas.

## Instalar
- **Windows**: descarga [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest), descomprímelo en una carpeta tuya, por ejemplo dentro de Documentos, y abre `Plume.exe`. No hay nada que instalar.
- **Mac** (macOS 12 o posterior): abre el archivo [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) y arrastra Plume a Aplicaciones.
- **Linux** (Ubuntu 22.04, Debian 12 o igual de reciente, con Intel, AMD o ARM): descomprime el archivo [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) y abre `plume`.
- **Android** (11 o posterior): abre el archivo [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) en el teléfono y permite que se instale.
- **iPhone y iPad** (iOS 17 o posterior): no está en la App Store, pero basta una cuenta de Apple gratuita para poner el archivo [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) en tu propio dispositivo, con un programa como AltStore o Sideloadly que lo firma por ti. Apple obliga a renovarlo cada 7 días, o una vez al año con una cuenta de desarrollador de pago. Aún no se ha probado en un iPhone de verdad.

Plume te avisa cuando hay una versión nueva: di que sí y la descarga, comprueba que es auténtica y la instala, sin tocar tus pestañas, contraseñas ni ajustes. En iPhone y iPad solo avisa. Para saberlo pregunta a GitHub una vez al día; puedes quitarlo en Ajustes.

En Ajustes puedes hacerlo tu navegador predeterminado, menos en iPhone y iPad. La app de Mac va firmada y comprobada por Apple. En Windows y Android el sistema puede avisarte la primera vez. Descarga Plume solo de este repositorio: cada versión trae el SHA-256 de sus archivos para que lo compruebes.

## En cifras
| | |
|---|---|
| Tiempo en abrirse | 0.1 s |
| Memoria, pestaña vacía | 9 MB |
| Memoria, un artículo de Wikipedia | 48 MB |
| Memoria, diez pestañas | 227 MB |

Medido en un PC de sobremesa con Windows 11, sumando la memoria privada de todos los procesos de Plume. En el tuyo variará.

## Lo que aún no hace
- En Mac, Linux, Android y iPhone acaba de estrenarse: está probado en máquinas virtuales, un emulador y un simulador, no en muchos aparatos de verdad. Allí los gráficos 3D los dibuja el procesador, así que los juegos pesados van lentos.
- Ni vídeo con protección anticopia (Netflix y parecidos) ni videollamadas.
- Los vídeos de YouTube pueden pararse a los 45 segundos, más o menos.
- Algunas webs se ven distintas o tienen partes que no van. Si encuentras una, avisa en los issues.
- Es joven, y ningún equipo externo ha revisado su seguridad.

## Para programadores
Con Rust instalado, esto crea `Plume.exe` junto a las carpetas `listas` y `extensiones`. Para Linux, `cargo build --release` en `rust`; para Mac, iPhone y Android, `apple/build.py` y `android/build.py`. No hay dependencias que descargar. Los comentarios del código están en español.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Apoyar
Plume es gratis y no lleva anuncios. Si te gusta y quieres agradecer el trabajo, puedes [invitarme a un café en Ko-fi](https://ko-fi.com/adriamartin). ¡Gracias!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
