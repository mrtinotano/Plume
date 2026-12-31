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
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/github/downloads/mrtinotano/Plume/total?style=flat-square&color=4a4a4a" alt="downloads"></a>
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
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Descargar para Windows</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/es/">Web</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Avisar de un fallo</a> ·
  <a href="https://ko-fi.com/adriamartin">Donar</a>
</p>

<p align="center">
  <img src="../docs/img/es.png" width="820" alt="Plume con su página de nueva pestaña">
</p>

## Qué trae
- **Motor propio.** HTML, CSS, JavaScript, WebAssembly, gráficos 3D, vídeo y sonido, todo escrito desde cero. Sin Chromium, sin Gecko, sin WebKit y sin librerías de terceros: solo Rust y lo que Windows ya trae.
- **Rápido y pequeño.** Se abre en una décima de segundo, más o menos, y gasta unos 9 MB de memoria con una pestaña vacía. Las pestañas de fondo se duermen para liberar memoria.
- **Anuncios fuera.** El bloqueador viene dentro y usa las listas de EasyList. Se quita en una web con un clic en el escudo.
- **Cada web en su caja.** Cada web funciona en un proceso aparte sin acceso a tus archivos, y la red y la tarjeta gráfica tienen el suyo.
- **No le cuenta nada a nadie.** Sin telemetría, sin cuentas y sin servidores propios. Historial, sesiones y contraseñas se quedan en tu PC, cifrados con tu cuenta de Windows.
- **Extensiones.** Carga extensiones Manifest V2 y V3 desde una carpeta. Aún no están todas las funciones, así que algunas no irán.
- **Lo de cada día.** Lector de PDF, imprimir, descargas, contraseñas guardadas, ventana privada, favoritos, recuperar pestañas, tema oscuro, tamaño por web y traer tus cosas de otro navegador.
- **En tu idioma.** El navegador habla 11 idiomas y sigue el de Windows, o el que elijas.

## Instalar
1. Descarga [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) y descomprímelo en una carpeta tuya, por ejemplo dentro de Documentos.
2. Abre `Plume.exe`. No hay nada que instalar.
3. En Ajustes puedes crear los accesos directos y hacerlo tu navegador predeterminado.

El programa no lleva firma digital, así que Windows puede avisarte la primera vez. Descárgalo solo de este repositorio: cada versión trae el SHA-256 de su archivo para que lo compruebes.

## En cifras
| | |
|---|---|
| Tiempo en abrirse | 0.1 s |
| Memoria, pestaña vacía | 9 MB |
| Memoria, un artículo de Wikipedia | 48 MB |
| Memoria, diez pestañas | 227 MB |

Medido en un PC de sobremesa con Windows 11, sumando la memoria privada de todos los procesos de Plume. En el tuyo variará.

## Lo que aún no hace
- Solo Windows de 64 bits. Está probado en Windows 11. El motor también pasa sus pruebas en Linux, pero allí aún no tiene ventana, y no hay nada para macOS, Android ni iOS.
- Ni vídeo con protección anticopia (Netflix y parecidos) ni videollamadas.
- Los vídeos de YouTube pueden pararse a los 45 segundos, más o menos.
- Algunas webs se ven distintas o tienen partes que no van. Si encuentras una, avisa en los issues.
- Es joven, y ningún equipo externo ha revisado su seguridad.

## Para programadores
Con Rust instalado, esto crea `Plume.exe` junto a las carpetas `listas` y `extensiones`. No hay dependencias que descargar. Los comentarios del código están en español.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Apoyar
Plume es gratis y no lleva anuncios. Si te gusta y quieres agradecer el trabajo, puedes [invitarme a un café en Ko-fi](https://ko-fi.com/adriamartin). ¡Gracias!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
