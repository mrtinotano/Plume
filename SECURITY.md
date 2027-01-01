# Security

## Reporting a vulnerability
Please report it in private, not in a public issue:
[Report a vulnerability](https://github.com/mrtinotano/Plume/security/advisories/new) (the repository's Security tab).

Only the latest release is supported: a fix goes into the next one.

## Getting Plume
- The only official download is this repository's [Releases](https://github.com/mrtinotano/Plume/releases/latest) page.
  A copy from anywhere else cannot be told from the real one.
- The program is not digitally signed. Each release lists the SHA-256 of its file; to check yours:
  `Get-FileHash Plume.zip`

## How it is built
- Each site and each extension runs in its own Windows AppContainer process, without access to your files, your network or other sites.
- The network lives in another process, and so does the graphics card. The browser window is boxed too: a small launcher outside hands it only the files you pick.
- An internet site cannot reach your home network or this computer; a link that leads there asks you first. The process that talks to the internet has no way in either: a separate one starts only when you open a device on your network.
- History, sessions and passwords are stored on your computer, encrypted with your Windows account. Seeing a saved password asks Windows to check it is you, and you can add a master password.
- Before a program is saved to Downloads, the launcher asks you from outside the box.
- `unsafe` code is denied everywhere except in the folder that talks to the operating system (`rust/src/plat`).

## What to keep in mind
Plume is young, it is the work of one person and no outside team has audited it.
A program already running under your Windows account can read the browser's memory while it is open; no browser can prevent that on its own.
