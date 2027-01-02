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

## Encoding Standard
`rust/src/datos/letras.bin` is made with `tools/charsets.py` from the tables of the [Encoding Standard](https://encoding.spec.whatwg.org/),
which say what the bytes of older pages mean. Copyright © WHATWG (Apple, Google, Mozilla, Microsoft), under the
[Creative Commons Attribution 4.0 International License](https://creativecommons.org/licenses/by/4.0/). The tables are packed into a smaller format; what they say is not changed.

## HTML Standard
`rust/src/datos/entidades.txt` is the table of named characters (`&eacute;`) of the [HTML Standard](https://html.spec.whatwg.org/multipage/named-characters.html).
Copyright © WHATWG (Apple, Google, Mozilla, Microsoft), under the [Creative Commons Attribution 4.0 International License](https://creativecommons.org/licenses/by/4.0/). It is packed into a smaller format; what it says is not changed.

## Unicode
`rust/src/datos/unicode.bin` and `rust/src/datos/normas.bin` are made with `tools/unicode.py` and `tools/norms.py` from the data files of the
[Unicode Character Database](https://www.unicode.org/ucd/) and of [IDNA](https://www.unicode.org/Public/idna/), which say what each letter of every script is,
which ones are the same and which can be in the name of a site. They come under the Unicode License v3:

```
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2027 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```

## Names
Chrome, Firefox, Windows, YouTube, Netflix and other names belong to their owners.
Plume is not affiliated with or endorsed by any of them.
