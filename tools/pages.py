"""Writes README.md, readme/README.<lang>.md and the website in docs/, in Plume's 11 languages, from pages.txt.
Run: python tools/pages.py"""
import html
import json
import os
import re

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
REPO = "https://github.com/mrtinotano/Plume"
WEB = "https://mrtinotano.github.io/Plume/"
KOFI = "https://ko-fi.com/adriamartin"
REL, ISS = REPO + "/releases/latest", REPO + "/issues/new/choose"
# code of README and website folder, name, hreflang
LANGS = [("en", "English", "en"), ("es", "Español", "es"), ("fr", "Français", "fr"), ("de", "Deutsch", "de"), ("it", "Italiano", "it"),
         ("pt", "Português (Brasil)", "pt-BR"), ("ru", "Русский", "ru"), ("ja", "日本語", "ja"), ("ko", "한국어", "ko"),
         ("zh", "简体中文", "zh-Hans"), ("zh-TW", "繁體中文", "zh-Hant")]
NUM = [("n1", "0.1 s"), ("n2", "9 MB"), ("n3", "48 MB"), ("n4", "227 MB")]
BUILD = "git clone https://github.com/mrtinotano/Plume\npowershell -ExecutionPolicy Bypass -File Plume/rust/compilar.ps1"


def texts():
    out, key = {}, None
    for line in open(os.path.join(ROOT, "tools", "pages.txt"), encoding="utf-8").read().split("\n"):
        if line.startswith("# "):
            key = line[2:]
            out[key] = []
        elif line:
            out[key].append(line)
    for k, v in out.items():
        assert len(v) == len(LANGS), k
    return out


T = texts()


FILE = r"<code>([^<]*(?:zip|dmg|gz|apk|ipa))</code>"


def readme(i):
    code = LANGS[i][0]
    t = lambda k: re.sub(r"</?code>", "`", T[k][i])
    up = "" if i == 0 else "../"
    path = lambda c: ("README.md" if c == "en" else "readme/README.%s.md" % c) if i == 0 else ("../README.md" if c == "en" else "README.%s.md" % c)
    page = url(i)
    b = "https://img.shields.io/"
    langs = " ·\n  ".join("<b>%s</b>" % n if c == code else '<a href="%s">%s</a>' % (path(c), n) for c, n, _ in LANGS)
    feats = "\n".join("- **%s.** %s" % tuple(t("f%d" % n).split("|")) for n in range(1, 9))
    nums = "\n".join("| %s | %s |" % (t(k), v) for k, v in NUM)
    return f"""<!-- Written by tools/pages.py: edit there, not here. -->
<p align="center">
  <img src="{up}docs/icon.svg" width="96" height="96" alt="Plume">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <b>{t("tag")}</b><br>
  {t("sub")}
</p>

<p align="center">
  <a href="{page}"><img src="{b}badge/web-Plume-7a5cff?style=flat-square" alt="{t("site")}"></a>
  <a href="{REL}"><img src="{b}github/v/release/mrtinotano/Plume?style=flat-square&color=7a5cff" alt="release"></a>
  <a href="{REPO}/releases"><img src="{b}endpoint?url=https%3A%2F%2Fmrtinotano.github.io%2FPlume%2Fdownloads.json&style=flat-square" alt="downloads"></a>
  <img src="{b}badge/languages-11-4a4a4a?style=flat-square" alt="11">
  <a href="{up}LICENSE"><img src="{b}github/license/mrtinotano/Plume?style=flat-square&color=4a4a4a" alt="MIT"></a>
  <a href="{KOFI}"><img src="{b}badge/Ko--fi-support-FF5E5B?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center">
  {langs}
</p>

<p align="center">
  <a href="{REL}"><b>{t("dl")}</b></a> ·
  <a href="{page}">{t("site")}</a> ·
  <a href="{ISS}">{t("report")}</a> ·
  <a href="{KOFI}">{t("donate")}</a>
</p>

<p align="center">
  <img src="{up}docs/img/{code}.png" width="820" alt="{t("shot")}">
</p>

## {t("h_feat")}
{feats}

## {t("h_inst")}
{chr(10).join("- " + re.sub("</?b>", "**", re.sub("</?code>", "`", re.sub(FILE, r"[`\1`](%s)" % REL, T["i%d" % n][i]))) for n in range(1, 6))}

{t("i_up")}

{t("i6")} {t("i_note")}

## {t("h_num")}
| | |
|---|---|
{nums}

{t("n_note")}

## {t("h_lim")}
{chr(10).join("- " + t("l%d" % n) for n in range(1, 6))}

## {t("h_dev")}
{t("dev")}

```powershell
{BUILD}
```

## {t("h_sup")}
{re.sub("<a>(.*?)</a>", lambda m: "[%s](%s)" % (m[1], KOFI), t("sup"))}

<a href="{KOFI}"><img src="{b}badge/Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ko-fi"></a>
"""


CSS = """:root{color-scheme:light dark;--bg:#fcfaff;--ink:#241a33;--soft:#5f5470;--line:#e4dcf0;--key:#5b35d5;--keyh:#4a27bb;--on:#fff;--tint:#f3edfc}
@media(prefers-color-scheme:dark){:root{--bg:#17111f;--ink:#f1ebf9;--soft:#b3a7c6;--line:#352a45;--key:#b79bff;--keyh:#cdb8ff;--on:#1b1030;--tint:#211930}}
*{box-sizing:border-box}html{scroll-behavior:smooth}@media(prefers-reduced-motion:reduce){html{scroll-behavior:auto}}
body{margin:0;background:var(--bg);color:var(--ink);font:1.0625rem/1.65 "Segoe UI Variable Text","Segoe UI",system-ui,-apple-system,Roboto,"Noto Sans",sans-serif}
header,main,footer{max-width:68rem;margin:auto;padding:0 1.5rem}
header{display:flex;align-items:center;gap:.6rem;padding-top:1.25rem;padding-bottom:1.25rem}
header .me{display:flex;align-items:center;gap:.5rem;color:inherit;text-decoration:none;font-size:1.3rem;font-weight:600;margin-right:auto}header svg{width:1.9rem;height:1.9rem}
details{position:relative}summary{cursor:pointer;list-style:none;padding:.5rem .9rem;border:1px solid var(--line);border-radius:.5rem}summary::-webkit-details-marker{display:none}summary:after{content:"";display:inline-block;width:.4em;height:.4em;margin:0 0 .2em .55em;border:solid;border-width:0 2px 2px 0;transform:rotate(45deg)}
details ul{position:absolute;right:0;z-index:2;margin:.4rem 0 0;padding:.4rem;list-style:none;background:var(--bg);border:1px solid var(--line);border-radius:.6rem;box-shadow:0 12px 32px #0003;width:13rem}
details li a{display:block;padding:.4rem .7rem;border-radius:.35rem;color:inherit;text-decoration:none}details li a:hover,details [aria-current]{background:var(--tint)}
h1{font:600 clamp(2.5rem,6.5vw,4.6rem)/1.06 "Segoe UI Variable Display","Segoe UI",system-ui,-apple-system,Roboto,"Noto Sans",sans-serif;letter-spacing:-.025em;margin:0 0 1.25rem;max-width:14ch;text-wrap:balance}
:lang(ja){word-break:auto-phrase}:lang(ko){word-break:keep-all}
h1:lang(ja),h1:lang(ko),h1:lang(zh){max-width:none;letter-spacing:0;font-size:clamp(2.1rem,5.5vw,3.8rem)}
h2{font-size:1.75rem;line-height:1.25;font-weight:600;letter-spacing:-.01em;margin:0 0 1.25rem;text-wrap:balance}h3{font-size:1.1rem;margin:0 0 .25rem}
p{margin:0 0 1rem;max-width:65ch}a{color:var(--key)}a:hover{color:var(--keyh)}a:focus-visible,summary:focus-visible{outline:3px solid var(--key);outline-offset:3px;border-radius:.3rem}
.top{padding:clamp(2rem,6vw,4.5rem) 0 2.5rem}.top p{font-size:1.25rem;line-height:1.55;color:var(--soft);max-width:48ch}
.go{display:flex;flex-wrap:wrap;align-items:center;gap:.75rem 1.5rem;margin-top:1.75rem}
.btn{display:inline-block;background:var(--key);color:var(--on);padding:.85rem 1.5rem;border-radius:.6rem;text-decoration:none;font-weight:600}.btn:hover{background:var(--keyh);color:var(--on)}
.shot{display:block;width:100%;height:auto;border-radius:.6rem;border:1px solid var(--line)}
section{padding:clamp(3rem,7vw,5rem) 0 0}.feats{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,19rem),1fr));gap:2rem 3rem}.feats p,.soft{color:var(--soft);margin:0}
.split{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,24rem),1fr));gap:3rem 4rem}
table{border-collapse:collapse;width:100%;margin-bottom:1rem}th,td{padding:.8rem 0;border-bottom:1px solid var(--line);text-align:left;font-weight:400}td{text-align:right;font-weight:600;white-space:nowrap;padding-left:1.5rem;font-variant-numeric:tabular-nums}
ol,ul{margin:0 0 1rem;padding-left:1.3rem}li{margin:.5rem 0}code{background:var(--tint);padding:.12em .4em;border-radius:.3rem;font:.92em Consolas,ui-monospace,monospace}
pre{background:var(--tint);padding:1rem 1.2rem;border-radius:.6rem;overflow-x:auto;margin:0}pre code{background:none;padding:0}
footer{margin-top:clamp(3rem,7vw,5rem);padding-top:1.5rem;padding-bottom:3rem;display:flex;flex-wrap:wrap;gap:.5rem 1.5rem;color:var(--soft);font-size:.95rem}footer:before{content:"";flex-basis:100%;border-top:1px solid var(--line);margin-bottom:1rem}"""


def url(i):
    return WEB if i == 0 else WEB + LANGS[i][0].lower() + "/"


def site(i, logo):
    code, _, tag = LANGS[i]
    t = lambda k: T[k][i]
    a = lambda k: html.escape(t(k))
    up = "" if i == 0 else "../"
    rel = lambda j: (up or "./") + ("" if j == 0 else LANGS[j][0].lower() + "/")
    alt = "".join('<link rel="alternate" hreflang="%s" href="%s">' % (l[2], url(j)) for j, l in enumerate(LANGS)) + '<link rel="alternate" hreflang="x-default" href="%s">' % WEB
    menu = "".join('<li><a href="%s" lang="%s"%s>%s</a></li>' % (rel(j), l[2], " aria-current=page" if j == i else "", l[1]) for j, l in enumerate(LANGS))
    ld = json.dumps({"@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Plume", "description": t("desc"), "url": url(i), "applicationCategory": "BrowserApplication",
                     "operatingSystem": "Windows, macOS, Linux, Android, iOS", "downloadUrl": REL, "image": WEB + "banner.png", "isAccessibleForFree": True, "license": REPO + "/blob/main/LICENSE",
                     "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}, "author": {"@type": "Person", "name": "mrtinotano", "url": "https://github.com/mrtinotano"}}, ensure_ascii=False)
    feats = "".join("<div><h3>%s</h3><p>%s</p></div>" % tuple(t("f%d" % n).split("|")) for n in range(1, 9))
    nums = "".join('<tr><th scope="row">%s</th><td>%s</td></tr>' % (t(k), v) for k, v in NUM)
    how = "".join("<li>%s</li>" % re.sub(FILE, r'<a href="%s">\1</a>' % REL, t("i%d" % n)) for n in range(1, 6))
    lims = "".join("<li>%s</li>" % t("l%d" % n) for n in range(1, 6))
    return f"""<!DOCTYPE html>
<!-- Written by tools/pages.py: edit there, not here. -->
<html lang="{tag}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{a("title")}</title>
<meta name="description" content="{a("desc")}">
<link rel="canonical" href="{url(i)}">
{alt}
<meta property="og:type" content="website"><meta property="og:site_name" content="Plume"><meta property="og:title" content="{a("title")}"><meta property="og:description" content="{a("desc")}"><meta property="og:url" content="{url(i)}">
<meta property="og:image" content="{WEB}banner.png"><meta property="og:image:width" content="1280"><meta property="og:image:height" content="640"><meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="{up}icon.svg" type="image/svg+xml">
<script type="application/ld+json">{ld}</script>
<style>{CSS}</style></head><body>
<header><a class="me" href="{rel(i)}">{logo}Plume</a><details><summary>{LANGS[i][1]}</summary><ul>{menu}</ul></details></header>
<main>
<div class="top"><h1>{t("tag")}</h1><p>{t("sub")}</p>
<div class="go"><a class="btn" href="{REL}">{t("dl")}</a><a href="{REPO}">GitHub</a><a href="{KOFI}">{t("donate")}</a></div></div>
<img class="shot" src="{up}img/{code}.png" width="1076" height="637" alt="{a("shot")}">
<section><h2>{t("h_feat")}</h2><div class="feats">{feats}</div></section>
<section class="split"><div><h2>{t("h_inst")}</h2><ul>{how}</ul><p class="soft">{t("i_up")}</p><p class="soft">{t("i6")} {t("i_note")}</p></div>
<div><h2>{t("h_num")}</h2><table>{nums}</table><p class="soft">{t("n_note")}</p></div></section>
<section class="split"><div><h2>{t("h_lim")}</h2><ul>{lims}</ul><p><a href="{ISS}">{t("report")}</a></p></div>
<div><h2>{t("h_sup")}</h2><p>{t("sup").replace("<a>", '<a href="%s">' % KOFI)}</p></div></section>
<section><h2>{t("h_dev")}</h2><p>{t("dev")}</p><pre><code>{html.escape(BUILD)}</code></pre></section>
</main>
<footer><a href="{REPO}">GitHub</a><a href="{REL}">{t("dl")}</a><a href="{ISS}">{t("report")}</a><a href="{KOFI}">Ko-fi</a><a href="{REPO}/blob/main/LICENSE">MIT</a></footer>
</body></html>
"""


def write(path, text):
    path = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8", newline="\n").write(text)


if __name__ == "__main__":
    logo = open(os.path.join(ROOT, "rust", "src", "datos", "pluma.svg"), encoding="utf-8").read().strip()
    icon = re.sub(r"([\w:-]+)=([^\s\">/]+)", r'\1="\2"', re.sub(r'"[^"]*"', lambda m: m[0].replace("=", "\0"), logo)).replace("\0", "=")
    write("docs/icon.svg", icon.replace("<svg ", '<svg xmlns="http://www.w3.org/2000/svg" ', 1) + "\n")
    for i, (code, _, _) in enumerate(LANGS):
        write("README.md" if i == 0 else "readme/README.%s.md" % code, readme(i))
        write("docs/index.html" if i == 0 else "docs/%s/index.html" % code.lower(), site(i, logo.replace("<svg ", '<svg aria-hidden="true" ', 1)))
    write("docs/sitemap.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">' + "".join("<url><loc>%s</loc></url>" % url(i) for i in range(len(LANGS))) + "</urlset>\n")
    write("docs/robots.txt", "User-agent: *\nAllow: /\nSitemap: %ssitemap.xml\n" % WEB)
    write("docs/.nojekyll", "")
    print("ok")
