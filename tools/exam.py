"""Runs the official JavaScript tests (Test262) against the engine of Plume and says what fails.

python tools/exam.py TESTS PROGRAM [OUT] [--only TEXT]
TESTS: a copy of github.com/tc39/test262. PROGRAM: what `cargo test --no-run` builds. OUT: where to leave every failure.
"""
import collections, os, pathlib, re, subprocess, sys, threading, time

def part(prog, root, only, k, n, lines):
    done = 0
    while True:
        p = subprocess.Popen([prog, '--exact', 'js::tests_262::examen', '--ignored', '--nocapture', '--test-threads=1'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding='utf8', errors='replace', env=os.environ | {'T262': str(root), 'T262_ONLY': only, 'T262_PART': f'{k}/{n}', 'T262_SKIP': str(done), 'NAV_MUDO': '1'})
        last = [time.time()]; now = ''; ended = False
        def watch():
            while p.poll() is None:
                if time.time() - last[0] > 60: p.kill()
                time.sleep(1)
        threading.Thread(target=watch, daemon=True).start()
        for l in p.stdout:
            last[0] = time.time(); l = l.rstrip('\n')
            if l[:2] in ('> ', '- '): done += 1; now = l[2:]
            if l[:2] in ('+ ', '! '): lines.append(l)
            if l.startswith('= fin'): ended = True
        p.wait()
        if ended: return
        lines.append(f'! crash {now} 0\tthe program died: {p.returncode}'); print('died in', now, p.returncode, flush=True)

def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]; only = sys.argv[sys.argv.index('--only') + 1] if '--only' in sys.argv else ''
    if only: args.remove(only)
    root, prog = pathlib.Path(args[0]).resolve(), str(pathlib.Path(args[1]).resolve()); out = pathlib.Path(args[2]) if len(args) > 2 else None
    n = int(os.environ.get('JOBS') or os.cpu_count() or 2); lines = []; t = time.time(); th = [threading.Thread(target=part, args=(prog, root, only, k, n, lines)) for k in range(n)]
    for x in th: x.start()
    for x in th: x.join()
    if not lines: sys.exit('no test has run')
    files = {}; why = []; slow = []
    for l in lines:
        head, _, msg = l.partition('\t'); ok, mode, path, ms = head.split(' '); files[path] = files.get(path, True) and ok == '+'
        if ok == '!': why.append((path, mode, msg))
        slow.append((int(ms), path))
    good = sum(files.values()); print(f'\n== {good} of {len(files)} files: {100 * good / max(1, len(files)):.2f} % ({time.time() - t:.0f} s)')
    def table(depth, least):
        d = collections.defaultdict(lambda: [0, 0])
        for f, ok in files.items(): k = '/'.join(f.split('/')[1:-1][:depth]); d[k][0] += ok; d[k][1] += 1
        for k, (a, b) in sorted(d.items(), key=lambda x: x[1][0] - x[1][1]):
            if b - a >= least: print(f'{b - a:6} fail  {100 * a / b:5.1f} %  {k} ({b})')
    table(1, 0); print('-- by folder'); table(3, 12)
    def same(m): return re.sub(r"'[^']{0,80}'|\"[^\"]{0,80}\"|«[^»]{0,80}»|\d+", '·', m)[:130]
    c = collections.defaultdict(set); [c[same(m)].add(f) for f, _, m in why]; print('-- by reason')
    for m, f in sorted(c.items(), key=lambda x: -len(x[1]))[:150]: print(f'{len(f):5} {m}   [{min(f, key=len)[5:]}]')
    print('-- slow'); [print(ms, p) for ms, p in sorted(slow, reverse=True)[:12]]
    if out: out.write_text('\n'.join('\t'.join(w) for w in sorted(why)), encoding='utf8')
if __name__ == '__main__': sys.stdout.reconfigure(encoding='utf8'); main()
