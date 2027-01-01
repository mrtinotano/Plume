<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>깃털처럼 가벼운 브라우저.</b><br>
  Rust로 처음부터 작성한 자체 엔진. Chromium도 원격 측정도 없고, 광고 차단기가 포함되어 있습니다.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/ko/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="웹사이트"></a>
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
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <b>한국어</b> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>다운로드</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/ko/">웹사이트</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">문제 신고</a> ·
  <a href="https://ko-fi.com/adriamartin">후원하기</a>
</p>

<p align="center">
  <img src="../docs/img/ko.png" width="820" alt="새 탭 페이지를 표시한 Plume">
</p>

## 주요 기능
- **자체 엔진.** HTML, CSS, JavaScript, WebAssembly, 3D 그래픽, 동영상, 소리까지 모두 처음부터 작성했습니다. Chromium, Gecko, WebKit, 외부 라이브러리 없이 Rust와 각 시스템에 있는 기능만 사용합니다.
- **빠르고 작습니다.** Windows에서는 약 0.1초 만에 열리고 빈 탭에서 약 9MB의 메모리를 사용합니다. 백그라운드 탭은 잠들어 메모리를 비웁니다.
- **광고 없음.** 차단기가 내장되어 있으며 EasyList 목록을 사용합니다. 방패를 한 번 클릭하면 사이트별로 끌 수 있습니다.
- **사이트마다 격리.** 각 사이트는 파일에 접근할 수 없는 별도의 프로세스에서 실행됩니다. iPhone과 iPad는 예외로, Plume 전체가 하나의 프로세스에서 실행됩니다.
- **아무에게도 알리지 않음.** 원격 측정도, 계정도, 자체 서버도 없습니다. 방문 기록, 세션, 비밀번호는 암호화되어 기기에만 남습니다.
- **확장 프로그램.** Manifest V2와 V3 확장 프로그램을 폴더에서, 휴대전화와 Mac에서는 .zip 또는 .crx 파일에서 불러옵니다. 아직 모든 API가 있는 것은 아니어서 일부는 작동하지 않습니다.
- **일상 기능.** PDF 뷰어, 인쇄, 다운로드, 비밀번호 저장, 비공개 창, 즐겨찾기, 탭 복원, 어두운 테마, 사이트별 확대, 다른 브라우저에서 가져오기.
- **내 언어로.** 11개 언어를 지원하며 시스템의 언어 또는 직접 선택한 언어를 따릅니다.

## 설치
- **Windows**: [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest)을 내려받아 문서 폴더 같은 자기 폴더에 압축을 풀고 `Plume.exe`를 엽니다. 설치할 것은 없습니다.
- **Mac**(macOS 12 이상): [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) 파일을 열고 Plume을 응용 프로그램으로 끌어다 놓습니다.
- **Linux**(Ubuntu 22.04, Debian 12 또는 그만큼 최신 버전, Intel·AMD·ARM): [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) 파일의 압축을 풀고 `plume`을 엽니다.
- **Android**(11 이상): 휴대전화에서 [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) 파일을 열고 설치를 허용합니다.
- **iPhone과 iPad**(iOS 17 이상): App Store에는 없지만, 무료 Apple 계정만 있으면 대신 서명해 주는 AltStore나 Sideloadly 같은 프로그램으로 [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) 파일을 자기 기기에 넣을 수 있습니다. Apple 규정상 7일마다, 유료 개발자 계정이면 1년에 한 번 갱신해야 합니다. 실제 iPhone에서는 아직 시험하지 않았습니다.

새 버전이 나오면 Plume이 알려 줍니다. 승낙하면 내려받아 진짜인지 확인하고 설치하며, 탭과 비밀번호, 설정은 그대로 둡니다. iPhone과 iPad에서는 알려 주기만 합니다. 이를 위해 하루에 한 번 GitHub에 확인하며, 설정에서 끌 수 있습니다.

설정에서 기본 브라우저로 지정할 수 있습니다(iPhone과 iPad 제외). Mac 앱은 서명되고 Apple의 공증을 받았습니다. Windows와 Android에서는 처음에 시스템이 경고할 수 있습니다. 반드시 이 저장소에서만 내려받으세요. 확인할 수 있도록 각 릴리스에 파일의 SHA-256을 적어 둡니다.

## 숫자로 보기
| | |
|---|---|
| 여는 시간 | 0.1 s |
| 메모리, 빈 탭 | 9 MB |
| 메모리, 위키백과 문서 | 48 MB |
| 메모리, 탭 10개 | 227 MB |

Windows 11 데스크톱 PC 한 대에서 Plume의 모든 프로세스의 전용 메모리를 합산해 측정했습니다. 환경에 따라 다릅니다.

## 아직 안 되는 것
- Mac, Linux, Android, iPhone용은 이제 막 나왔습니다. 가상 머신, 에뮬레이터, 시뮬레이터에서 시험했으며 많은 실제 기기에서 시험하지는 않았습니다. 여기서는 3D 그래픽을 프로세서가 그리므로 무거운 게임은 느립니다.
- 복사 방지 동영상(Netflix 등)과 영상 통화는 지원하지 않습니다.
- YouTube 동영상은 약 45초 후 멈출 수 있습니다.
- 일부 사이트는 다르게 보이거나 작동하지 않는 부분이 있습니다. 발견하면 이슈로 알려 주세요.
- 아직 초기 단계이며 외부 팀의 보안 감사를 받지 않았습니다.

## 개발자용
Rust가 설치되어 있으면 이 명령으로 `listas`와 `extensiones` 폴더 옆에 `Plume.exe`가 만들어집니다. Linux는 `rust`에서 `cargo build --release`, Mac·iPhone·Android는 `apple/build.py`와 `android/build.py`를 사용합니다. 내려받을 의존성은 없습니다. 코드 주석은 스페인어입니다.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 후원
Plume은 무료이고 광고가 없습니다. 마음에 들어 고마움을 전하고 싶다면 [Ko-fi에서 커피 한 잔](https://ko-fi.com/adriamartin)을 사 주세요. 감사합니다!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
