"""Runs the official tests of web pages (Web Platform Tests) in Plume, without a window, and says what fails.

python tools/webs.py --plan OUT                        which version of the tests to use and what Chrome gets in each one (from wpt.fyi)
python tools/webs.py TESTS PROGRAM PLAN OUT [--only A,B]   runs them (SHARD=k/n: only that share) and leaves every result in OUT
python tools/webs.py --report FOLDER PLAN [--only A,B]     adds up what the shares have left in FOLDER
TESTS: a copy of github.com/web-platform-tests/wpt with `./wpt serve` running. PROGRAM: what `cargo test --no-run` builds.
The mark counts subtests, as wpt.fyi does; a comparison of two pages counts as one.
"""
import collections, gzip, json, os, pathlib, re, subprocess, sys, tempfile, threading, time, urllib.request, zlib

REPORT = """(() => {
  const at = location.pathname + location.search; if (parent !== self || opener) return; setup({ output: false });
  add_completion_callback((tests, h) => { const bad = tests.filter(t => t.status !== 0); console.log('\\x01' + JSON.stringify([at, h.status, String(h.message ?? '').slice(0, 300), tests.length, tests.length - bad.length, bad.slice(0, 200).map(t => [t.status, t.name.slice(0, 140), String(t.message).slice(0, 220)])])); });
})();
"""
END = time.time() + float(os.environ.get('MINUTES', '25')) * 60   # what has not been done by then is left out of the mark

def plan(out):
    """The version that wpt.fyi has run in Chrome, and for each test how many parts it has and how many are right there."""
    run = json.load(urllib.request.urlopen('https://wpt.fyi/api/runs?product=chrome&label=stable&label=master&max-count=1', timeout=60))[0]; b = urllib.request.urlopen(run['results_url'], timeout=120).read()
    d = json.loads(gzip.decompress(b) if b[:2] == b'\x1f\x8b' else b)
    pathlib.Path(out).write_text(json.dumps({'sha': run['full_revision_hash'], 'chrome': run['browser_version'], 'tests': {k: [max(1, v['c'][1]), v['c'][0] if v['c'][1] else int(v['s'] in 'PO')] for k, v in d.items() if not k.startswith('/third_party/')}}), encoding='utf8'); print(run['full_revision_hash'])

def tests(root):
    """(address, seconds, how it is compared, with what) of every test that can be run without a driver."""
    items = json.loads((root / 'MANIFEST.json').read_text(encoding='utf8'))['items']
    def walk(d, at):
        for k, v in d.items():
            if isinstance(v, dict): yield from walk(v, at + [k])
            else: yield '/' + '/'.join(at + [k]), v[1:]
    for kind in ('testharness', 'reftest'):
        for path, l in walk(items.get(kind, {}), []):
            for t in l:
                url = '/' + t[0].lstrip('/') if t[0] else path; secs = 65 if t[-1].get('timeout') == 'long' else 13
                if url.startswith('/third_party/'): continue
                if kind == 'testharness': yield url, secs, '', ''
                elif t[1]: yield url, secs, t[1][0][1], t[1][0][0]

def full(url):
    f = url.split('?')[0]
    return ('https://web-platform.test:9000' if '.h2.' in f else 'https://web-platform.test:8443' if '.https.' in f or '.serviceworker' in f else 'http://web-platform.test:8000') + url

def frugal():
    import resource; resource.setrlimit(resource.RLIMIT_AS, (6 << 30, 6 << 30))

def part(prog, todo, out):
    done = 0; f = tempfile.NamedTemporaryFile('w', suffix='.txt', delete=False, encoding='utf8'); f.write('\n'.join('\t'.join([full(u), str(s)] + ([how, full(to)] if how else [])) for u, s, how, to in todo)); f.close()
    while done < len(todo) and time.time() < END:
        p = subprocess.Popen([prog, '--exact', 'app::webs_tests::examen', '--ignored', '--nocapture', '--test-threads=1'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding='utf8', errors='replace', env=os.environ | {'WEBS': f.name, 'WEBS_SKIP': str(done), 'NAV_MUDO': '1'}, preexec_fn=frugal if sys.platform == 'linux' else None)
        last = [time.time()]; now = None
        def watch():
            while p.poll() is None:
                if time.time() - last[0] > 150 or time.time() > END: p.kill()
                time.sleep(1)
        threading.Thread(target=watch, daemon=True).start()
        for l in p.stdout:
            last[0] = time.time(); l = l.rstrip('\n')
            if l.startswith('> ') and done < len(todo): now = todo[done][0]; done += 1
            elif l.startswith('+ ') and now: _, ms, r = l.split('\t', 2); out.append([now, int(ms), r]); now = None
        p.wait()
        if now and time.time() < END: out.append([now, 0, 'D']); print('died in', now, p.returncode, flush=True)

def run(root, prog, plan_, out, only):
    root = pathlib.Path(root).resolve(); (root / 'resources/testharnessreport.js').write_text(REPORT, encoding='utf8'); known = json.loads(pathlib.Path(plan_).read_text(encoding='utf8'))['tests']
    k, m = map(int, os.environ.get('SHARD', '0/1').split('/')); l = [t for t in tests(root) if t[0] in known and wanted(t[0], only)]; l.sort(key=lambda t: zlib.crc32(t[0].encode())); l = l[k::m]   # in no order: if there is no time for all, what has been run is a fair sample
    n = int(os.environ.get('JOBS') or os.cpu_count() or 2); res = []; th = [threading.Thread(target=part, args=(str(pathlib.Path(prog).resolve()), l[i::n], res)) for i in range(n)]
    for x in th: x.start()
    for x in th: x.join()
    if not res: sys.exit('no test has run')
    pathlib.Path(out).write_text('\n'.join(json.dumps(r) for r in res), encoding='utf8'); print(len(res), 'of', len(l), 'tests')

def wanted(t, only): return not only or any(t.startswith('/' + o.strip('/')) for o in only.split(','))

def report(folder, plan_, only):
    p = json.loads(pathlib.Path(plan_).read_text(encoding='utf8')); known = {k: v for k, v in p['tests'].items() if wanted(k, only)}; got = {}; fails = []; kinds = []; why = collections.defaultdict(lambda: [0, set()]); slow = []
    for f in sorted(pathlib.Path(folder).rglob('*.txt')):
        for l in f.read_text(encoding='utf8').split('\n'):
            if not l: continue
            t, ms, r = json.loads(l); kinds.append(r); all_ = known.get(t, [1, 1])[0]; slow.append((ms, t)); note = lambda m, k=1: (why[same(m)].__setitem__(0, why[same(m)][0] + k), why[same(m)][1].add(t))
            if r[0] == '[':
                try: _, st, msg, n, ok, bad = json.loads(r)
                except ValueError: st, msg, n, ok, bad = 1, 'unreadable', 0, 0, []
                got[t] = [max(all_, n), ok]
                if st: fails.append(f'{t}\t*\t{["", "ERROR", "TIMEOUT", "PRECONDITION"][st]} {msg}'); note(f'* {["", "ERROR", "TIMEOUT", "PRECONDITION"][st]} {msg}', max(1, all_ - n))
                for s, name, msg in bad: fails.append(f'{t}\t{name}\t{["", "", "timeout: ", "not run: ", "precondition: "][s]}{msg}'); note(msg if s == 1 else ["", "", "timeout", "not run", "precondition"][s], max(1, (n - ok) / max(1, len(bad))))
            else:
                ok = int(r[0] == 'P'); got[t] = [all_, ok]
                if not ok: m = {'T': 'says nothing', 'X': 'the browser breaks', 'D': 'the program dies', 'F': 'looks different'}.get(r[0], r); fails.append(f'{t}\t*\t{m} {r[1:]}'); note('* ' + m, all_)
    for t in known.keys() - got.keys():
        if re.match(r'/(webdriver|infrastructure)/', t) : got[t] = [known[t][0], 0]
    def table(depth, least, top=400):
        d = collections.defaultdict(lambda: [0, 0, 0, 0, 0])
        for t, (n, c) in known.items():
            k = '/'.join(t.split('?')[0].split('/')[1:-1][:depth]) or t; x = d[k]; x[3] += n; x[4] += 1
            if t in got: x[0] += got[t][1]; x[1] += got[t][0]; x[2] += 1
        # what has not been run is taken to go like the rest of its folder
        w = {k: (x[3] * (x[0] / x[1] if x[1] else 0), x[3]) for k, x in d.items()}; good, total = sum(a for a, _ in w.values()), sum(b for _, b in w.values())
        if not least: print(f'\n== {100 * good / max(1, total):.2f} % of {total} subtests (Chrome {p["chrome"]}: {100 * sum(c for _, c in known.values()) / max(1, total):.2f} %); {len(got)} of {len(known)} tests run')
        for k, (a, b) in sorted(w.items(), key=lambda x: x[1][0] - x[1][1])[:top]:
            if b - a >= least: print(f'{100 * (b - a) / total:6.2f} points {b - a:9.0f} fail  {100 * a / max(1, b):5.1f} %  {k} ({d[k][2]} of {d[k][4]} tests)')
    table(1, 0); print('-- by folder'); table(2, 200, 150); print('-- by reason')
    for m, (n, f) in sorted(why.items(), key=lambda x: -x[1][0])[:250]: print(f'{n:8.0f} {len(f):5} {m}   [{min(f, key=len)}]')
    print('-- by reason, in tests')
    for m, (n, f) in sorted(why.items(), key=lambda x: -len(x[1][1]))[:150]: print(f'{len(f):5} {m}   [{min(f, key=len)}]')
    print('-- kinds', dict(collections.Counter(r[0] for r in kinds))); print('-- slow', sum(s[0] for s in slow) / max(1, len(slow)), 'ms each'); [print(*s) for s in sorted(slow, reverse=True)[:10]]; pathlib.Path('failures.txt').write_text('\n'.join(sorted(fails)), encoding='utf8', errors='backslashreplace')

def same(m): return re.sub(r"'[^']{0,80}'|\"[^\"]{0,80}\"|\d+", '·', m)[:130]

if __name__ == '__main__':
    sys.stdout.reconfigure(encoding='utf8', errors='backslashreplace'); a = sys.argv[1:]; only = a[a.index('--only') + 1] if '--only' in a else ''
    if a[0] == '--plan': plan(a[1])
    elif a[0] == '--report': report(a[1], a[2], only)
    else: run(*a[:4], only)
