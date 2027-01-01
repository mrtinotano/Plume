# Security

## Reporting a vulnerability
Please report it in private, not in a public issue:
[Report a vulnerability](https://github.com/mrtinotano/Plume/security/advisories/new) (the repository's Security tab).

Only the latest release is supported: a fix goes into the next one.

## Getting Plume
- The only official download is this repository's [Releases](https://github.com/mrtinotano/Plume/releases/latest) page.
  A copy from anywhere else cannot be told from the real one.
- The Mac app is signed and notarized by Apple, and the Android one is always signed with the same key. The Windows and Linux programs have no certificate that the
  system knows. Each release lists the SHA-256 of its files; to check yours, `Get-FileHash Plume.zip` on Windows, `shasum -a 256` on a Mac and `sha256sum` on Linux.
- **Updates.** Once a day, and when you ask in Settings, Plume downloads from the latest release a short text with its version and the SHA-256 of its files.
  GitHub gets what any request tells: your IP address and that it is Plume, without cookies. You can turn it off in Settings.
  The text is signed with a key that is not on GitHub, and Plume only takes a file that is in it, whole and newer than itself. On a computer,
  the launcher checks it again before replacing the program; on Android the system installs it and asks you. A copy from a store is updated by the store.

## How it is built
Everywhere:
- An internet site cannot reach your home network or this computer; a link that leads there asks you first.
- Encrypted connections are made by the operating system, with its own certificates. A certificate that is expired, self-signed or belongs to another site is refused, and there is no button to go on anyway.
- History, sessions and passwords are stored on your device, encrypted. You can add a master password.
- `unsafe` code is denied everywhere except in the folder that talks to the operating system (`rust/src/plat`).

What each system adds:

| | Sites and extensions | Network | Window | Key to what is stored |
|---|---|---|---|---|
| Windows | Each in its own AppContainer process, without access to your files, your network or other sites; the graphics card, in another | Its own process. A separate one starts only when you open a device on your network | Boxed: a small launcher outside hands it only the files you pick | Your Windows account |
| Linux | Each in its own process, closed with seccomp and Landlock | Its own process, also closed | Boxed: it can only read, and a launcher writes | A file only your account can read |
| Mac | Each in its own process, closed with the system's sandbox | Its own process, also closed | Not boxed | A file only your account can read |
| Android | Each in its own process, closed with seccomp | With the window, inside the app's own box | Inside the app's own box | A file only the app can read |
| iPhone, iPad | All in one process: the system does not allow more | In that same process | Inside the app's own box | A file only the app can read |

- On Windows and Linux, before a program is saved to Downloads, the launcher asks you from outside the box. Seeing a saved password asks Windows, the Mac or the phone to check it is you.

## What to keep in mind
Plume is young, it is the work of one person and no outside team has audited it.
On a computer, a program already running under your account can read the browser's memory while it is open; no browser can prevent that on its own.
