#!/usr/bin/env python3
"""Which seg000 routines return flags their callers read.

    python tools/lift/flags_used.py [--all] > ../dune-lift/flags_used.txt

For every direct `call X` in the generated code's instruction comments
(crates/dune-rec/src/generated.rs, made from your own DNCDPRG.EXE), the
code after the call is followed (through unconditional jumps, both ways
of conditional ones, up to 40 instructions) until each flag is either
read (a conditional jump, adc/sbb, rcl/rcr, lahf, cmc, loop[n]z,
into; pushf only when what it saved is not taken back by a popf, see
walk) or overwritten by an instruction that sets it. A routine whose
returned flags no caller reads needs no flag-exact result in a readable
port: only its registers and memory matter. Prints, per routine: the
flags read after some call (C Z S O P A D), and the number of call
sites; `--all` lists routines with none too.

Indirect calls and jumps (through registers and tables) take their
targets from the coverage files (`j SITE TARGET` lines, $LIFT_DATA/cov):
an indirect call adds its return site, as a direct one does; a routine
reached by an indirect jump returns to the jumping routine's callers, so
it gets their flags. A routine no call or jump of any run reaches is
listed as `unknown` and assumed to have all its flags read.
"""
import os
import re
import sys

repo = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
src = open(os.path.join(repo, 'crates/dune-rec/src/generated.rs'), encoding='utf-8').read()

insn = {}
order = re.findall(r'// ([0-9a-f]{4}): (.*)', src)
for a, text in order:
    insn.setdefault(int(a, 16), text.strip())
addrs = sorted(insn)
# The next instruction: the next address decoded, unless code decoded from
# elsewhere overlaps (an entry in the middle of an instruction, which only
# the harness reaches): then the one the generated code lists after it in
# its block (the instruction's own length).
listed = {}
for (a, _), (b, _) in zip(order, order[1:]):
    a, b = int(a, 16), int(b, 16)
    if 0 < b - a <= 6:
        listed.setdefault(a, set()).add(b)
nxt = {}
for i, a in enumerate(addrs[:-1]):
    after = listed.get(a)
    nxt[a] = addrs[i + 1] if not after or addrs[i + 1] in after else min(after)
table = re.search(r'pub static ROUTINES[^=]*=\s*&\[(.*?)\];', src, re.S).group(1)
table_entries = {int(a, 16) for a in re.findall(r'\(0x([0-9a-f]+),', table)}
entries = set()
# Also every direct call target and every hand port's entry: some start in
# the code of a generated routine (`setup_lip_sync_data_from_sprite_sheet`
# at 91A0h, inside 9197h's), and a call to one must know what it reads.
entries |= {int(a, 16) for a in re.findall(r'// [0-9a-f]{4}: call 0x([0-9A-F]+)\s*$', src, re.M)}
hand_entries = {int(a, 16) for a in re.findall(r'\(0x([0-9a-f]+), \w+::',
                                              open(os.path.join(repo, 'crates/dune-rec/src/hand/mod.rs'), encoding='utf-8').read())}
entries |= hand_entries
entries = sorted(table_entries | {a for a in entries if a in insn})

ALL = set('CZSOPA')
# Flags each mnemonic reads / writes (8086; undefined results count as written).
JCC = {
    'jo': 'O', 'jno': 'O', 'jb': 'C', 'jae': 'C', 'jnb': 'C', 'jc': 'C', 'jnc': 'C',
    'je': 'Z', 'jz': 'Z', 'jne': 'Z', 'jnz': 'Z', 'jbe': 'CZ', 'ja': 'CZ', 'jna': 'CZ', 'jnbe': 'CZ',
    'js': 'S', 'jns': 'S', 'jp': 'P', 'jnp': 'P', 'jpe': 'P', 'jpo': 'P',
    'jl': 'SO', 'jge': 'SO', 'jnge': 'SO', 'jnl': 'SO', 'jle': 'ZSO', 'jg': 'ZSO', 'jng': 'ZSO', 'jnle': 'ZSO',
}
READS = {'adc': 'C', 'sbb': 'C', 'rcl': 'C', 'rcr': 'C', 'cmc': 'C', 'pushf': 'CZSOPA', 'lahf': 'CZSPA',
         'loopz': 'Z', 'loope': 'Z', 'loopnz': 'Z', 'loopne': 'Z', 'into': 'O', 'daa': 'CA', 'das': 'CA',
         'aaa': 'A', 'aas': 'A', 'salc': 'C'}
WRITES = {
    'add': ALL, 'adc': ALL, 'sub': ALL, 'sbb': ALL, 'cmp': ALL, 'and': ALL, 'or': ALL, 'xor': ALL,
    'test': ALL, 'neg': ALL, 'inc': set('ZSOPA'), 'dec': set('ZSOPA'), 'shl': ALL, 'sal': ALL,
    'shr': ALL, 'sar': ALL, 'mul': ALL, 'imul': ALL, 'div': ALL, 'idiv': ALL, 'clc': {'C'}, 'stc': {'C'},
    'cmc': {'C'}, 'popf': ALL, 'sahf': set('CZSPA'), 'rol': {'C', 'O'}, 'ror': {'C', 'O'},
    'rcl': {'C', 'O'}, 'rcr': {'C', 'O'}, 'scasb': ALL, 'scasw': ALL, 'cmpsb': ALL, 'cmpsw': ALL,
    'daa': ALL, 'das': ALL, 'aaa': ALL, 'aas': ALL, 'aam': ALL, 'aad': ALL,
}
STOP = ('ret', 'retf', 'iret', 'int ', 'hlt', 'call ', 'jmp far', 'jmp word', 'jmp dword', 'jmp bx', 'jmp ax', 'jmp si', 'jmp di', 'jmp bp', 'jmp cx', 'jmp dx')


def target(t):
    m = re.search(r'0x([0-9A-Fa-f]+)\s*$', t)
    return int(m.group(1), 16) if m else None


import bisect


def nearest(a):
    """The nearest entry at or before an address."""
    i = bisect.bisect_right(entries, a) - 1
    return entries[i] if i >= 0 else None


OWNER_BACK = 40  # entries looked back over for one whose code reaches an address
_owner = {}


def owner(a):
    """The routine an address belongs to: the nearest entry at or before
    it whose code (`body`) reaches it, else the nearest entry. (Entries
    reached only through a table, such as the hand ports at E1A2h-E1CBh,
    stand before code of another routine: E1D1h-E240h is the mouse
    routine's, reached by its jump at DFBEh.)"""
    if a in _owner:
        return _owner[a]
    o = nearest(a)
    if o is not None and o != a:
        i = bisect.bisect_right(entries, a)
        for e in reversed(entries[max(0, i - OWNER_BACK):i]):
            if e not in bodies:
                bodies[e] = body(e)
            if a in bodies[e]:
                o = e
                break
    _owner[a] = o
    return o


def body(e):
    """The code a routine runs from its entry up to its RETs: direct jumps
    and both ways of conditional ones followed, calls stepped over."""
    seen, todo = set(), [e]
    while todo and len(seen) < 4000:
        a = todo.pop()
        if a in seen or a not in insn:
            continue
        seen.add(a)
        t = insn[a]
        op = t.split()[0]
        if op in ('ret', 'retf', 'iret', 'hlt') or far(t) and op.startswith('jmp'):
            continue
        tg = target(t)
        if op == 'jmp' or op.startswith('jmp'):
            if tg is not None and 'far' not in t and 'ptr' not in t:
                todo.append(tg)
            continue
        if (op in JCC or op in ('loop', 'jcxz')) and tg is not None:
            todo.append(tg)
        if a in nxt:
            todo.append(nxt[a])
    return seen


bodies = {}


# Targets of indirect calls and jumps (site -> targets) seen in the
# coverage runs ($LIFT_DATA/cov, `j SITE TARGET` lines), seg000 only.
lift_data = os.environ.get('LIFT_DATA', os.path.join(repo, '..', 'dune-lift'))
cov_dir = os.path.join(lift_data, 'cov')
IND = {}
ran = set()  # seg000 instructions run in the games (not the harness)
for f in sorted(os.listdir(cov_dir)) if os.path.isdir(cov_dir) else []:
    for line in open(os.path.join(cov_dir, f), encoding='utf-8'):
        p = line.split()
        if len(p) == 2 and p[0] == 'i' and not f.startswith('cov-ce'):
            ran.add(int(p[1], 16))
        if len(p) >= 3 and p[0] == 'j' and p[1].startswith('1000:') and p[2].startswith('1000:'):
            tg = int(p[2][5:], 16)
            # The call-each harness calls through registers holding anything
            # (`call bp` in C097h with a random BP): of its targets only the
            # routines with a port count; the others start in the middle of
            # an instruction and no game reaches them.
            if f.startswith('cov-ce') and tg not in hand_entries:
                continue
            IND.setdefault(int(p[1][5:], 16), set()).add(tg)

# Call tables the coverage runs don't cover fully: `troops_tick`'s call
# through the job handlers (CS:6C26h, 16 words: the code addresses below;
# job 6, 739Eh, has no generated code, no run reached it). The saves reach
# only some of the jobs. The answer list's click handlers (UI list 1FFEh,
# set up at A24Ah: buy, refuse, haggle), jumped to from D451h: no coverage
# run answers a smuggler; nor clicks the talk list's tenth (931Fh).
for site, targets in {0x6cba: [0x6fe5, 0x70cc, 0x0f66, 0x71ef, 0x72b0, 0x7693, 0x7711, 0x767d],
                      0xd451: [0x241a, 0x2431, 0x2453, 0x931f]}.items():
    IND.setdefault(site, set()).update(targets)


def far(t):
    """A far call or an INT: into BIOS, DOS or a driver, which give the
    flags back (IRET) or set their own. No service reads the result flags
    (the shadow check doesn't compare them at a service either): passed
    through."""
    return t.startswith('int ') or (t.startswith('call ') and ('far' in t or 'dword' in t))


def reach(e):
    """The instructions run from `e`: fall-through, direct jumps (both ways
    of conditional ones), calls stepped over and their targets."""
    seen, todo = set(), [e]
    while todo and len(seen) < 20000:
        a = todo.pop()
        if a in seen or a not in insn:
            continue
        seen.add(a)
        t = insn[a]
        op = t.split()[0]
        tg = target(t)
        if t.startswith('call ') and not far(t) and tg is not None and 'ptr' not in t:
            todo.append(tg)
        if op in ('ret', 'retf', 'iret', 'hlt'):
            continue
        if op == 'jmp':
            if tg is not None and 'far' not in t and 'ptr' not in t:
                todo.append(tg)
            continue
        if (op in JCC or op in ('loop', 'jcxz')) and tg is not None:
            todo.append(tg)
        if a in nxt:
            todo.append(nxt[a])
    return seen


# Entries in the middle of an instruction of the ported routines' code
# (the harness calls them; no game does): not routines. A RET after one is
# the real routine's.
real = set()
for h in sorted(hand_entries):
    if h not in real:
        real |= reach(h)
inside = set()
for a in real:
    if a in nxt:
        inside.update(range(a + 1, nxt[a]))
junk = {e for e in entries if e in inside and e not in hand_entries}
entries = [e for e in entries if e not in junk]
_owner.clear()
bodies.clear()


LIMIT = 200  # instructions followed from a return or a routine's entry
READ = {}  # routine -> flags its callers read (grown to a fixed point)
IN = {}    # routine -> flags it reads as they were when it was called
PASS = {}  # routine -> flags that can reach one of its RETs unwritten


def direct_call(t):
    """The target of a direct near call, else None."""
    if t.startswith('call ') and 'far' not in t and 'ptr' not in t:
        return target(t)
    return None


def context_read(o):
    """What the callers read of the flags at a RET (or a tail jump) in the
    code of routine `o`: its own callers, and those of every routine that
    jumps into its code (and so on)."""
    out, todo, seen = set(), [o], set()
    while todo:
        x = todo.pop()
        if x is None or x in seen:
            continue
        seen.add(x)
        out |= READ.get(x, set())
        todo.extend(midjumped.get(x, ()))
    return out


def walk(start, after_return):
    """Flags read before being set, from `start`.

    `after_return`: `start` follows a call; flags live at a RET go to this
    routine's callers (read if they read them). Otherwise `start` is a
    routine's entry and the walk gives what it reads of its caller's flags;
    flags live at its RET pass back to the caller, which follows them on.
    A call reads what the callee reads on entry; on after it go only the
    flags that can reach one of the callee's RETs unwritten. Returns, for
    an entry, also those flags (what reaches a RET unwritten). What can't be followed
    (an INT, an indirect jump or call, past the limit) counts as read."""
    out = set()
    passed = set()
    # `saved`: the flags a `pushf` put on the stack that are live (read
    # after the `popf` that takes them back), None when there is none.
    stack = [(start, frozenset(ALL), 0, None)]
    seen = set()
    while stack:
        a, live, n, saved = stack.pop()
        if (not live and not saved) or (a, live, saved) in seen:
            continue
        if n > LIMIT or a not in insn:
            out |= live | (saved or set())
            passed |= live
            continue
        seen.add((a, live, saved))
        t = insn[a]
        op = t.split()[0]
        if op in ('rep', 'repe', 'repne', 'repz', 'repnz', 'lock') and len(t.split()) > 1:
            op = t.split()[1]
        if op in JCC:
            out |= live & set(JCC[op])
            tg = target(t)
            if tg is not None:
                stack.append((tg, live, n + 1, saved))
            if a in nxt:
                stack.append((nxt[a], live, n + 1, saved))
            continue
        if op == 'pushf':
            # Saved, not read: the `popf` that takes them back makes them
            # live again (what is read after it is read of them). A second
            # `pushf` before it: the first one's are seen as read.
            if saved:
                out |= saved
            saved = frozenset(live)
            if a in nxt:
                stack.append((nxt[a], live, n + 1, saved))
            continue
        if op == 'popf' and saved is not None:
            if a in nxt:
                stack.append((nxt[a], saved, n + 1, None))
            continue
        if saved and (op == 'pop' or op in ('ret', 'retf', 'iret')):
            # The pushed flags could be taken some other way: read.
            out |= saved
            saved = None
        if op in READS:
            out |= live & set(READS[op])
        if op in ('ret', 'retf', 'iret'):
            if after_return:
                # The RET returns to the callers of the routine the walk
                # started in (or of those that jump into its code), even
                # when it is in another routine's code it jumped to.
                out |= live & context_read(owner(start))
            else:
                passed |= live
            continue
        if far(t):
            # Passed through: still live after it.
            if a in nxt:
                stack.append((nxt[a], live, n + 1, saved))
            continue
        if t.startswith('call '):
            d = direct_call(t)
            ds = [d] if d is not None else sorted(IND.get(a, ()))
            if not ds or any(x not in IN for x in ds):
                out |= live | (saved or set())
                passed |= live
                continue
            for x in ds:
                out |= live & IN[x]
            live = live & set.union(*(PASS[x] for x in ds))
            if a in nxt:
                stack.append((nxt[a], live, n + 1, saved))
            continue
        if t.startswith('jmp') and target(t) is None and 'far' not in t and 'dword' not in t and a in IND:
            # An indirect jump: on at each target the runs took.
            for x in IND[a]:
                stack.append((x, live, n + 1, saved))
            continue
        if any(t.startswith(s) for s in STOP):
            out |= live | (saved or set())
            passed |= live
            continue
        live = live - WRITES.get(op, set())
        if op == 'jmp' or op.startswith('jmp'):
            tg = target(t)
            if tg is not None and 'far' not in t:
                stack.append((tg, live, n + 1, saved))
            continue
        if op in ('loop', 'jcxz'):
            tg = target(t)
            if tg is not None:
                stack.append((tg, live, n + 1, saved))
        if a in nxt:
            stack.append((nxt[a], live, n + 1, saved))
    return out if after_return else (out, passed)


# The targets of indirect calls that aren't routines (the harness calls
# through BP with anything in it): what they read on entry comes from
# their code, as for a routine, without making them routines (owner()).
starts = entries + sorted({x for site, tgs in IND.items() if insn.get(site, '').startswith('call ')
                           for x in tgs if x in insn} - set(entries))
for e in starts:
    IN[e] = set()
    PASS[e] = set()
changed = True
while changed:
    changed = False
    for e in starts:
        fl, ps = walk(e, False)
        if fl != IN[e] or ps != PASS[e]:
            IN[e], PASS[e] = fl, ps
            changed = True


def reads_after(ret):
    """Flags read after a call returning to `ret` (before being set)."""
    return walk(ret, True)


calls = {}
for a, t in insn.items():
    if t.startswith('call ') and 'far' not in t and 'ptr' not in t:
        tg = target(t)
        if tg is not None and a in nxt:
            calls.setdefault(tg, []).append(nxt[a])

def ghost(a):
    """A jump no game makes: in a routine without a port that nothing
    calls, and never run but by the harness (code decoded from the middle
    of an instruction)."""
    o = owner(a)
    return o not in hand_entries and o not in calls and a not in ran


# Indirect calls and jumps seen in the coverage runs.
jumped = {}  # target -> routines that jump there indirectly
# Routine -> routines that jump into its middle: a RET in its code then
# also returns to their callers (for what is read after a call made in
# that code), though its own mask (its port's exit flags) is only what
# its callers read.
midjumped = {}
for site, tgs in IND.items():
    t = insn.get(site, '')
    for tg in tgs:
        if t.startswith('call ') and not far(t) and site in nxt:
            if nxt[site] not in calls.setdefault(tg, []):
                calls[tg].append(nxt[site])
        elif t.startswith('jmp') and 'far' not in t and 'dword' not in t and owner(site) is not None and not ghost(site):
            jumped.setdefault(tg, set()).add(owner(site))

# Direct jumps into another routine's entry (tail calls), and code that
# runs on into the next routine: its RET returns to the jumper's callers.
entry_set = set(entries)


bodies = {}


def owners_of(tg):
    """The routines whose code reaches `tg` (not merely the one before it)."""
    o = owner(tg)
    out = []
    # Look back over a few routines before it: a body can run past later
    # entries only by jumping.
    i = bisect.bisect_right(entries, tg)
    for e in entries[max(0, i - 8):i]:
        if e not in bodies:
            bodies[e] = body(e)
        if tg in bodies[e]:
            out.append(e)
    return out if out else ([o] if o is not None and o == tg else [])


for a, t in insn.items():
    op = t.split()[0]
    if (op in JCC or op == 'jmp') and 'far' not in t and 'ptr' not in t and not ghost(a):
        tg = target(t)
        if tg in entry_set and owner(a) not in (None, tg):
            jumped.setdefault(tg, set()).add(owner(a))
        elif tg is not None and tg not in entry_set and owner(a) is not None:
            # Into the middle of another routine (one whose code reaches
            # there): its RETs then return to the jumping routine's callers
            # Also the routine before it, whose RETs a RET there counts
            # as (owner()): only RET reads widen, never a mask.
            for o in set(owners_of(tg)) | {owner(tg)}:
                if o is not None and o != owner(a):
                    midjumped.setdefault(o, set()).add(owner(a))
for e in entries:
    i = bisect.bisect_left(addrs, e)
    if i > 0:
        prev = addrs[i - 1]
        t = insn[prev]
        if nxt.get(prev) == e and not any(t.startswith(x) for x in ('ret', 'retf', 'iret', 'jmp', 'hlt')) and owner(prev) not in (None, e) and not ghost(prev):
            jumped.setdefault(e, set()).add(owner(prev))

# Routines nothing reaches in any run: assume all flags read.
for e in entries:
    READ[e] = set() if e in calls or e in jumped else set(ALL)
changed = True
while changed:
    changed = False
    for e in entries:
        if e not in calls and e not in jumped:
            continue
        fl = set()
        for r in calls.get(e, []):
            fl |= reads_after(r)
        for j in jumped.get(e, ()):
            # The jump may run on behalf of the routines that jump into
            # j's code, too.
            fl |= context_read(j)
        if fl != READ[e]:
            READ[e] = fl
            changed = True

names = dict((int(e, 16), n) for e, n in re.findall(r'\(0x([0-9a-f]+), "([^"]+)"\)', src))
show_all = '--all' in sys.argv
if '--why' in sys.argv:
    # Where a routine's mask comes from: per call site, the flags read
    # after it and whether they reach the RET (then the caller's own
    # mask, followed up to a few levels).
    def why(e, depth, seen):
        for r in calls.get(e, []):
            fl = ''.join(f for f in 'CZSOPA' if f in reads_after(r))
            print('  ' * depth + f'{e:04x} called from {owner(r) or 0:04x} (ret {r:04x}): {fl or "-"}')
            o = owner(r)
            if fl and o is not None and o not in seen and depth < 6:
                seen.add(o)
                why(o, depth + 1, seen)
        for j in sorted(jumped.get(e, ())):
            print('  ' * depth + f'{e:04x} jumped to from {j:04x}: {"".join(f for f in "CZSOPA" if f in READ[j]) or "-"}')
    for x in sys.argv[sys.argv.index('--why') + 1:]:
        why(int(x, 16), 0, set())
    sys.exit(0)
if '--at' in sys.argv:
    # The flags read from each address given (hex) before being set,
    # following on into the routine's callers at its RET: where a port can
    # stop inside a routine (`c.run(at, ..)`), the original goes on from
    # there with the port's flags.
    for x in sys.argv[sys.argv.index('--at') + 1:]:
        a = int(x, 16)
        fl = ''.join(f for f in 'CZSOPA' if f in walk(a, True)) if a in insn else '?'
        print(f'{a:04x} {fl or "-"}')
    sys.exit(0)
if '--in' in sys.argv:
    # What each routine reads of the flags it is called or jumped to with:
    # a port must set these before `c.call`/`c.jump` to it.
    # Then the flags that can reach one of its RETs as it was entered
    # with them: a port that jumps to it (or returns right after calling
    # it) must have those exact too, where its own callers read them.
    for e in entries:
        fl = ''.join(f for f in 'CZSOPA' if f in IN.get(e, ALL))
        ps = ''.join(f for f in 'CZSOPA' if f in PASS.get(e, ALL))
        print(f'{e:04x} {fl or "-"} {ps or "-"}')
    sys.exit(0)
used = 0
for e in entries:
    sites = calls.get(e, [])
    fl = READ[e]
    flags = ''.join(f for f in 'CZSOPA' if f in fl)
    if flags:
        used += 1
    how = len(sites) if sites else 'jumped' if e in jumped else 'unknown'
    if flags or show_all:
        print(f'{e:04x} {flags or "-":6} {how:>8}  {names.get(e, "")}')
print(f'# {used} of {len(entries)} routines return flags a caller reads', file=sys.stderr)

if '--rust' in sys.argv:
    # The table the shadow check uses (crates/dune-rec/src/hand/flags_read.rs):
    # per routine whose callers read fewer than all six flags, the mask of
    # those they read. Addresses and flag masks only: no game data.
    bit = {'C': 0x001, 'P': 0x004, 'A': 0x010, 'Z': 0x040, 'S': 0x080, 'O': 0x800}
    out = ['//! Generated by `tools/lift/flags_used.py --rust`: for each seg000 routine',
           '//! whose callers read fewer than all of CF, PF, AF, ZF, SF and OF after',
           '//! it returns, the mask of the ones they read. The shadow check ignores',
           '//! the others in the result of a port, so readable ports need not keep them.',
           '',
           'pub static FLAGS_READ: &[(u16, u16)] = &[']
    for e in entries:
        fl = READ[e]
        if fl != ALL:
            m = sum(bit[f] for f in fl)
            out.append(f'    (0x{e:04x}, 0x{m:03x}),')
    out.append('];')
    path = os.path.join(repo, 'crates/dune-rec/src/hand/flags_read.rs')
    open(path, 'w', encoding='utf-8', newline='\n').write('\n'.join(out) + '\n')
