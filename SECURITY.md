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
- Each site runs in its own Windows AppContainer process, without access to your files, your network or other sites.
- The network lives in another process, and so does the graphics card.
- History, sessions and passwords are stored on your computer, encrypted with your Windows account.
- `unsafe` code is denied everywhere except in the folder that talks to the operating system (`rust/src/plat`).

## What to keep in mind
Plume is young, it is the work of one person and no outside team has audited it.
