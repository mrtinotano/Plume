<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>Un navigateur léger comme une plume.</b><br>
  Son propre moteur, écrit de zéro en Rust. Sans Chromium, sans télémétrie, bloqueur de publicités inclus.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/fr/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Site web"></a>
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><img src="https://img.shields.io/github/v/release/mrtinotano/Plume?style=flat-square&color=7a5cff" alt="release"></a>
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmrtinotano.github.io%2FPlume%2Fdownloads.json&style=flat-square" alt="downloads"></a>
  <img src="https://img.shields.io/badge/languages-11-4a4a4a?style=flat-square" alt="11">
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/mrtinotano/Plume?style=flat-square&color=4a4a4a" alt="MIT"></a>
  <a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center">
  <a href="../README.md">English</a> ·
  <a href="README.es.md">Español</a> ·
  <b>Français</b> ·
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
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Télécharger</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/fr/">Site web</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Signaler un problème</a> ·
  <a href="https://ko-fi.com/adriamartin">Faire un don</a>
</p>

<p align="center">
  <img src="../docs/img/fr.png" width="820" alt="Plume affichant sa page de nouvel onglet">
</p>

## Ce qu'il offre
- **Son propre moteur.** HTML, CSS, JavaScript, WebAssembly, graphismes 3D, vidéo et son, tout est écrit de zéro. Ni Chromium, ni Gecko, ni WebKit, ni bibliothèques tierces : seulement Rust et ce que chaque système contient déjà.
- **Rapide et petit.** Sous Windows, il s'ouvre en un dixième de seconde environ et utilise environ 9 Mo de mémoire avec un onglet vide. Les onglets en arrière-plan s'endorment pour libérer de la mémoire.
- **Publicités bloquées.** Le bloqueur est intégré et utilise les listes EasyList. Un clic sur le bouclier le désactive pour un site.
- **Chaque site dans sa boîte.** Chaque site tourne dans un processus séparé, sans accès à vos fichiers. L'iPhone et l'iPad font exception : tout Plume y tourne dans un seul processus.
- **Il ne dit rien à personne.** Sans télémétrie, sans compte et sans serveur à lui. L'historique, les sessions et les mots de passe restent sur votre appareil, chiffrés.
- **Extensions.** Charge les extensions Manifest V2 et V3 : depuis un dossier ou, sur téléphone et Mac, depuis leur fichier .zip ou .crx. Toutes les API n'y sont pas encore, donc certaines ne marcheront pas.
- **Le quotidien.** Lecteur PDF, impression, téléchargements, mots de passe enregistrés, fenêtres privées, favoris, restauration des onglets, thème sombre, zoom par site et importation depuis un autre navigateur.
- **Dans votre langue.** Le navigateur parle 11 langues et suit celle de votre système, ou celle que vous choisissez.

## Installer
- **Windows** : téléchargez [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest), décompressez-le dans un dossier à vous, par exemple dans Documents, et ouvrez `Plume.exe`. Il n'y a rien à installer.
- **Mac** (macOS 12 ou ultérieur) : ouvrez le fichier [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) et glissez Plume dans Applications.
- **Linux** (Ubuntu 22.04, Debian 12 ou aussi récent, sur Intel, AMD ou ARM) : décompressez le fichier [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) et ouvrez `plume`.
- **Android** (11 ou ultérieur) : ouvrez le fichier [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) sur le téléphone et autorisez son installation.
- **iPhone et iPad** (iOS 17 ou ultérieur) : il n'est pas sur l'App Store, mais un compte Apple gratuit suffit pour mettre le fichier [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) sur votre propre appareil, avec un programme comme AltStore ou Sideloadly qui le signe pour vous. Apple oblige à le renouveler tous les 7 jours, ou une fois par an avec un compte développeur payant. Il n'a pas encore été essayé sur un vrai iPhone.

Plume vous prévient quand il y a une nouvelle version : dites oui et il la télécharge, vérifie son authenticité et l'installe, en gardant vos onglets, mots de passe et réglages. Sur iPhone et iPad, il prévient seulement. Pour le savoir, il interroge GitHub une fois par jour ; vous pouvez le désactiver dans les réglages.

Dans les réglages, vous pouvez en faire votre navigateur par défaut, sauf sur iPhone et iPad. L'app pour Mac est signée et notarisée par Apple. Sous Windows et Android, le système peut vous avertir la première fois. Téléchargez Plume uniquement depuis ce dépôt : chaque version indique le SHA-256 de ses fichiers pour que vous puissiez les vérifier.

## En chiffres
| | |
|---|---|
| Temps d'ouverture | 0.1 s |
| Mémoire, onglet vide | 9 MB |
| Mémoire, un article de Wikipédia | 48 MB |
| Mémoire, dix onglets | 227 MB |

Mesuré sur un PC de bureau sous Windows 11, en additionnant la mémoire privée de tous les processus de Plume. Le résultat varie selon la machine.

## Ce qu'il ne fait pas encore
- Sur Mac, Linux, Android et iPhone, il vient d'arriver : il a été essayé sur des machines virtuelles, un émulateur et un simulateur, pas sur beaucoup de vrais appareils. Les graphismes 3D y sont dessinés par le processeur, donc les jeux lourds sont lents.
- Pas de vidéo protégée contre la copie (Netflix et similaires) ni d'appels vidéo.
- Les vidéos YouTube peuvent s'arrêter après environ 45 secondes.
- Certains sites s'affichent différemment ou ont des parties qui ne marchent pas. Si vous en trouvez un, ouvrez un ticket.
- Il est jeune et aucune équipe externe n'a audité sa sécurité.

## Pour les développeurs
Avec Rust installé, ceci crée `Plume.exe` à côté des dossiers `listas` et `extensiones`. Pour Linux, `cargo build --release` dans `rust` ; pour Mac, iPhone et Android, `apple/build.py` et `android/build.py`. Aucune dépendance à télécharger. Les commentaires du code sont en espagnol.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Soutenir
Plume est gratuit et sans publicité. S'il vous plaît et que vous voulez remercier le travail, vous pouvez [m'offrir un café sur Ko-fi](https://ko-fi.com/adriamartin). Merci !

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
