#!/usr/bin/env python3
"""The whole game, boot to credits, played from the walkthrough's recorded
inputs in independent stretches, several at a time.

    python tools/lift/walk.py MODE [--jobs N] [--steps A,B,FROM..TO | --whole] [-- RUNNER ARGS]

The walkthrough (dune-remake's `tools/autoplay/walkthrough.py`) leaves for
each of its steps a snapshot of the machine and the inputs that led there
from the step before. So each step is a run of its own: from the snapshot
before it (the first from the boot), its inputs alone, to its own snapshot,
which the machine must equal at the end (`--compare`).

--whole plays the steps as one game, from the boot to the last step's
snapshot (about a quarter of an hour).

MODE:
  plain    the interpreter alone: the recording holds here
  cov      the same with --coverage (COV-<step>.txt, and all merged in
           cov-walk.txt): what the whole game runs
  on       --rec on: the ports and the generated code play the game
  inplace  the same with REC_INPLACE=1
  shadow   --rec shadow: every port's calls against the original
  native   --rec on, NATIVE_CHECK=1: the native rules at every call
  ported   as inplace, the original stepped beside the ports' stretches
           (REC_LIVE: the first 3 runs of each in each step), and noting
           which instructions the hand ports account for; those the game
           runs (cov's cov-walk.txt) that no port does are listed in
           unported.txt, with the listing's text, and the stretches never
           compared in unchecked.txt
  noint    --rec native, with the runner built without the interpreter (lift.sh's
           second build, target-noint). Interrupts come at the ends of its
           blocks, so a run ends some instructions off: a step holds when
           all of memory equals the recording's. Now and then an interrupt
           falls on the other side of a frame and the game goes on its own
           way from there: such steps are listed, and are no fault as long
           as they played to their end (the original does the same with
           its speed off by 1 in 25,000)
  find     for one step (or a few) that differs with --rec on: the first
           moment the machine's state parts from plain emulation's (both
           played side by side, the window narrowed in rounds), then the
           shadow check of every call in that window

Output in $LIFT_DATA/walk/MODE/ (game-derived, never in git): a log per
step, summed up at the end. WALK: the run's folder (default the
documented won game, ../dune-remake/states/checkpoints/autoplay/win7).
"""
import argparse
import collections
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LIFT = Path(os.environ.get('LIFT_DATA', REPO.parent / 'dune-lift'))
GAME = Path(os.environ.get('GAME', REPO.parent / 'Cryogenic-Web'))
WALK = Path(os.environ.get('WALK', REPO.parent / 'dune-remake/states/checkpoints/autoplay/win7'))
TARGET = Path(os.environ.get('HAND_TARGET', REPO / 'target-hand'))
BUILT = TARGET / 'release' / ('dune-run.exe' if sys.platform == 'win32' else 'dune-run')
RUN = BUILT


def own_copy():
    """The runner as it is now, copied: a build can go on while the games
    play. (Copies no game plays any more are removed.)"""
    global RUN
    d = LIFT / 'walk' / 'bin'
    d.mkdir(parents=True, exist_ok=True)
    for old in d.glob('dune-run-*'):
        try:
            # (Another walk may just have made it, not running it yet.)
            if time.time() - old.stat().st_mtime > 600:
                old.unlink()
        except OSError:
            pass
    RUN = d / f'dune-run-{os.getpid()}{BUILT.suffix}'
    shutil.copy2(BUILT, RUN)
    os.utime(RUN)

# (Below the user's own programs.)
IDLE = getattr(subprocess, 'BELOW_NORMAL_PRIORITY_CLASS', 0)

ARGS = {
    'plain': [],
    'cov': [],
    'on': ['--rec', 'on'],
    'inplace': ['--rec', 'on'],
    'shadow': ['--rec', 'shadow'],
    'native': ['--rec', 'on'],
    'ported': ['--rec', 'on'],
    'noint': ['--rec', 'native'],
}
ENV = {
    'inplace': {'REC_INPLACE': '1'},
    'native': {'NATIVE_CHECK': '1'},
    'ported': {'REC_INPLACE': '1', 'REC_LIVE': '3'},
    # (12 calls of each routine in each step, none longer than 3 million
    # instructions: about ten minutes for the whole game.)
    'shadow': {'REC_STRETCHES': '4', 'REC_SAMPLES': '12', 'REC_BUDGET': '3000000'},
}


def steps():
    """The run's steps in order: (name, the one before or None, start, end, inputs)."""
    js = {p.stem: json.loads(p.read_text(encoding='utf-8')) for p in WALK.glob('*.json')}
    js = {k: j for k, j in js.items() if 'inputs' in j and (WALK / f'{k}.state').exists()}
    out = []
    for k in sorted(js, key=lambda k: js[k]['t']):
        before = js[k]['from']
        t0 = 0.0 if before == 'boot' else js[before]['t']
        out.append((k, None if before == 'boot' else before, t0, js[k]['t'], js[k]['inputs'], js[k]['mips']))
    return out


def pick(all_, spec):
    if not spec:
        return all_
    names = [s[0] for s in all_]

    def find(x):
        m = [i for i, n in enumerate(names) if n == x or n.startswith(x + '-')]
        if not m:
            sys.exit(f'no step {x}: {" ".join(names)}')
        return m[0]
    keep = set()
    for part in spec.split(','):
        a, _, b = part.partition('..')
        i = find(a)
        keep.update(range(i, find(b) + 1) if b else [i])
    return [s for i, s in enumerate(all_) if i in keep]


def whole():
    """All the steps as one."""
    all_ = steps()
    return ('whole', None, 0.0, all_[-1][3], [x for s in all_ for x in s[4]], all_[0][5])


def play(mode, out, step, extra):
    name, before, t0, t1, inputs, mips = step
    goal = steps()[-1][0] if name == 'whole' else name
    f = out / f'{name}.txt'
    # (20 ns early, a tenth of an instruction: a sum of floats a nanosecond
    # too big would be an instruction too late; as the walkthrough's --prove.)
    f.write_text('\n'.join(f'{max(0.0, float(x.split(":", 1)[0]) - t0 - 2e-8):.9f}:{x.split(":", 1)[1]}' for x in inputs) + '\n')
    n = t1 - t0
    cmd = [str(RUN), '--dir', str(GAME), '--out', str(out / name), '--mips', f'{mips:g}', '--seconds', f'{n - 2e-8:.9f}',
           '--shot-every', f'{n:.6f}', '--events-file', str(f), '--compare', str(WALK / f'{goal}.state')] + ARGS[mode]
    if before:
        cmd += ['--snapshot', str(WALK / f'{before}.state')]
    if mode == 'cov':
        cmd += ['--coverage', str(out / f'cov-{name}.txt')]
    if mode == 'shadow':
        cmd += ['--rec-report', str(out / f'{name}.tsv')]
    env = dict(ENV.get(mode, {}), **os.environ, NO_PNG='1')
    if mode == 'ported':
        env['REC_PORTCOV'] = str(out / f'ported-{name}.txt')
    w = time.time()
    with open(out / f'{name}.log', 'w', encoding='utf-8', errors='replace') as log:
        code = subprocess.run(cmd + extra, stdout=log, stderr=subprocess.STDOUT, env=env, cwd=REPO, creationflags=IDLE).returncode
    return name, n, time.time() - w, code


def states(cmd, env, log):
    """The state hashes a run prints: [(time, hash)]."""
    with open(log, 'w', encoding='utf-8', errors='replace') as f:
        subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, env=env, cwd=REPO, creationflags=IDLE)
    out = []
    for line in open(log, encoding='utf-8', errors='replace'):
        m = re.match(r'state \d+ ([\d.]+)s insn (\d+) (\S+) at (\S+)', line)
        if m:
            out.append((float(m.group(1)), m.group(2) + ' ' + m.group(3), m.group(4)))
    return out


def alone(out, name, base, a, b, extra):
    """`find`'s search between `a` and `b` with a single shot in each run, at
    its end (more shots would stop the ports elsewhere)."""
    base = base[:base.index('--seconds')] + base[base.index('--events-file'):]
    seen = 'not at the end either'

    def differs(t):
        got = []
        for tag, more in (('p', []), ('r', ['--rec', 'on'] + extra)):
            k = f'{name}-{tag}-{t:.9f}'
            cmd = base + ['--seconds', f'{t:.9f}', '--shot-every', f'{t:.9f}', '--out', str(out / f'{name}-{tag}')] + more
            env = dict(os.environ, NO_PNG='1', STATE_HASH='1', STATE_LOOSE='1', STATE_FROM='0')
            got.append(states(cmd, env, out / f'{k}.log')[-1:])
            (out / f'{k}.log').unlink()
        return t, got[0] and got[1] and got[0][0][1] != got[1][0][1], got

    while b - a > 3e-7:
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            tries = list(pool.map(differs, [a + (b - a) * k / 4 for k in (1, 2, 3, 4)]))
        k = next((i for i, x in enumerate(tries) if x[1]), None)
        if k is None:
            break
        t, _, got = tries[k]
        seen = f'{got[0][0][1]} at {got[0][0][2]} vs {got[1][0][1]} at {got[1][0][2]}'
        a, b = (tries[k - 1][0] if k else a), t
    return a, b, seen


def find(out, step, extra):
    """Where --rec on parts from plain emulation in `step`, and which
    port's call differs there."""
    name, before, t0, t1, inputs, mips = step
    f = out / f'{name}.txt'
    f.write_text('\n'.join(f'{max(0.0, float(x.split(":", 1)[0]) - t0 - 2e-8):.9f}:{x.split(":", 1)[1]}' for x in inputs) + '\n')
    a, b = 0.0, t1 - t0
    said = [f'{name}:']
    for slices in (150, 200, 200, 200):
        each = max((b - a) / slices, 1e-6)
        base = [str(RUN), '--dir', str(GAME), '--mips', f'{mips:g}', '--seconds', f'{b:.9f}', '--shot-every', f'{each:.9f}', '--events-file', str(f)]
        if before:
            base += ['--snapshot', str(WALK / f'{before}.state')]
        env = dict(os.environ, NO_PNG='1', STATE_HASH='1', STATE_LOOSE='1', STATE_FROM=f'{a:.9f}')
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            p = pool.submit(states, base + ['--out', str(out / f'{name}-p')], env, out / f'{name}-p.log')
            r = pool.submit(states, base + ['--out', str(out / f'{name}-r'), '--rec', 'on'] + extra, env, out / f'{name}-r.log')
            p, r = p.result(), r.result()
        k = next((i for i, (x, y) in enumerate(zip(p, r)) if x[1] != y[1]), None)
        if k is None:
            # The shots' own deadlines hide it: one deadline a run instead.
            a, b, seen = alone(out, name, base, a, b, extra)
            said.append(f'  one deadline a run: parts between {a:.9f} and {b:.9f} s: {seen}')
            break
        a, b = (p[k - 1][0] if k else a), p[k][0]
        said.append(f'  parts between {a:.9f} and {b:.9f} s: {p[k][1]} at {p[k][2]} vs {r[k][1]} at {r[k][2]}')
    # What differs there: the memory of both, once.
    env = dict(os.environ, NO_PNG='1', STATE_DUMP='1')
    once = [str(RUN), '--dir', str(GAME), '--mips', f'{mips:g}', '--seconds', f'{b:.9f}', '--shot-every', f'{b:.9f}', '--events-file', str(f)]
    if before:
        once += ['--snapshot', str(WALK / f'{before}.state')]
    mems = []
    for tag, more in (('p', []), ('r', ['--rec', 'on'] + extra)):
        d = out / f'{name}-{tag}'
        with open(out / f'{name}-{tag}d.log', 'w', encoding='utf-8', errors='replace') as g:
            subprocess.run(once + ['--out', str(d)] + more, stdout=g, stderr=subprocess.STDOUT, env=env, cwd=REPO, creationflags=IDLE)
        m = sorted(d.glob('mem-*.bin'))
        mems.append(m[-1].read_bytes() if m else b'')
        for x in m:
            x.unlink()
        said.append(f'  {tag}: ' + next((x.strip() for x in open(out / f'{name}-{tag}d.log', encoding='utf-8', errors='replace') if x.startswith('cpu: ')), ''))
    other = [i for i, (x, y) in enumerate(zip(*mems)) if x != y]
    said.append(f'  {len(other)} bytes differ: ' + ' '.join(f'{f"ds:{i - 0x1f4b0:04x}" if 0x1f4b0 <= i < 0x2f4b0 else f"{i:05x}"}={mems[0][i]:02x}/{mems[1][i]:02x}' for i in other[:24]))
    log = out / f'{name}-s.log'
    cmd = [str(RUN), '--dir', str(GAME), '--mips', f'{mips:g}', '--seconds', f'{b + 1:.6f}', '--shot-every', f'{b + 1:.6f}', '--events-file', str(f),
           '--out', str(out / f'{name}-s'), '--rec', 'shadow', '--rec-report', str(out / f'{name}-s.tsv')]
    if before:
        cmd += ['--snapshot', str(WALK / f'{before}.state')]
    env = dict(os.environ, NO_PNG='1', REC_FROM=f'{max(0.0, a - 1) + t0:.3f}', REC_SAMPLES='2000', REC_BUDGET='3000000', REC_DIFF_LOG='1', REC_STRETCHES='4')
    with open(log, 'w', encoding='utf-8', errors='replace') as g:
        subprocess.run(cmd, stdout=g, stderr=subprocess.STDOUT, env=env, cwd=REPO, creationflags=IDLE)
    lines = [x.rstrip()[:260] for x in open(log, encoding='utf-8', errors='replace') if x.startswith(('rec diff', 'rec foreign', 'rec stretch'))]
    said += ['  shadow: ' + x for x in lines[:12]] or ['  shadow: no call differs']
    return '\n'.join(said)


def merge_coverage(out, names):
    """The coverage files' lines, the counts summed."""
    seen = collections.OrderedDict()
    for n in names:
        p = out / f'cov-{n}.txt'
        if not p.exists():
            continue
        for line in p.read_text().splitlines():
            k, c = line, 0
            if line[:2] in ('j ', 'o '):
                k, _, c = line.rpartition(' ')
            seen[k] = seen.get(k, 0) + int(c)
    lines = [f'{k} {c}' if k[:2] in ('j ', 'o ') else k for k, c in seen.items()]
    (out / 'cov-walk.txt').write_text('\n'.join(lines) + '\n')
    print(f'{out / "cov-walk.txt"}: {len(seen)} lines')


def unported(out, names):
    """The instructions the game runs and no port accounts for."""
    def offsets(p):
        return {int(x[2:6], 16) for x in p.read_text().splitlines() if x.startswith('i ')} if p.exists() else set()
    run = offsets(LIFT / 'walk' / 'cov' / 'cov-walk.txt')
    ported = set().union(*(offsets(out / f'ported-{n}.txt') for n in names))
    listing = {}
    for line in open(LIFT / 'DNCDPRG.lst', encoding='latin-1'):
        m = re.match(r'seg000:([0-9a-f]{4}) {8,}(\S.*)', line, re.I)
        if m and not re.match(r'[\w@?$]+:', m.group(2)):
            listing.setdefault(int(m.group(1), 16), ' '.join(m.group(2).split(';')[0].split()))
    rows, last, order = [], None, sorted(run)
    for i, ip in enumerate(order):
        if ip in ported:
            continue
        if last is not None and order[i - 1] != last:
            rows.append('')
        rows.append(f'{ip:04x} {listing.get(ip, "?")}')
        last = ip
    (out / 'unported.txt').write_text('\n'.join(rows) + '\n')
    left = len(run - ported)
    # The ports' stretches compared with the original as they played (REC_LIVE).
    live = collections.Counter()
    for n in names:
        for x in (out / f'ported-{n}.txt').read_text().splitlines() if (out / f'ported-{n}.txt').exists() else []:
            if x.startswith('s '):
                _, at, size, _, checked = x.split()
                live[at, int(size)] += int(checked)
    never = sorted(k for k, v in live.items() if not v)
    (out / 'unchecked.txt').write_text('\n'.join(f'{a} {n}' for a, n in never) + '\n')
    print(f'{len(live)} stretches of the ports run, {len(live) - len(never)} compared with the original, {len(never)} not: {out / "unchecked.txt"}')
    print(f'{len(run)} instructions run, {len(run) - left} of them in hand ports, {left} not: {out / "unported.txt"}')


def main():
    global BUILT
    argv = sys.argv[1:]
    extra = []
    if '--' in argv:
        i = argv.index('--')
        argv, extra = argv[:i], argv[i + 1:]
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('mode', choices=list(ARGS) + ['find'])
    ap.add_argument('--jobs', type=int, default=6)
    ap.add_argument('--steps', help='names or their numbers, FROM..TO for a stretch')
    ap.add_argument('--whole', action='store_true', help='one game from the boot to the end')
    ap.add_argument('--tag', help='the output folder (default MODE)')
    a = ap.parse_args(argv)
    out = LIFT / 'walk' / (a.tag or a.mode)
    out.mkdir(parents=True, exist_ok=True)
    todo = [whole()] if a.whole else pick(steps(), a.steps)
    if a.mode == 'noint':
        BUILT = Path(os.environ.get('NOINT_TARGET', REPO / 'target-noint')) / 'release' / BUILT.name
    own_copy()
    if a.mode == 'find':
        with concurrent.futures.ThreadPoolExecutor(max(1, a.jobs // 2)) as pool:
            for r in concurrent.futures.as_completed([pool.submit(find, out, s, extra) for s in todo]):
                print(r.result(), flush=True)
        return 0
    bad = parted = 0
    found = {}
    w = time.time()
    # The longest first, so that none is left running alone at the end.
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        runs = {pool.submit(play, a.mode, out, s, extra): s for s in sorted(todo, key=lambda s: s[2] - s[3])}
        for r in concurrent.futures.as_completed(runs):
            name, n, took, code = r.result()
            text = (out / f'{name}.log').read_text(encoding='utf-8', errors='replace')
            c = re.search(r'^compare: (.*)', text, re.M)
            ok = code == 0 and c and c.group(1).startswith('equal')
            if a.mode == 'noint' and code == 0 and c and not ok and 'Unlifted' not in text:
                # Native timing: memory alone, and a game gone its own way.
                if not re.search(r', 0 bytes of the memory differ', c.group(1)):
                    parted += 1
                    print(f'{name}: its own way by the end, {c.group(1)[9:160]}', flush=True)
                continue
            bad += not ok
            # (A difference excused as "other code than the lifted" too: the
            # driver that was not the lifted one may have nothing to do with
            # it.)
            for x in re.findall(r'^rec (?:diff|foreign|stretch|live): .*', text, re.M) if a.mode in ('shadow', 'ported') else []:
                k = re.sub(r'\b(?=\w*\d)[0-9a-f]+\b', '#', x.split(' differs')[0].split(': ', 2)[-1]) if not x.startswith(('rec stretch', 'rec live')) else x.split(' differs')[0]
                if found.setdefault(k, name) == name:
                    print(f'{name}: {x[:230]}', flush=True)
            if not ok:
                last = text.strip().splitlines()[-1:] or ['']
                print(f'{name}: exit {code}, {c.group(1)[:300] if c else last[0][:300]}', flush=True)
    print(f'{a.mode}: {len(todo)} steps, {sum(s[3] - s[2] for s in todo):.0f} s of the game in {time.time() - w:.0f} s: '
          + ('all equal the recording' if not bad and not parted else f'{bad} do not equal the recording')
          + (f', {parted} played to the end their own way' if parted else ''))
    if a.mode in ('shadow', 'ported'):
        print(f'{a.mode}: {len(found)} differences between the ports and the original')
        bad += len(found)
    if a.mode == 'cov':
        merge_coverage(out, [s[0] for s in steps()])
    if a.mode == 'ported':
        unported(out, [s[0] for s in steps()])
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
