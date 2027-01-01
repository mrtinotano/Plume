"""Publishes a version and takes the old ones away, without losing their downloads.

    python tools/release.py FOLDER        checks everything and says what it would do
    python tools/release.py FOLDER --go   does it

FOLDER has the files that `tools/sign.py FOLDER` has signed and the notes, notas.md, where @SHA256@ is the list of files. The version must already be in main."""
import json, subprocess, sys, time, urllib.request, zipfile
from pathlib import Path

ME = "repos/mrtinotano/Plume"; SITE = "https://mrtinotano.github.io/Plume/downloads-seen.json"


def gh(*a, **k): return subprocess.run(["gh", *map(str, a)], check=True, stdout=subprocess.PIPE, text=True, encoding="utf8", **k).stdout
def releases(): return json.loads(gh("api", f"{ME}/releases?per_page=100"))
def counts(l): return {str(a["id"]): a["download_count"] for r in l for a in r["assets"] if not a["name"].startswith("update")}
def kept(had, seen): return all(seen.get(k, 0) >= n for k, n in had.items())


def main(d, go):
    sys.argv[1:] = []; import sign; v = sign.VERSION; tag = f"v{v}"; sign.check(d); files = sorted(f for f in d.iterdir() if f.is_file() and f.suffix != ".aab" and f.name != "notas.md")
    notes = (d / "notas.md").read_text(encoding="utf8"); assert "@SHA256@" in notes; notes = notes.replace("@SHA256@", "\n".join(f"{sign.sha(f)}  {f.name}" for f in files if not f.name.startswith("update")))
    assert "Plume.app/Contents/CodeResources" in zipfile.ZipFile(d / "update-macos.zip").namelist(), "Apple has not notarized the Mac app"
    assert f'version = "{v}"' in gh("api", f"{ME}/contents/rust/Cargo.toml?ref=main", "-H", "Accept: application/vnd.github.raw"), "main does not have this version yet"
    old = [r for r in releases() if r["tag_name"] != tag]; print(f"\nPublish {tag}:", *[f.name for f in files], sep="\n  "); print("Delete, once their downloads are added up:", *[f"{r['tag_name']} ({sum(counts([r]).values())} downloads)" for r in old], sep="\n  ")
    print("\nNotes:\n" + notes)
    if not go: return print("\nNothing done. Add --go to do it.")
    if not any(r["tag_name"] == tag for r in releases()): gh("release", "create", tag, "--draft", "--target", "main", "--title", f"Plume {v}", "--notes-file", "-", *files, "-R", "mrtinotano/Plume", input=notes)
    up = {a["name"]: a for a in next(r for r in releases() if r["tag_name"] == tag)["assets"]}
    for f in files: assert up[f.name]["size"] == f.stat().st_size and up[f.name]["digest"] == f"sha256:{sign.sha(f)}", f"{f.name} did not arrive whole"
    gh("release", "edit", tag, "--draft=false", "--latest", "-R", "mrtinotano/Plume"); print("Published. Adding up the downloads of the old ones…", flush=True)
    while old:
        had = counts(old); gh("workflow", "run", "pages.yml", "--ref", "main", "-f", f"seen={json.dumps(had)}", "-R", "mrtinotano/Plume")
        for _ in range(60):
            time.sleep(10)
            if kept(had, json.load(urllib.request.urlopen(f"{SITE}?{time.time()}", timeout=30))): break
        else: sys.exit("The website has not noted them down: the old versions stay. Look at the Website workflow and run this again.")
        old = [r for r in releases() if r["tag_name"] != tag]
        if counts(old) == had:   # nobody has downloaded one meanwhile
            for r in old: gh("release", "delete", r["tag_name"], "--yes", "-R", "mrtinotano/Plume"); print("Deleted", r["tag_name"])
            break


if __name__ == "__main__":
    assert kept({"1": 2}, {"1": 2, "2": 9}) and not kept({"1": 2}, {"1": 1}) and not kept({"1": 2}, {})
    a = [x for x in sys.argv[1:] if x != "--go"]
    main(Path(a[0]), "--go" in sys.argv) if len(a) == 1 else sys.exit(__doc__)
