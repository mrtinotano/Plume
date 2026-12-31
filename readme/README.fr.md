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
  <a href="https://github.com/mrtinotano/Plume/releases"><img src="https://img.shields.io/github/downloads/mrtinotano/Plume/total?style=flat-square&color=4a4a4a" alt="downloads"></a>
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
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Télécharger pour Windows</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/fr/">Site web</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Signaler un problème</a> ·
  <a href="https://ko-fi.com/adriamartin">Faire un don</a>
</p>

<p align="center">
  <img src="../docs/img/fr.png" width="820" alt="Plume affichant sa page de nouvel onglet">
</p>

## Ce qu'il offre
- **Son propre moteur.** HTML, CSS, JavaScript, WebAssembly, graphismes 3D, vidéo et son, tout est écrit de zéro. Ni Chromium, ni Gecko, ni WebKit, ni bibliothèques tierces : seulement Rust et ce que Windows contient déjà.
- **Rapide et petit.** Il s'ouvre en un dixième de seconde environ et utilise environ 9 Mo de mémoire avec un onglet vide. Les onglets en arrière-plan s'endorment pour libérer de la mémoire.
- **Publicités bloquées.** Le bloqueur est intégré et utilise les listes EasyList. Un clic sur le bouclier le désactive pour un site.
- **Chaque site dans sa boîte.** Chaque site tourne dans un processus séparé sans accès à vos fichiers ; le réseau et la carte graphique ont le leur.
- **Il ne raconte rien.** Ni télémétrie, ni compte, ni serveur. L'historique, les sessions et les mots de passe restent sur votre PC, chiffrés avec votre compte Windows.
- **Extensions.** Charge des extensions Manifest V2 et V3 depuis un dossier. Toutes les API ne sont pas encore là, certaines ne marcheront donc pas.
- **Le quotidien.** Lecteur PDF, impression, téléchargements, mots de passe enregistrés, fenêtres privées, favoris, restauration des onglets, thème sombre, zoom par site et importation depuis un autre navigateur.
- **Dans votre langue.** Le navigateur parle 11 langues et suit celle de Windows, ou celle que vous choisissez.

## Installer
1. Téléchargez [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) et décompressez-le dans un dossier à vous, par exemple dans Documents.
2. Ouvrez `Plume.exe`. Il n'y a rien à installer.
3. Dans Paramètres, vous pouvez créer des raccourcis et en faire votre navigateur par défaut.

Le programme n'est pas signé numériquement : Windows peut donc afficher un avertissement la première fois. Téléchargez-le uniquement depuis ce dépôt : chaque version indique le SHA-256 de son fichier pour le vérifier.

## En chiffres
| | |
|---|---|
| Temps d'ouverture | 0.1 s |
| Mémoire, onglet vide | 9 MB |
| Mémoire, un article de Wikipédia | 48 MB |
| Mémoire, dix onglets | 227 MB |

Mesuré sur un PC de bureau sous Windows 11, en additionnant la mémoire privée de tous les processus de Plume. Le résultat varie selon la machine.

## Ce qu'il ne fait pas encore
- Windows 64 bits uniquement. Il est testé sous Windows 11. Le moteur réussit aussi ses tests sous Linux, mais sans fenêtre pour l'instant, et rien n'existe pour macOS, Android ou iOS.
- Pas de vidéo protégée contre la copie (Netflix et similaires) ni d'appels vidéo.
- Les vidéos YouTube peuvent s'arrêter après environ 45 secondes.
- Certains sites s'affichent différemment ou ont des parties qui ne marchent pas. Si vous en trouvez un, ouvrez un ticket.
- Il est jeune et aucune équipe externe n'a audité sa sécurité.

## Pour les développeurs
Avec Rust installé, ceci crée `Plume.exe` à côté des dossiers `listas` et `extensiones`. Aucune dépendance à télécharger. Les commentaires du code sont en espagnol.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Soutenir
Plume est gratuit et sans publicité. S'il vous plaît et que vous voulez remercier le travail, vous pouvez [m'offrir un café sur Ko-fi](https://ko-fi.com/adriamartin). Merci !

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
