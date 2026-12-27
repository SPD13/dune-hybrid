"""Code pointers in seg000's own data, from DNCDPRG.lst: `dw` values that
point at a code label (jump tables the coverage files may have seen only in
part), and `dd 0000XXXXh` far pointers into seg000 (the interrupt handlers
the program installs, segment filled in at run time); and the labels with
no cross-reference (reached only through a computed address); and the
numbers put in BP for a routine that calls BP (`mov bp, 401fh`, `call
gfx_call_bp_with_front_buffer_as_screen`), which have no label at all where
only that reaches them. Prints them as
`1000:XXXX` block starts for dune-lift --leaders."""
import re, sys

# The routines that call or jump to their caller's BP.
CALL_BP = {
    "transition", "copy_pal_and_transition", "gfx_call_bp_with_front_buffer_as_screen",
    "wait_processing_frame_tasks_interruptable", "loc_036ee", "loc_06603", "loc_0661d", "loc_06639", "loc_0c8fb",
}

labels, dws, dds, lone, code, bps, bp = set(), [], set(), set(), set(), set(), None
for l in open(sys.argv[1], encoding="latin-1"):
    m = re.match(r"seg000:([0-9a-f]{4})\s+(loc|sub)_0([0-9a-f]{4})", l)
    if m:
        labels.add(int(m.group(1), 16))
        if "XREF" not in l:
            lone.add(int(m.group(1), 16))
    m = re.match(r"seg000:([0-9a-f]{4})\s+dw\s+([0-9a-f]+)h", l)
    if m:
        dws.append(int(m.group(2), 16))
    m = re.match(r"seg000:([0-9a-f]{4})\s+dd\s+0000([0-9a-f]{4})h", l)
    if m:
        dds.add(int(m.group(2), 16))
    m = re.match(r"seg000:([0-9a-f]{4})\s+([a-z]\w*)\s*([^;]*)", l)
    if m and m.group(2) not in ("db", "dw", "dd"):
        code.add(int(m.group(1), 16))
        op, x = m.group(2), m.group(3).strip()
        n = re.match(r"bp, 0?([0-9a-f]{1,4})h$", x)
        if op == "mov" and n:
            bp = int(n.group(1), 16)
        elif op in ("call", "jmp", "ret"):
            if bp is not None and x in CALL_BP:
                bps.add(bp)
            bp = None
for t in sorted(set(t for t in dws if t in labels) | {t for t in dds if 0x100 <= t < 0xF4B0} | lone | (bps & code)):
    print(f"1000:{t:04x}")
