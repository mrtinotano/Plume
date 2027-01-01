"""Writes rust/src/datos/sufijos.txt from the Public Suffix List (https://publicsuffix.org/list/public_suffix_list.dat).
Usage: python tools/suffixes.py public_suffix_list.dat

One name per line, sorted by bytes, so the browser can search it without reading it all. What follows the name:
nothing, it is a suffix; `*`, so is every name right under it; `+`, both; `!`, it is not, although a `*` says so.
Suffixes with a single label (`com`) are left out: any last label is one."""
import os, sys

# Hosting where every subdomain has a different owner, missing from the list.
MORE = """
000webhostapp.com canva.site cloudapp.azure.com coder.app codesandbox.io ghost.io gitpod.io glitch.me gradio.live infinityfreeapp.com jimdosite.com
loca.lt localtunnel.me myportfolio.com mystrikingly.com neocities.org nip.io no-ip.com seesaa.net serveo.net softr.app sslip.io stackblitz.io
strikingly.com surge.sh webcontainer.io weebly.com
"""
rules = {name: {""} for name in MORE.split()}
for line in open(sys.argv[1], encoding="utf8"):
    rule = line.split()[0] if line.split() else ""
    if not rule or rule.startswith("//"):
        continue
    kind = "!" if rule[0] == "!" else "*" if rule.startswith("*.") else ""
    name = rule.lstrip("!").removeprefix("*.").encode("idna").decode()
    if kind or "." in name:
        rules.setdefault(name, set()).add(kind)
mark = lambda k: "!" if "!" in k else "+" if len(k) > 1 else min(k)
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rust", "src", "datos", "sufijos.txt")
with open(out, "w", encoding="ascii", newline="\n") as f:
    f.writelines(f"{n}{mark(rules[n])}\n" for n in sorted(rules))
print(len(rules), "names")
