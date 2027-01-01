<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="../docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>Um navegador leve como uma pena.</b><br>
  Motor próprio, escrito do zero em Rust. Sem Chromium, sem telemetria e com bloqueador de anúncios.
</p>

<p align="center">
  <a href="https://mrtinotano.github.io/Plume/pt/"><img src="https://img.shields.io/badge/web-Plume-7a5cff?style=flat-square" alt="Site"></a>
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
  <b>Português (Brasil)</b> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Baixar</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/pt/">Site</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Relatar um problema</a> ·
  <a href="https://ko-fi.com/adriamartin">Doar</a>
</p>

<p align="center">
  <img src="../docs/img/pt.png" width="820" alt="Plume com a página de nova guia">
</p>

## O que ele traz
- **Motor próprio.** HTML, CSS, JavaScript, WebAssembly, gráficos 3D, vídeo e som, tudo escrito do zero. Sem Chromium, sem Gecko, sem WebKit e sem bibliotecas de terceiros: só Rust e o que cada sistema já traz.
- **Rápido e pequeno.** No Windows, abre em cerca de um décimo de segundo e usa cerca de 9 MB de memória com uma guia vazia. As guias em segundo plano dormem para liberar memória.
- **Sem anúncios.** O bloqueador já vem incluído e usa as listas da EasyList. Desative-o em um site com um clique no escudo.
- **Cada site na sua caixa.** Cada site roda em um processo separado, sem acesso aos seus arquivos. iPhone e iPad são a exceção: neles, todo o Plume roda em um único processo.
- **Não conta nada a ninguém.** Sem telemetria, sem contas e sem servidores próprios. Histórico, sessões e senhas ficam no seu aparelho, criptografados.
- **Extensões.** Carrega extensões Manifest V2 e V3: de uma pasta ou, em celulares e no Mac, do arquivo .zip ou .crx. Ainda não tem todas as APIs, então algumas não vão funcionar.
- **O dia a dia.** Leitor de PDF, impressão, downloads, senhas salvas, janelas privadas, favoritos, restauração de guias, tema escuro, zoom por site e importação de outro navegador.
- **No seu idioma.** O navegador fala 11 idiomas e segue o do seu sistema, ou o que você escolher.

## Instalar
- **Windows**: baixe [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest), descompacte em uma pasta sua, por exemplo dentro de Documentos, e abra `Plume.exe`. Não há nada para instalar.
- **Mac** (macOS 12 ou posterior): abra o arquivo [`.dmg`](https://github.com/mrtinotano/Plume/releases/latest) e arraste o Plume para Aplicativos.
- **Linux** (Ubuntu 22.04, Debian 12 ou igualmente recente, com Intel, AMD ou ARM): descompacte o arquivo [`.tar.gz`](https://github.com/mrtinotano/Plume/releases/latest) e abra `plume`.
- **Android** (11 ou posterior): abra o arquivo [`.apk`](https://github.com/mrtinotano/Plume/releases/latest) no celular e permita a instalação.
- **iPhone e iPad** (iOS 17 ou posterior): não está na App Store, mas basta uma conta Apple gratuita para colocar o arquivo [`.ipa`](https://github.com/mrtinotano/Plume/releases/latest) no seu próprio aparelho, com um programa como AltStore ou Sideloadly, que o assina para você. A Apple obriga a renová-lo a cada 7 dias, ou uma vez por ano com uma conta de desenvolvedor paga. Ainda não foi testado em um iPhone de verdade.

O Plume avisa quando há uma nova versão: diga que sim e ele a baixa, confere se é autêntica e a instala, mantendo suas guias, senhas e ajustes. No iPhone e no iPad ele só avisa. Para saber, pergunta ao GitHub uma vez por dia; você pode desativar isso nas configurações.

Nas configurações você pode torná-lo seu navegador padrão, exceto no iPhone e no iPad. O app para Mac é assinado e autenticado pela Apple. No Windows e no Android, o sistema pode avisar na primeira vez. Baixe o Plume só deste repositório: cada versão traz o SHA-256 dos seus arquivos para você conferir.

## Em números
| | |
|---|---|
| Tempo para abrir | 0.1 s |
| Memória, guia vazia | 9 MB |
| Memória, um artigo da Wikipédia | 48 MB |
| Memória, dez guias | 227 MB |

Medido em um PC de mesa com Windows 11, somando a memória privada de todos os processos do Plume. No seu vai variar.

## O que ainda não faz
- No Mac, Linux, Android e iPhone ele acabou de chegar: foi testado em máquinas virtuais, um emulador e um simulador, não em muitos aparelhos reais. Neles, os gráficos 3D são desenhados pelo processador, então jogos pesados ficam lentos.
- Nada de vídeo com proteção anticópia (Netflix e similares) nem videochamadas.
- Os vídeos do YouTube podem parar depois de uns 45 segundos.
- Alguns sites aparecem diferentes ou têm partes que não funcionam. Se encontrar um, avise nas issues.
- É novo, e nenhuma equipe externa auditou a segurança dele.

## Para desenvolvedores
Com o Rust instalado, isto cria `Plume.exe` ao lado das pastas `listas` e `extensiones`. Para Linux, `cargo build --release` em `rust`; para Mac, iPhone e Android, `apple/build.py` e `android/build.py`. Não há dependências para baixar. Os comentários do código estão em espanhol.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Apoiar
O Plume é grátis e sem anúncios. Se você gostou e quer agradecer o trabalho, pode [me pagar um café no Ko-fi](https://ko-fi.com/adriamartin). Obrigado!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
