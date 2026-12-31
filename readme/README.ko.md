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
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <b>한국어</b> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Windows용 다운로드</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/ko/">웹사이트</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">문제 신고</a> ·
  <a href="https://ko-fi.com/adriamartin">후원하기</a>
</p>

<p align="center">
  <img src="../docs/img/ko.png" width="820" alt="새 탭 페이지를 표시한 Plume">
</p>

## 주요 기능
- **자체 엔진.** HTML, CSS, JavaScript, WebAssembly, 3D 그래픽, 동영상, 소리까지 모두 처음부터 작성했습니다. Chromium, Gecko, WebKit, 외부 라이브러리 없이 Rust와 Windows에 있는 기능만 사용합니다.
- **빠르고 작습니다.** 약 0.1초 만에 열리고 빈 탭에서 약 9MB의 메모리를 사용합니다. 백그라운드 탭은 잠들어 메모리를 비웁니다.
- **광고 없음.** 차단기가 내장되어 있으며 EasyList 목록을 사용합니다. 방패를 한 번 클릭하면 사이트별로 끌 수 있습니다.
- **사이트마다 별도 공간.** 각 사이트는 파일에 접근할 수 없는 별도 프로세스에서 실행되며, 네트워크와 그래픽 카드도 각자의 프로세스를 가집니다.
- **아무에게도 알리지 않습니다.** 원격 측정, 계정, 자체 서버가 없습니다. 방문 기록, 로그인, 비밀번호는 Windows 계정으로 암호화되어 PC에만 남습니다.
- **확장 프로그램.** Manifest V2 및 V3 확장 프로그램을 폴더에서 불러옵니다. 아직 모든 API를 지원하지는 않아 일부는 작동하지 않습니다.
- **일상 기능.** PDF 뷰어, 인쇄, 다운로드, 비밀번호 저장, 비공개 창, 즐겨찾기, 탭 복원, 어두운 테마, 사이트별 확대, 다른 브라우저에서 가져오기.
- **내 언어로.** 11개 언어를 지원하며 Windows의 언어 또는 직접 선택한 언어를 따릅니다.

## 설치
1. [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest)을 내려받아 문서 폴더 등 본인 폴더에 압축을 풉니다.
2. `Plume.exe`를 엽니다. 설치할 것이 없습니다.
3. 설정에서 바로가기를 만들고 기본 브라우저로 지정할 수 있습니다.

디지털 서명이 없어 처음 실행할 때 Windows에서 경고할 수 있습니다. 반드시 이 저장소에서만 내려받으세요. 각 릴리스에 확인용 SHA-256이 있습니다.

## 숫자로 보기
| | |
|---|---|
| 여는 시간 | 0.1 s |
| 메모리, 빈 탭 | 9 MB |
| 메모리, 위키백과 문서 | 48 MB |
| 메모리, 탭 10개 | 227 MB |

Windows 11 데스크톱 PC 한 대에서 Plume의 모든 프로세스의 전용 메모리를 합산해 측정했습니다. 환경에 따라 다릅니다.

## 아직 안 되는 것
- 64비트 Windows만 지원하며 Windows 11에서 테스트했습니다. 엔진은 Linux에서도 테스트를 통과하지만 아직 창이 없고, macOS, Android, iOS용은 없습니다.
- 복사 방지 동영상(Netflix 등)과 영상 통화는 지원하지 않습니다.
- YouTube 동영상은 약 45초 후 멈출 수 있습니다.
- 일부 사이트는 다르게 보이거나 작동하지 않는 부분이 있습니다. 발견하면 이슈로 알려 주세요.
- 아직 초기 단계이며 외부 팀의 보안 감사를 받지 않았습니다.

## 개발자용
Rust가 설치되어 있으면 다음 명령으로 `listas`와 `extensiones` 폴더 옆에 `Plume.exe`가 만들어집니다. 내려받을 의존성은 없습니다. 코드 주석은 스페인어입니다.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## 후원
Plume은 무료이고 광고가 없습니다. 마음에 들어 고마움을 전하고 싶다면 [Ko-fi에서 커피 한 잔](https://ko-fi.com/adriamartin)을 사 주세요. 감사합니다!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
