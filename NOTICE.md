# Third-party material

Plume has no library dependencies: it is written in Rust with its standard library and the functions that Windows already has.

## Filter lists
`listas/easylist.txt` and `listas/easylist-es.txt` are unmodified copies of [EasyList](https://easylist.to/) and EasyList Spanish,
by The EasyList authors (https://easylist.to/), under the
[GNU General Public License v3 or later](https://www.gnu.org/licenses/gpl-3.0.html) or
[Creative Commons Attribution-ShareAlike 3.0 Unported](https://creativecommons.org/licenses/by-sa/3.0/) or later, at your choice.
They are separate files, read by the browser when it runs, and the MIT license of this repository does not cover them.

## Public Suffix List
`rust/src/datos/sufijos.txt` is made with `tools/suffixes.py` from the [Public Suffix List](https://publicsuffix.org/), a data file
maintained by Mozilla and its community, under the [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/), which also covers this copy.
It says under which names each site has a different owner (`co.uk`, `github.io`), so that none of them can touch the cookies of another.

## Tables from public standards
Some files in `rust/src/datos` hold tables that the standards publish so that anyone can implement them,
such as the Brotli dictionary of [RFC 7932](https://www.rfc-editor.org/rfc/rfc7932).

## Names
Chrome, Firefox, Windows, YouTube, Netflix and other names belong to their owners.
Plume is not affiliated with or endorsed by any of them.
