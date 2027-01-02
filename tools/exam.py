"""Runs the official JavaScript tests (Test262) against the engine of Plume and says what fails.

python tools/exam.py TESTS PROGRAM OUT [--only TEXT]   runs them (SHARD=k/n: only that share) and leaves every result in OUT
python tools/exam.py --report FOLDER                   adds up what the shares have left in FOLDER
TESTS: a copy of github.com/tc39/test262. PROGRAM: what `cargo test --no-run` builds.
"""
import collections, os, pathlib, re, subprocess, sys, threading, time

def frugal():
    """A test that eats memory must take down its own program, not the machine."""
    import resource; resource.setrlimit(resource.RLIMIT_AS, (3 << 30, 3 << 30))

END = time.time() + 12 * 60   # what has not been done by then is left out, and it says where it was

def part(prog, root, only, k, n, lines):
    done = 0
    while True:
        p = subprocess.Popen([prog, '--exact', 'js::tests_262::examen', '--ignored', '--nocapture', '--test-threads=1'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding='utf8', errors='replace', env=os.environ | {'T262': str(root), 'T262_ONLY': only, 'T262_PART': f'{k}/{n}', 'T262_SKIP': str(done), 'NAV_MUDO': '1'}, preexec_fn=frugal if sys.platform == 'linux' else None)
        last = [time.time()]; now = ''; ended = False
        def watch():
            while p.poll() is None:
                if time.time() - last[0] > 40 or time.time() > END: p.kill()
                time.sleep(1)
        threading.Thread(target=watch, daemon=True).start()
        for l in p.stdout:
            last[0] = time.time(); l = l.rstrip('\n')
            if l[:2] in ('> ', '- '): done += 1; now = l[2:]
            if l[:2] in ('+ ', '! '): lines.append(l)
            if l.startswith('= fin'): ended = True
        p.wait()
        if ended: return
        late = time.time() > END; lines.append(f'! crash {now} 0\t{"out of time" if late else "the program died"}: {p.returncode}'); print('died in', now, p.returncode, done, flush=True)
        if late: return

def report(lines):
    files = {}; why = []; slow = []
    for l in lines:
        head, _, msg = l.partition('\t'); ok, mode, path, ms = head.split(' '); files[path] = files.get(path, True) and ok == '+'
        if ok == '!': why.append((path, mode, msg))
        slow.append((int(ms), path))
    good = sum(files.values()); print(f'\n== {good} of {len(files)} files: {100 * good / max(1, len(files)):.2f} %')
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

def main():
    if sys.argv[1] == '--report': return report([l for f in sorted(pathlib.Path(sys.argv[2]).rglob('*.txt')) for l in f.read_text(encoding='utf8').split('\n') if l])
    args = [a for a in sys.argv[1:] if not a.startswith('--')]; only = sys.argv[sys.argv.index('--only') + 1] if '--only' in sys.argv else ''
    if only: args.remove(only)
    root, prog = pathlib.Path(args[0]).resolve(), str(pathlib.Path(args[1]).resolve()); k, m = map(int, os.environ.get('SHARD', '0/1').split('/'))
    n = int(os.environ.get('JOBS') or os.cpu_count() or 2); lines = []; th = [threading.Thread(target=part, args=(prog, root, only, k * n + i, m * n, lines)) for i in range(n)]
    for x in th: x.start()
    for x in th: x.join()
    if not lines: sys.exit('no test has run')
    pathlib.Path(args[2]).write_text('\n'.join(sorted(lines, key=lambda l: l.split(' ')[2])), encoding='utf8'); report(lines)
if __name__ == '__main__': sys.stdout.reconfigure(encoding='utf8'); main()
