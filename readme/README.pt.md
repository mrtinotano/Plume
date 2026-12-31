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
  <b>Português (Brasil)</b> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mrtinotano/Plume/releases/latest"><b>Baixar para Windows</b></a> ·
  <a href="https://mrtinotano.github.io/Plume/pt/">Site</a> ·
  <a href="https://github.com/mrtinotano/Plume/issues/new/choose">Relatar um problema</a> ·
  <a href="https://ko-fi.com/adriamartin">Doar</a>
</p>

<p align="center">
  <img src="../docs/img/pt.png" width="820" alt="Plume com a página de nova guia">
</p>

## O que ele traz
- **Motor próprio.** HTML, CSS, JavaScript, WebAssembly, gráficos 3D, vídeo e som, tudo escrito do zero. Sem Chromium, sem Gecko, sem WebKit e sem bibliotecas de terceiros: só Rust e o que o Windows já traz.
- **Rápido e pequeno.** Abre em cerca de um décimo de segundo e usa cerca de 9 MB de memória com uma guia vazia. As guias em segundo plano dormem para liberar memória.
- **Sem anúncios.** O bloqueador já vem incluído e usa as listas da EasyList. Desative-o em um site com um clique no escudo.
- **Cada site na sua caixa.** Cada site roda em um processo separado sem acesso aos seus arquivos, e a rede e a placa de vídeo têm os seus.
- **Não conta nada a ninguém.** Sem telemetria, sem contas e sem servidores próprios. Histórico, sessões e senhas ficam no seu PC, criptografados com sua conta do Windows.
- **Extensões.** Carrega extensões Manifest V2 e V3 de uma pasta. Nem todas as APIs existem ainda, então algumas não vão funcionar.
- **O dia a dia.** Leitor de PDF, impressão, downloads, senhas salvas, janelas privadas, favoritos, restauração de guias, tema escuro, zoom por site e importação de outro navegador.
- **No seu idioma.** O navegador fala 11 idiomas e segue o do Windows, ou o que você escolher.

## Instalar
1. Baixe [`Plume.zip`](https://github.com/mrtinotano/Plume/releases/latest) e extraia em uma pasta sua, por exemplo em Documentos.
2. Abra `Plume.exe`. Não há nada para instalar.
3. Em Configurações você pode criar atalhos e torná-lo seu navegador padrão.

O programa não tem assinatura digital, então o Windows pode avisar na primeira vez. Baixe só deste repositório: cada versão traz o SHA-256 do arquivo para você conferir.

## Em números
| | |
|---|---|
| Tempo para abrir | 0.1 s |
| Memória, guia vazia | 9 MB |
| Memória, um artigo da Wikipédia | 48 MB |
| Memória, dez guias | 227 MB |

Medido em um PC de mesa com Windows 11, somando a memória privada de todos os processos do Plume. No seu vai variar.

## O que ainda não faz
- Só Windows de 64 bits. É testado no Windows 11. O motor também passa nos testes no Linux, mas lá ainda não tem janela, e não há nada para macOS, Android ou iOS.
- Nada de vídeo com proteção anticópia (Netflix e similares) nem videochamadas.
- Os vídeos do YouTube podem parar depois de uns 45 segundos.
- Alguns sites aparecem diferentes ou têm partes que não funcionam. Se encontrar um, avise nas issues.
- É novo, e nenhuma equipe externa auditou a segurança dele.

## Para desenvolvedores
Com o Rust instalado, isto cria `Plume.exe` ao lado das pastas `listas` e `extensiones`. Não há dependências para baixar. Os comentários do código estão em espanhol.

```powershell
git clone https://github.com/mrtinotano/Plume
powershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1
```

## Apoiar
O Plume é grátis e sem anúncios. Se você gostou e quer agradecer o trabalho, pode [me pagar um café no Ko-fi](https://ko-fi.com/adriamartin). Obrigado!

<a href="https://ko-fi.com/adriamartin"><img src="https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
