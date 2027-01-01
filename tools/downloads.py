"""Downloads of every version, also of the deleted ones: GitHub forgets those of a deleted release, so the site remembers how many each file had.

docs/downloads-seen.json is {file id: most downloads ever seen}. The published copy is the good one; the one in the repo is where it started.
What Plume takes to update itself (update*) does not count: it is not someone new. Run by .github/workflows/pages.yml; `python tools/downloads.py test` checks it."""
import json, os, sys, time, urllib.error, urllib.request
from pathlib import Path

DOCS = Path(__file__).parent.parent / "docs"
SEEN, SHOWN = DOCS / "downloads-seen.json", DOCS / "downloads.json"
SITE, API = "https://mrtinotano.github.io/Plume/", "https://api.github.com/repos/mrtinotano/Plume/releases?per_page=100"


def get(url, **heads):
    for k in range(4):
        try:
            return json.load(urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "plume-site", **heads}), timeout=30))
        except urllib.error.HTTPError as e:
            if e.code == 404: return None
            if k == 3: raise
        except OSError:
            if k == 3: raise
        time.sleep(5 * 3 ** k)


def up(releases): return {str(a["id"]): a["download_count"] for r in releases for a in r["assets"] if not a["name"].startswith("update")}


def most(*l):
    o = {}
    for d in l:
        for k, n in d.items():
            if type(n) is not int or n < 0 or not k.isdigit(): raise ValueError((k, n))
            o[k] = max(o.get(k, 0), n)
    return o


def badge(seen): return {"schemaVersion": 1, "label": "downloads", "message": f"{sum(seen.values()):,}", "color": "4a4a4a"}


def main():
    token = os.environ.get("GH_TOKEN"); auth = {"Authorization": f"Bearer {token}"} if token else {}
    was = get(f"{SITE}downloads-seen.json?{time.time_ns()}")  # not there only the first time; any other failure stops here, before showing fewer
    now = get(API, **auth)
    if now is None: raise SystemExit("the releases cannot be read")
    told = json.loads(os.environ.get("SEEN") or "{}")
    seen = most(json.loads(SEEN.read_text()), was or {}, up(now), told)
    SEEN.write_text(json.dumps(dict(sorted(seen.items(), key=lambda x: int(x[0]))), indent=0) + "\n"); SHOWN.write_text(json.dumps(badge(seen)) + "\n")
    print(badge(seen)["message"], "downloads,", sum((was or {}).values()), "the last time")
    if out := os.environ.get("GITHUB_OUTPUT"): open(out, "a").write(f"new={str(seen != was).lower()}\n")


def test():
    r = lambda *l: [{"assets": [{"id": i, "name": n, "download_count": c} for i, n, c in l]}]
    a = most({"1": 2, "2": 5}, up(r((2, "Plume.zip", 7), (3, "update-windows-x64.zip", 90)))); assert a == {"1": 2, "2": 7}
    b = most(a, up(r((4, "Plume.zip", 0)))); assert sum(b.values()) == 9 and badge(b)["message"] == "9"  # the new version starts with those of the old ones, deleted
    b = most(b, up(r((4, "Plume.zip", 3))), {"2": 8}); assert sum(b.values()) == 13  # the last ones, counted just before deleting
    assert most(b, a) == b and badge({"1": 12345})["message"] == "12,345"  # an old copy takes nothing away
    for bad in ({"1": -1}, {"x": 1}, {"1": "9"}):
        try: most(bad)
        except ValueError: continue
        raise AssertionError(bad)
    print("ok")


if __name__ == "__main__": test() if sys.argv[1:] == ["test"] else main()
