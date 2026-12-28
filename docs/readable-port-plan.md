# From exact ports to readable Rust

The decompile has two kinds of Rust code for the game's routines:

- **The generated code** (`crates/dune-rec/src/generated*.rs`): every
  instruction of the original, made by the lifter from your own
  DNCDPRG.EXE. Not in git.
- **The hand ports** (`crates/dune-rec/src/hand/`): one function per
  routine, written from the listing. Nearly every routine of the game's
  code segment has one; what is left either isn't a real routine or never
  runs in this setup (see "What is left" below).

The hand ports are exact: each one counts the original's instructions
(`c.run(at, n)`), keeps the CPU flags as the original leaves them, and
works on the 8086's registers and memory. That is what lets the shadow
check compare every call with the original, but it is not yet code a
person would write. This plan is the next step: Rust that reads like a
program about Dune, still checked against the original at every step.

## What "readable" means here

1. **Named game state instead of offsets.** `troop.activity()` instead of
   `c.byte(si + 3)`, `GameTime::now()` instead of `c.word(2)`.
2. **No flag bookkeeping where nobody reads the flags.** A port keeps
   flag-exact results only where a caller tests them.
3. **No instruction counts in the logic.** Timing stays exact, but as one
   cost per path, not interleaved with the code.
4. **Real control flow.** Returned values instead of registers, enums
   instead of magic numbers, loops instead of labels.

Steps 1 to 3 keep the port exact, so the shadow check still compares every
call. Step 4 eventually leaves the 8086 model behind, and only whole-run
checks can follow it.

## Stage A: readable but exact (the shadow check still applies)

Work module by module (troops first: small records, many callbacks, all
reached in real play). For each:

1. **Typed views of the data.** A `game` module with accessors over the
   game's memory: `Troop` (27-byte records), `Location`, `Npc`, the
   dialogue state, the clock. Each accessor reads and writes the same
   bytes the ports use today. The layouts come from the listing and the
   ports already written. The OpenRakis notes give save-file offsets: use
   them only as hints, and check each against the listing (the clean-room
   rule).
2. **Drop dead flags.** `tools/lift/flags_used.py` lists, for each
   routine, the flags any caller reads after it returns. It follows the
   code after every call site (direct ones, and the indirect calls and
   jumps the coverage runs saw), into callees (what they read on entry,
   and which flags reach their RET unwritten), and through tail jumps.
   A jump into the middle of another routine's code (one whose code
   reaches there from its entry) makes the RETs in that code return to
   the jumper's callers too: that counts for what is read after the calls
   made in the shared code and for its tail jumps (code run on behalf of
   the routines that jump into it), not for the routine's own mask (its
   port runs only from its entry). `--why ADDR` shows where a mask comes
   from. An INT passes the flags through: no service reads the result
   flags, and the shadow check doesn't compare them at a service.
   When the analysis changes, `tools/lift/recheck_dropped.py BASE` puts
   the ports the tools converted (those with `pure::`) back to their
   exact form where the conversion's rules would now refuse them (masks
   only shrink safely); hand rewrites (anything but the tools' own
   output, and the ports listed in `tools/lift/hand_ports.txt`) it only
   lists, for a look.
   Whatever it cannot follow counts as read: code never run (not in the
   generated code), an indirect target no run took. INT and far calls
   (BIOS, DOS, the drivers) pass the flags through.

   Besides the generated code's routines, every direct call target and
   every hand port's entry counts as a routine (some start inside a
   generated routine's code: `setup_lip_sync_data_from_sprite_sheet` at
   91A0h), and the targets of indirect calls get what they read on entry
   from their own code. The call-each harness calls through registers
   holding anything (`call bp` in C097h with a random BP): of its
   indirect targets only those with a port count. An entry that starts in
   the middle of an instruction of the ported routines' code (only the
   harness reaches one) is no routine: a RET after it belongs to the real
   one. And the instruction after another is the one the generated code
   lists next in its block, not the next address decoded (code decoded
   from such an entry overlaps it). What is read after a call follows the
   code on to a RET, and that RET returns to the callers of the routine
   the call was made in (or of the routines that jump into its code),
   whichever routine's code the RET is in. A jump counts only where a
   game could make it: not from a routine without a port that nothing
   calls, at an instruction no game ran (code decoded from the middle of
   an instruction, which only the harness reaches). The current result:

   | Routines | Flags their callers read |
   |---|---|
   | 850 | none: the port can drop every flag-exact helper on its result |
   | 318 | some (CF alone 224, CF and ZF 65, ZF alone 26, ...) |
   | 48 | all, or unknown |

   A `pushf` ... `popf` pair passes the flags through (2026-11-19): the
   walk keeps the flags live at the `pushf` aside and makes them live
   again at the `popf`, so only what is read after it counts (a `pop`
   or a return in between still counts them as read). Before, a `pushf`
   read them all, and everything that returned into such code (the
   intro's whole chain through `resume_from_0309`, the HNM players, ...)
   had all its flags read: 258 routines then, 48 now.

   `flags_used.py --rust` writes the table
   (`crates/dune-rec/src/hand/flags_read.rs`); the shadow check takes
   the original's value for every flag no caller reads, so a port that
   drops them still compares equal. A flag the port leaves different
   can still reach memory through an interrupt's frame on the stack where
   the port stops: that lands in the dead stack, which the checks leave
   out (see "Where a port stops" below).
3. **Timing as a cost.** Replace the interleaved `c.run` calls with one
   cost per straight path, computed from the listing by a helper (the
   `n` arguments are already sums of path lengths). The bail points stay:
   a port must still stop where an interrupt is due. That is the one
   constraint the readable code keeps from the 8086.
   Most ports now have this shape: of the `run`s, nearly all are
   followed by a call (about 1900), a branch (1000), the end of a block
   (800) or an exit (900), not by another `run`.
   `tools/lift/merge_runs.py` merges what was left: a `run` followed,
   at the same nesting, only by plain statements and then another `run`
   becomes one `run` of both counts (24 places, mostly across a `rep`
   whose iterations the first count already held). It leaves alone a
   second count that uses a name the code between binds or changes, a
   one-instruction stretch (how a port reads or writes memory a handler
   shares, right after its `run`), the ports that touch such memory, and
   anything between that can stop or run code. Under `REC_INPLACE` an
   interrupt inside a merged stretch is placed by stepping the original
   from its start (`state_at`), so the boundary removed needed no exact
   registers any more; without it the port bails at the earlier `run`,
   before anything is written.
4. Each port, as it is rewritten, still has to pass the shadow check in
   real play (English and German, the saves) and `validate.sh`.

### Progress

The troops (`hand/troops.rs`, with the views in `hand/game.rs`: `Troop`,
`Location`, the troop state bits, the game time, charisma, the location
the player is at, a location's needs and chain) are done: every routine
in the readable shape, each checked equal call by call in the saves and
the harness, but three whose result is the flags themselves, which stay
as they are: `troop_ptr` (the flags of byte 3 against 80h),
`troop_particle` (ZF through `loopne` / `jcxz`) and the
`set_troop_bit_10` family (CF made by `stc` / `cmc` over a test, kept
by `pushf` / `popf` and returned).

Dialogue (`hand/dialogue.rs`) is done the same way: the phrase and
sentence steps, the text's frame task, the text's layout and line
breaking, the speakers and their gauges, the phrase over the map, the
talking head and speech bubble, the book page and text box, the entries
said, the clicks, the head's lip sync set-up and the rects the head
changed (the `lahf` bytes of its compares as data, `pure::lahf_cmp`).
What flag helpers are left are the exits' flags and those an indirect
call or the driver sees.

Map, story, the globe, UI, voice and panels: their ports whose callers
read no flags but which the tool below can't convert (a driver call, a
flag used as data such as `rcl` from a seed, a `pushf` / `popf` pair)
are being converted by hand: everything but the flags a driver call or
an indirect call sees. `pushf` / `popf` pairs still push the exact flags
(the word stays below SP, in the dead stack, but is written).

The engine modules (dos, files, hnm, input, draw, frame, text) were
then done the same way, by hand: each flag helper kept is commented
with its reader (an exit the callers read, an INT or driver call, a
callee that reads flags on entry, a stop where the original reads them).
576 flag-helper calls are left in the hand ports, nearly all of them
such readers'. The start-up before the game's timer handler
(`measure_pit_speed`, `initialize_mouse`, `initialize_joystick`,
`read_game_port`, `open_dune_dat`) keeps its flags at every stop (see
"Where a port stops"), and `parse_command_line` still differs in the
harness, so those are left as they are.

**Dead flags dropped everywhere else, mechanically.**
`tools/lift/drop_flags.py` takes each port whose callers read no flags
and removes its flag-only statements (a port that reads a flag only right
after a call, the callee's, counts as not reading any), turning the rest of the flag
helpers into their flag-free forms (`hand/pure.rs`: `pure::add(W, a, b)`
for `c.add(W, a, b)`, same results). It leaves a port alone when
anything could still see those flags: it reads a flag itself, calls or
jumps to a routine that reads flags on entry or one the analysis doesn't
know (for a jump into the middle of one, what is read from there on:
`flags_used.py --at`), calls through a register (not a loop over a
literal list of targets), has an INT or far call run that doesn't get
the flags of a call just before it, or hands its
context to a helper that could (followed through the helpers), or can
stop where the original goes on reading flags (a `run` that is not a
call's return: `check_stops.py`). Reading DF (the string direction) is
no reason: no operation sets it. A port
whose callers do read flags is converted too when it never returns
itself: it ends only in tails to routines that read no flags and pass
none through to their RET, so its callers see theirs. A port with
several entries (`match start`) counts the masks of all of them.
`tools/lift/drop_unused_reads.py` then removes the reads only the
dropped compares used. This converted about 400 ports across the other
modules (story, map, the tails, UI, panels, screens and more). The
ports whose callers read flags (about 390) need their exit flags kept,
which a line-by-line tool can't place safely: they are for the hand
rewrite, module by module.

**Then each operation alone (2026-11-19).** `tools/lift/dead_flag_ops.py`
looks at every flag-exact operation of every port on its own, including
the ports whose callers read flags: from the operation on, along each
path (into both arms of an `if` and past it), it keeps the set of flags
the operation wrote until another operation writes them again (`cmp`,
`test`, `add`, `sub`, the logic ones and `neg` all six; `inc` / `dec`
all but CF; `set_flag` one; a call to a routine that passes none of the
flags it was entered with to its RET) or something sees one: a
`c.flag`, `adc` / `sbb` / `rcl` / `rcr`, an INT or far call, a call or
jump to a routine that reads flags on entry, a stop where the original
reads them (`flags_used.py --at`), the port's `ret` when its callers
read one of them (`flags_read.rs`), a tail through to a routine that
passes them on, or anything it doesn't follow (a helper handed the
context, `c.m`, a loop, a `match`, a block used as a value, an explicit
bail). Operations whose flags nothing sees are removed (`c.cmp(..);`,
`c.or(W, ax, ax);`) or become `pure::`. The first run took 163 of them
in 74 ports.

With `--explicit` it also lists the operations whose flags only a
return seen as CF or ZF reads (or a `c.flag` of those), and with
`--apply` writes them as what the callers get: `c.cmp(W, r, need);`
becomes `c.set_flag(ZF, r == need); c.set_flag(CF, r < need);` (only the
flags read), `c.or(W, di, di);` becomes `c.set_flag(ZF, di == 0);`.
22 ports were rewritten that way by hand first (`point_in_rect`:
`c.set_flag(CF, passed == 3 && bx < r[3])`, `in_view`, `on_globe`, the
dialogue clicks, the HNM checks, ...), then 41 operations by the tool.

**Branch counts in one stretch (2026-11-20).** Where both arms of an
`if` start with a stretch from the same address, `tools/lift/hoist_runs.py`
makes them one before the `if`, its count the branch's:
`c.run(0xab23, if voc == loaded { 4 } else { 3 })?;`. An arm left empty
goes. A condition reading the flags is read once before the stretch
(`let cf = c.flag(CF);`): with interrupts in place the stretch can change
what the `if` would read after it; other conditions reading the machine
are left. 73 `if`s in 24 modules. The pattern of a stretch, then an `if`
whose arm starts with another stretch, is rarer than estimated (33
sites, most with the condition read after the first stretch): left.

**Results as named `bool`s (2026-11-20).** A routine that answers a
question answers it in CF or ZF, and the generated code and the shadow
check keep reading it there, so the ports keep their table signature.
What changes is how the answer reads: each such routine's module gives a
named call next to its port that returns the answer as a `bool`
(`sound::pcm_enabled(c, ret)`, `cursor::inside_rect`, `frame::user_input`,
`map::outside_view`, ...; `Ctx::call_cf` / `call_zf` underneath), and the
port itself answers with `c.ret_cf(x)` / `c.ret_zf(x)` where it set the
flag just before its `ret`. At the callers

    c.call(code::CHECK_PCM_ENABLED, 0xab1d)?;
    if c.flag(ZF) {

becomes `if !sound::pcm_enabled(&mut c, 0xab1d)? {`, and a local named
after the flag (`let cf = ..`) takes the answer's name.
`tools/lift/name_results.py` holds the table (routine, flag, polarity,
name, meaning) and rewrites a call site only where the flag is read
before anything can change it; Rust's scoping keeps the `bool` to the
code the call dominates. The first pass: 58 routines in 21 modules, 187
call sites; the second 11 more (`condition_holds`, `troop_merged`,
`sietch_to_call`, ...), 16 sites. A routine whose callers read CF and ZF
as one three-way answer gets an enum: `dos::next_cmd_char` gives
`CmdChar::{End, Space, Other}` for `parse_cmd_is_end_of_arg`. A call at
the end of a loop whose answer the loop's start reads becomes a `let mut`
updated there (`scenes.rs`: `interrupted = gfx::frame_interrupted(..)`),
and a `call; while flag { run; call }` loop becomes
`while sound::pcm_done(&mut c, ret)? { c.run(..)?; }`. The third pass:
7 more (the EMS calls' `ems_failed`, `followed_place`, the
`troop_bit_10_set_by_*` ones, ...), the call sites with a computed return
address (`at(6)` in the logo videos), and the loops by hand (21 sites in
all). `location_kind_check`'s answer is named `location_skipped`: CF set
means the location loops skip it. The note on `ems_result` had CF
backwards: `cmp ah, 80h; cmc` sets it when the EMS call failed.
Left as they are: `res_locate_in_lookup_table` and
`hnm_decode_frame_if_read` (CF and ZF read in different combinations),
the command line's path and number states (the flags carried from one
state to the next), and the routines whose flag has no clear meaning yet
(the memory calls, `say_numbered`, `talk_as`, `text_box_for`,
`load_voc_and_lipsync_data`, `read_audio_file`, `move_troop_to`).

**Results as named values (2026-11-20).** The same for the registers a
routine hands back: its module gives a named call returning them as
values (`cursor::current_ui_list` the BP list, `troops::troop_record`
troop AL's record as a `Troop`, `records::map_position` the pair (DX,
BX), `math::random_word`, `time::game_day`, ...), the registers left set
on the machine as before. At the callers

    c.call(entry::NEAREST_SHOWN_LOCATION, 0x5cbc)?;
    let ax = c.reg(AX);
    let di = c.reg(DI);

becomes `let (nearest, distance) = nearest_shown(&mut c, 0x5cbc)?;`, and
the locals named after a register (`ax`, `di`) take the result's names
for the rest of their block; a read bound to a local with a name of its
own (`let other = Troop(c.reg(SI))`) gives the result that name.
`tools/lift/name_regs.py` holds the table (routine, registers, local
names, types, meaning) and rewrites a call site only where the register
is read before anything can change it: a write of it, another call, a
helper handed the context, a loop, or a stretch run in place (`c.run`)
whose instructions, on any path of its length in the generated code's
listing, name the register or write it implicitly (`mul`, `lodsb`,
`loop`, ...; `mov bp, ax` reads AX alone). The first pass: 22 routines,
74 call sites; the second 13 more (`troops::troop_sides`, `linked_slot`,
`time::sky_palette`, `video::draw_position`, ...), 24 sites with those
the first pass's routines gained once a stretch's sources stopped counting
as writes. The third: 17 more (the step vectors `troop_step_delta` and
`step_for_direction`, `globe::screen_point`, `orni_position`,
`rect_hotspot_point`, `latitude_row`, `cursor_image`, `decimal_parts`,
...), 20 sites. A read inside a closure is not the call's result (the
closure runs when called, `format_interpolated_string`'s `shift` after DX
has moved on): the scan stops at one, except the `c.update_x(|t| ..)`
ones, which run on the spot.

**Inputs as arguments (2026-11-21).** And for the registers a routine is
handed: its named call (the results' one, or a new one returning `()`)
takes them as arguments and sets them itself right before the call, so

    c.set_reg(AX, 7);
    c.set_reg(DX, 0x13);
    c.set_reg(BX, 0x4a);
    c.call(code::DRAW_SPRITE_CLOBBERING_BX_DX, 0x0879)?;

becomes `draw::draw_sprite_clobbering(&mut c, 7, 0x13, 0x4a, 0x0879)?;`,
and `troops::run_for_each_troop(&mut c, 0x6155, 0x6108)` names the BP
routine handed to the troop loop. `tools/lift/name_args.py` holds the
table (routine, registers, argument names, types) and takes each value
from the run of `set_reg` lines right before the call: a plain name or
number goes in as the argument, anything more is bound where it was set
(`let rect = ...;`), so it is worked out at the same point. A fold is left
out where a later `set_reg` of the run reads the register or the site sets
it at another width. A plain `c.call` is named only where the site sets
all the inputs this way; a named call from the results passes takes them
everywhere, a value the site did not set read from the register right
before (`let item = c.reg8(r8::CL);`, 5 such). Setting a register to the
value it holds changes nothing, so the machine sees the same as before.
The first pass: 57 routines (troop loops, drawing, text, transitions,
waits, frame tasks, resources), 345 call sites. The second: 27 more
(`files::load_driver`, `dialogue::speak_as`, `story::tell_about_troop`,
`mouse::hide_mouse_at`, the rect copies, ...), 58 sites. Inputs set further up
(most of SI the troop, DI the location: set before a `c.run`)
stay registers: a `set_reg` before a `c.run` has to stay
there, as a bail at the `run` resumes the original with it set. The
routines handed as arguments (BP's for the troop loops, the frame tasks,
the transitions' drawing) are then named like the calls
(`run_for_each_troop(&mut c, entry::ADD_TROOP_TO_BALANCE, ..)`;
`name_calls.py`), 66 of 86: the rest have no port or label.

**Record fields named (2026-11-22).** The fields' meanings, read off the
ports that set and test them, go into `game.rs`:
- **Location byte 0Ah:** it becomes `flags`, its bits `location_flag::`
  `HARKONNEN` (2), `RAIDED` (8), `PROSPECTED` (40h), `UNDISCOVERED` (80h),
  `VISITED` (10h), `COUNTING` (20h), `STARTED` (1) and `BIT_4` (its use is
  not clear yet).
- **Location byte 0Bh:** the radius of the location's map circle
  (`radius`). The same byte is read as the phase it can be found from
  while it is undiscovered (`found_from`), and as the day a raid ends
  while it is raided (`raid_ends`).
- **Location byte 1Bh:** the count the map caption shows (`count`).
- **Troop byte 10h, bit 80h:** a Harkonnen troop (`Troop::is_harkonnen`).
  The `apart` locals become `harkonnen`.

52 raw reads go through the views and 56 masks use the names. A name
that was wrong is fixed where the ports disagreed: in `troop_arrived_at`
the local `secret` was the Harkonnen bit, not secret.

**Equipment, not skill needs (2026-11-23).** A location's bytes 14h..1Ah
were named its "skill needs". `buy_from_smuggler_on_credit` shows what
they are: buying item `i` from a smuggler adds one to the location's
byte 14h + `i`. So they count the location's equipment, one byte per
kind, the smuggler's five kinds first. A troop's byte 19h is the
equipment it holds, bit 7 - k for kind k. A moving troop's word 0Eh low
byte + E8h is an item phrase. The place panel draws the seven counts as
columns of sprites. The names follow:
- `Location::equipment`
- `Troop::equipment`
- `spare_equipment` (was `skill_needs`): the location's equipment less
  what its troops hold
- `add_troop_equipment` / `remove_troop_equipment` (were
  `count_location_bits` / `lower_by_bits`)
- `spread_troop_equipment` / `pack_troop_equipment` (were
  `spread_location_bits` / `pack_location_bits`: their SI is a troop)
- `equipment_bars`
- `nearest_location_with_spare`
- `troop_take_equipment`
- the `TOPIC_*_EQUIPMENT` condition variables
- the equipment panel (was the skills panel)

Which kind is which beyond the smugglers' order is still open. One
example: kind 1 is kept back at the home location, and a room shows its
figures while kind 1 is spare.

The views gained `SceneSpawner` (the scene's counters at 4856h) and
`smugglers::SmugglerAt` (with `smuggler_flag::MET`, `TALK_ENDED`).

The shape of a rewritten port: read what it needs through the views,
work out the result and the instruction count of its path in plain Rust
(no flag helpers where no caller reads the flags), `c.run(start, cost)`
once (it bails before anything is written if an interrupt falls inside),
then write the results. Where the original calls another routine, the
port still stops there (`c.call`), as that is where an interrupt or the
callee's own bail can come. Registers the original leaves are still set
(callers read them); `c.save` / `c.restore` keep its pushes and pops,
which leave their words in the stack's memory.

Things that bit:

- **Flags on entry.** A port that drops flags must still set those the
  routine it calls or jumps to reads on entry: `flags_used.py --in` lists
  them (33 routines read any; CF for the troop callbacks, given by the
  loops).
- **Where a port stops.** A port stops (bails) at the start of any
  `run` when an interrupt is due there, and the interpreter goes on from
  that address with the port's state. Two things then see its flags. The
  interrupt pushes them below SP: that word is in the dead stack, which
  the shadow compare and the state hash leave out (`pc::rec::dead_stack`:
  SS:[39C0h, SP) while SP is in the game's stack, 39C0h..3CBCh). And the
  original's code from there might read them: `flags_used.py --at ADDR..`
  lists what each such address reads; in the troops every such point that
  reads any comes right after a call, where the flags are the callee's.
  `tools/lift/check_stops.py` lists the `run` addresses that are not a
  call's return and from which the original reads flags: there the
  port's flags must stay exact (`transfer_sd_block` stops before an `adc`
  that reads the CF of its `shr`; `text_box_for` before a `je` after
  `dec cx`). One more reader at the start-up: until the game installs
  its own timer handler (`install_interrupt_handlers`), a tick goes to
  the BIOS's INT 08h service, which the shadow check compares with the
  flags it is given; so every stop of the code run before that keeps
  its flags exact (`initialize_system` up to E632h, `open_dune_dat`,
  the start of `get_res_index_by_name`). After that the game's own handler
  still chains to the BIOS's every tenth tick or so, with its flags: a
  `dec` before the chain keeps CF, which then comes from the handler's
  `cmp` of the clock's hold (or the frame tasks' return).
- **A shift by CL keeps the flags when CL is 0.** The flags a later
  reader sees may then be those of an earlier instruction: keep that
  one too (`move_cursor_by`: INT 33h after two `shl` by counts that can
  be 0, back to the `test`).
- **Flags at the exits.** A routine whose callers read flags (mask not 0)
  returns them exact: the readable port does the original's last
  flag-setting instruction of that path with the flag helper (one line,
  commented). The masks grew when `flags_used.py` learned that a jump
  into the middle of another routine (`troop_set_out` into `troop_move`
  at 8313h) makes that routine's RETs return to the jumper's callers.
- **Flags passed through.** Some routines return the flags they were
  entered with (`remove_frame_task` with no tasks, through `jcxz`; the
  front-buffer and font switches): a port that jumps to one, or returns
  right after calling it, must enter it with the flags its own callers
  read. `flags_used.py --in` lists, per routine, the flags it reads on
  entry and those that can reach its RET unwritten.
- **Writes after the `run`.** Nothing may change before `c.run` (or
  `c.call`): a bail resumes the original at that address with the state
  as it is.
- **`rep` counts per iteration.** The emulator counts each iteration of a
  `rep` string instruction as an instruction. A port that does the copy
  itself adds them to its `run` (`spare_equipment`: 8 + 7). `c.rep` counts
  them itself, but the `run` before it doesn't cover them, so an
  interrupt due inside the iterations would be taken after the port's
  stretch, a few instructions late. `c.rep_counted` is the `rep` whose
  iterations the `run` before it counted (`c.run(at, n + CX)`): every
  `rep` site uses it (the count worked out before the `run`: a constant,
  the register, a word on the stack, the copy's size).
- **Stretches through an interrupt.** When the replay runs a stretch
  through an interrupt, it checks the stretch by interpreting it without
  the interrupt and comparing with the port's state. Its result flags no
  longer count there (`rec_settle`): the port goes on from the original's
  state, and flags something reads would differ in the many calls without
  an interrupt. (`estimate_field_spice` showed this: the original's `cmp`
  before its next `call` left flags the readable port doesn't set.)
- **Memory the original reads twice.** Read it again where the original
  does: `link_troop` marks slots in a table on the stack, and in a
  harness state a mark landed on the troop's own word 10h, which the
  original tests afterwards.
- The shadow replay runs on to the original's instruction count: a port
  that counts too few shows as a difference in whatever the caller does
  next (here AX set by the caller), not as a count.

Open: in a harness run checking every routine (200 calls each),
`globe_fill_blue_background` (B84Ah) left SP 2 lower than the original
in 1 call of 52 (around its `c.interp` of the driver's fill). Not looked
into yet. `hnm_render_timer_callback` differed in 8 of 204, all with the
code segment written (a harness artifact).

- **The suite's hash and dropped flags.** The suite's state hash leaves
  out the arithmetic flags (CF, PF, AF, ZF, SF, OF): a port that drops
  flags nobody reads leaves them different from the original's, and a
  hash taken right after one (at the 10-second mark) showed a difference
  in the CPU part only, gone in the next state (`flight_step`, once in
  two of the seven games). A flag that is read and wrong still shows in
  the memory soon after.
  Likewise the arithmetic flags of the FLAGS word an INT left on the stack
  when the hash is taken inside a service's stub (CS F000h): before an INT
  those are the port's, inexact where no one reads them (the INT 33h stub
  at the 20-second mark in five of the seven games).
- **INT and far calls.** No BIOS/DOS service reads the result flags
  (CF..OF; `Machine::service` only sets some), so the shadow check
  compares a service's registers but not those flags, and a port need
  not keep them exact before an INT. The flags the service leaves as it
  found them pass through: the replay keeps the port's values there (in
  the CPU and in the FLAGS on the stack the service patched for its
  IRET), so a reader after the INT still checks the port's own. The
  drivers' entries read none either: `tools/lift/driver_flags.py` walks
  each slot of the three lifted drivers (every path, into near calls,
  `pushf` ... `popf` passing the flags through, anything it can't follow
  reading what is still unwritten) and finds no flag read on entry in any
  of the 61. So a far call through the game's driver tables (38B5h,
  396Dh, 3989h) passes the flags through like an INT. Other far calls
  (CS:[CC92h], [39B7h], CS:[EE8Ch]) still count as reading them.
- **The harness's stack.** The harness calls routines with a random SP,
  sometimes outside the game's stack; there the flags an interrupt pushes
  where a port stops are not in the dead stack the check leaves out, and
  show as a memory difference of one word (`swap_byte_arrays`, 1 call in
  54). Not a difference in play, where SP is always in the stack.

To check a batch: `REC_ONLY=<entries> REC_SAMPLES=200` with
`--rec shadow` in the saves (Day 10, 13, 23: the troops run there, not in
the first ten minutes of a new game) and with `--call-each 4`, then
`suite.sh check`.

### Interrupts in place (`REC_INPLACE`, the start of step 4)

Real control flow needs ports that don't give up halfway: a port that
bails at an interrupt leaves the rest of its routine to the generated
code, so every caller must keep the 8086 state that code resumes from.
With `REC_INPLACE=1` (under `--rec on`; the shadow check is unchanged)
an interrupt due inside a hand port's stretch is taken in place
(`Machine::rec_run`, `events_here`): the count goes to the instruction
where the run loop would take it, the devices are updated, the handler
runs nested (`run_until` until its IRET comes back, `RunExit::Nested`)
and the port goes on. The same before an INT or far call a port leaves to
the interpreter (`Machine::rec_at`). The run loop notes the count it last
checked (`checked_at`), so a stretch's first instruction is not checked
twice. Still bails: STI's hold, the run's deadline inside the stretch,
stretches with port I/O (`check` + `count`), and the ports listed in
`hand/ticks.rs`.

This is exact only where three things hold, each found by the suite:

- **The handler and the stretch share no memory.** The port reads what
  the stretch needs before its `run` and writes after it; the original
  reads and writes at the instructions themselves. `REC_INPLACE_DIAG=1`
  logs, per port, the stretches where the port read what an interrupt in
  place wrote, or wrote what it read (memory compared around the
  handler, the bus's read and write logs; lines `inplace ENTRY:` in the
  runner's output). The ports that share such memory (the clock's
  countdown [46DBh], the ticks [0CE7Ah], the video frame's [0DBB5h] and
  [0DBD0h], the sound states [3817h]/[381Fh], CS:[0E8D4h]): mostly loops
  waiting for the timer and the frame tasks the handler runs. Each
  instruction of theirs that reads or writes such memory is a stretch of
  its own, read or written right after that `run` (`pcm_test_audio_done`,
  `rand`, `wait_a_bit`, `lip_sync_frame_task`, `process_frame_tasks`,
  the keys' states in `get_mouse_pos_etc`, [0DBB5h] in
  `hnm_do_frame`, ...): the events due at the instruction come first, as
  in the original, and no later one before it. Reading before the `run`
  is wrong when the interrupt falls at the instruction itself, reading
  after a longer `run` when it falls after it. Only the start-up's PIT
  measurement is still listed in `hand/ticks.rs` (its stretches bail).
  `REC_INPLACE_ALL=1` ignores the list and, with `REC_INPLACE_DIAG=1`,
  prints each conflict by stretch and address (`inplace where ENTRY:
  KIND@STRETCH:ADDRESS`; `rb`/`ra`/`wa` read before, read after, wrote
  after; `r1` a read right after a one-instruction stretch, so most
  likely that one's own; a callee's reads are not charged to its
  caller). Reads of the struct views (`c.clock()`, `c.sound_state()`)
  show the handler's words they span, which the port may not use.
- **The registers are the original's at every boundary.** An interrupt
  in place at a stretch's start (or a bail there) sees the CPU as the
  port left it: each register an earlier instruction set must be set
  before the next `run` (in `rand` the `inc`'s AX before the stretch of
  the seed's `mov`), the flags too (they go into the frame). The shadow
  check, comparing whole calls, does not see this; the suite with
  `REC_INPLACE` does.
- **The frame goes where the original pushes it.** The game reads
  uninitialised locals, and those can be an earlier interrupt's frame
  in the dead stack (day 23: `nearest_shown_location`). So the CPU at
  the interrupt's instruction is worked out by stepping the stretch on a
  scratch CPU from its start (`Machine::state_at`, an overlay bus: the
  memory read as it is, writes kept aside, no I/O; with the interpreter
  built in), and the handler runs from there: its SP, IP and flags.
- **The words the stretch popped before the interrupt.** There the
  frame goes over them, but the port pops them after its stretch: they
  are kept for its pops, and what the handler left over them is put back
  at the port's next boundary wherever it is below SP by then
  (`stack_fixup`, `Machine::rec_stack_fixup`). With two interrupts in
  one stretch (a timer tick and the keyboard's at the same instruction:
  `redraw_mouse`'s pops), the first one's leftovers are put back while
  the second runs and the port's words kept again.
- **The handler is back by the run's deadline.** The nested run stops
  there (`run_until(deadline)`); a handler not back by then leaves the
  machine as the original is there (the stretch's writes before the
  interrupt made, from the scratch stepping) and the port bails.

Tools: `REC_INPLACE_MAX=N` (no more interrupts in place after N) to
bisect a run to the interrupt that makes it differ;
`REC_INPLACE_TRACE=1` lists each one (where, and its place in the
stretch). With `REC_INPLACE=1` all seven suite games are equal (about
55000 interrupts in place in each). Two ports (`4f0c`, `f3d3`) still show
one read each of 0:003Ch (an interrupt vector) in the diagnostics, with
no effect.

Most bails were not interrupts. Each game had about 190000 bails in some
550000 calls into Rust. Since then:

- Paths the ports left to the generated code are ported: the keys
  moving the cursor (`get_mouse_pos_etc` from DFB7h, `cursor.rs`
  `keyboard_move`: the glide and the jump to the nearest hotspot, with
  the four diagonal scorers E1A2h, E1B9h, E1C3h, E1CBh), the end of a
  video's reading (`hnm_prefetch` at CB61h, `video_end`; the next
  video's set-up, bit 0 of [0DBFEh], still bails), the timer handler's
  chain to the BIOS's (EFD5h: a far jump to the target the program wrote
  at EFDDh), and two routines that had no port (`loc_0c835`, the lowest
  of a list of records; `map_func`, B58Bh).
- With `REC_INPLACE`, `rec_interp` (an INT or far call a port leaves to
  the interpreter) no longer gives up when the service shows the game
  idle (the mouse poll): the run loop's sleep is done in place (the time
  to the next device event passes, `sleep_in_place`), its events taken;
  between the instructions it interprets too (`events_in_place`), and
  when it hands back to the port (`events_after_interp`: an interrupt
  raised while the service had interrupts off comes once its IRET turned
  them on, before the port reads anything for its next stretch). The
  main loop then stays in Rust instead of going on in the generated code
  after every mouse poll.

- **Generated code too.** At a block's start (`rec_tick_at(len, ip)`,
  which the lifter emits with the block's address) the events due at
  that very instruction are taken in place: the generated code keeps the
  CPU and the memory exactly as the original's at its block boundaries.
  It keeps IP in a local, so `rec_tick_at` sets `cpu.ip` to the block
  first (else the frame pushed holds a stale IP, which the dead stack
  keeps: start21 and day 13 differed). An event due later inside the
  block, STI's hold or the deadline still bail. A handler not back by
  the deadline leaves the CPU in it: kept aside (`bail_cpu`) and put
  back where the bail is caught (the generated code's bail sets IP to
  its block). With no port's stretch open, what an earlier interrupt
  left over a stretch's popped words (`stack_fixup`) is put back below
  SP first (a port that bailed after its stretch had not).

- **The host's inputs in place.** The runner no longer stops the run
  at each key and mouse event: it schedules them in the machine
  (`Machine::schedule_input`, `HostInput`), which applies them before
  the first instruction at or after their time, as a stop there would
  (before the devices' update; while asleep, at their time, and the
  sleep goes on, as a deadline split it). `next_event` is the earlier
  of the devices' next event (`dev_next`, what HLT and the idle skip
  sleep to) and the next input, so stretches and generated blocks stop
  there and take them in place. The plain emulation is unchanged by it
  (the suite's reference hashes, recorded with the stops, are equal).
  The run still stops for the screenshots and state hashes (every 10 s),
  the load and save events and the end. `HOST_DEADLINES=1`: stops at
  every event (as before).

- **Generated code hands back to the hand ports.** After a bail the
  run loop goes on in the generated code, and a loop in it (the main
  loop's `jmp` back to D820h) stays there: the hand port that resumes
  the loop's head (`RESUMES`, `main_loop_top`) was not picked again
  until the generated code bailed itself. Now seg000's generated code
  entered from the run loop (not one a port called: `top_generated`,
  cleared in `rec_call`) hands back at a later block a hand port resumes
  (`Rec::with_hand_resumes`, `rec_tick_at`): it returns with the state
  at that block, exact, and the run loop runs the port (counted as
  `handed back`, not a bail). (`Rec::generated` holds the hand resumes
  too: `lifted` and the hand-off look at `hand_resume`.)
- **No `check` + `count` where the path is known.** A stretch counted
  as it goes (`c.check(at, max)` then `c.count(n)`) still bails at any
  interrupt inside it: work the path out first, then one `c.run(at, n)`
  (`get_mouse_cursor_image_addr`'s DC8Fh: `image_near` gives the count,
  the image and AX).

- **Callbacks without an entry.** A port calling an address that is
  no routine's entry but a block leader (a callback called through a
  register: `loc_0316e`, `loc_08751`, `loc_06e82`, `loc_0a219`, ...)
  bailed in `rec_call`; it now runs the code from that leader to its
  `ret` (the generated resume, as the run loop would after the bail;
  `Ctx::jump` already did). `rec: calls to block leaders without an
  entry` lists those still run that way (00B0h and 0309h at the
  start). Ported: 1803h (`head_down_from_picture`), 316Eh
  (`place_troop_marker`), 6E82h, 6EA8h, 8751h, A219h, A235h, and the
  last three: 7BEDh (`text_box_click`, the text box's click handler set
  at 8FDAh), 81ECh (`map_click_pick`) and 824Dh (`marks_then_click`),
  map click handlers given to `push_screen` (D323h) in BX. Their masks
  were first added to `flags_read.rs` by hand from `flags_used.py
  --why`. A full `--rust` then also made
  DAAFh and DAE3h unknown: `owner()` gave an address to the nearest
  entry before it, and the new ports at E1A2h-E1CBh (reached only
  through the table at DFA7h) stood before the mouse routine's code at
  E1D1h-E240h (its jump at DFBEh), whose tail jump to DAAFh then counted
  as theirs. `owner()` now takes the nearest entry whose code reaches
  the address (looking back 40 entries), else the nearest. With it the
  table changes only where it should: C835h gets S (`c6ad` reads it at
  C76Ah), and 7E3Dh loses a CF that a cycle with 7E1Eh kept alive (its
  callers and jumpers read none). Explicit bails at unported tails
  (`place_panel_back` with the cursor low, `sub_5c76`'s jumps) are
  ported. With the masks known, `drop_flags.py` converted 20 more ports
  (the callbacks, which had been written flag-exact, and the ones that
  call or jump to them: the troops' jobs 1, 4, 8, 9, 10 and the harvest,
  `rand`, `cursor_glide`, `load_save_cl`, ...). `drop_flags.py` now keeps
  each file's line endings (it had written CRLF files as LF).

With `REC_INPLACE` a game now has about 60000 interrupts taken in place
in 300 s (2800-4400 of them in generated code); bails: 26-31 in hand
ports, 9-15 in generated code, 0-204 in the drivers' lifted code: the
start-up (`start`'s STI, the PIT measurement, the HSQ decompression of
the loading) and single ones at the run's remaining stops (shots,
load/save) (before the callbacks: 39-76 in hand ports, mostly
`main_loop_top`'s from a callee's bail; before the hand-off:
230-355 in generated code, the hand resume's bails counted there too;
before the inputs in
place: 50-100, about 1450 and 1300-2300; before generated code took
interrupts in place: 3000-5500 generated, 6000-7000 drivers).
`REC_TRACE_BAIL=ADDR` (or `all`) prints each bail at ADDR with the entry it came
from; `REC_TRACE_SKIP=1` each place the run loop leaves one instruction
to the interpreter. The hand ports' stretches that
still give up are listed with their reason (`rec: hand stretch bails`):
now nearly all the run's deadline. The runner prints
them by place (`rec: bails in hand ports ...`), where the generated
code was entered from the run loop (`rec generated code entered at`,
runs/bails: after a bail the generated code goes on with the routine
and its callers) and `rec_interp`'s bails by their place. What is left:
the runner's remaining stops (shots every 10 s, load/save, the end),
the start-up's PIT measurement (`ticks.rs`), and blocks with an event
due after their first instruction (the graphics driver's retrace wait,
334b:2555-255Dh).

## Stage B: native subsystems (whole-run checks)

Once a subsystem's routines are readable and exact, its state can move
out of the 8086 memory into Rust structs, kept in step with the memory at
the subsystem's boundary. Candidates, smallest boundary first:

- the game clock and the time of day (a few words: [2], [46DBh], the
  timer): done, with a mirror (below);
- troops and their jobs (the troop table, the callbacks), and the
  locations: done, with a mirror (below);
- the dialogue state machine: its text box's layout, the text being
  played and the conversation (47A2h-47C5h) done (below); the rest of
  the 4770h block named, and the story sequence, the phrase and the
  sentence being said are tables of one too (below);
- the map's projection and drawing (the HD renderer already models it):
  its view (46E3h-46EEh) and its selection (46EFh-46FDh) done (below);
- the story state (DS:0-FFh, the condition scripts' variables): named
  and six tables of one, done (below).

The shadow check no longer applies inside such a subsystem. Two checks
replace it:

- **`tools/lift/suite.sh check`**: the save suite. Seven games (from the
  start in English and German, and from the Day 1, 10, 13 and 23 saves)
  are compared with a recorded reference: the whole memory every 10 s,
  and every screenshot. Until a subsystem stops keeping the 8086 memory
  in step, the memory must stay identical.
- **Save files as state**: load a save, play scripted input, write a
  save; the written save (the game's own serialisation of its state) must
  match the reference byte for byte. This is the check that still works
  once the state lives in Rust structs. The runner's event `T:save:N`
  makes the game write `DUNE37SN.SAV` at the next main-loop top
  (`create_save_cl`, B389h, as the mirror menu does), and `suite.sh`
  has each of its seven games save 5 s before the end and compares the
  save's bytes with the reference's (all equal with `--rec on`).

### The clock (first subsystem, in Rust with a mirror)

`hand/clock.rs`: the game clock is a `Clock` kept with the machine
(`Machine::native`, a slot for the recompiled code's own state): the
timer's ticks (CE7Ah, CE7Ch), the hold (CEEAh), the stop count (2788h),
the countdown and its period (46DBh, 146Eh), the steps pending (46DDh)
and the game time ([2]). Its logic is its methods: the timer
interrupt's `tick`, `stop` / `release` / `start`, the step that
`run_clock_ticks` runs (`restart_countdown`, `advance`), the day and the
time of day. Every port that counts, stops or reads the clock goes
through it (`c.clock()`, `c.update_clock(..)`, `c.game_time()`,
`c.timer()`); no port touches those words directly.

The memory is a mirror: each change is written through (the suite
compares the memory, and the game's save routine copies those words),
and each access first compares the struct with it. A difference means
code outside the clock wrote them, and the struct takes the memory's
values: a sync-in. This is where the clock and the rest are kept in
step, and why it can't simply own the words yet: any port can give up
partway to the interpreter (at a run deadline, an interrupt due), and
then the original's code goes on writing the memory itself; so do a
loaded save and the shadow check putting the original's memory back.
The runner prints the count (`clock: N sync-ins`, also in each
`suite.sh check` line); `CLOCK_TRACE=1` prints each with the fields that
differed.

The planned boundaries are told to the clock and not counted: a save
loaded (`loc_0b3b0`, now a port, hands the clock the loaded state after
`restore_from_save_memory`), and the runner's own stepping in the
interpreter (to a breakpoint for its events, a rewind:
`clock::outside`). The clock's writers resume in Rust where a call of
theirs gave up partway (`RESUMES`: `run_clock_ticks` after each call,
the timer's tick at EF7Ah, the load after its restore), so the
interpreter or the generated code no longer finishes them. Left: a
device event (the sound) inside the few instructions of the timer's
tick, where the stretch must stop at that instruction and the
interpreter does the tick (about once in 300 s): the memory is then the
clock with one tick more, as `Clock::tick` predicts, and the clock takes
it as such (counted apart, not a sync-in). Any other write fails the
suite: `suite.sh check` wants `clock: 0 sync-ins` in every game.

To drop the mirror later, nothing else may write those words: the
save's image is built from the memory (`create_save_in_memory`), so it
would need the clock's values, and the tick would need to finish in
Rust across such a stop.

#### Who else touches the clock's words (`CLOCK_WATCH`, 2026-11-24)

`CLOCK_WATCH=1` (the runner) watches the clock's words on the bus and
counts each access the clock itself doesn't make (`Quiet` marks its
own), by who made it: an instruction the interpreter ran (CS:IP), a
hand port (its entry), or a block of generated code, seg000's or a
driver's (`Hardware::watch`, `watch_who`; `clock watch:` lines at the
end). In 300 s from the day23 save with `--rec on` and `REC_INPLACE`:

- The ticks ([0CE7Ah]) are read about 40 million times, nearly all by
  the graphics driver's lifted code (334Bh: 2ACAh, 2545h, 2AFAh, ...).
  The game gives the driver the ticks' address in BP (`gfx.rs`,
  `panels.rs`, `screen.rs`) and the driver polls it for its timing. Also
  the fade's wait (D2A9h, in the generated code a bail leaves it to) and
  `wait_a_bit`'s (E393h). So the ticks must stay in the memory while
  the driver is the original's.
- Hand ports read the clock's words by computed address: through null
  pointers, as the original does (`get_res_index_by_name` reads [SI+2]
  with SI 0, `place_octant` [DI+2] with DI 0: the game time, [2], as
  junk), and the save image's copy (`create_save_in_memory`). These
  reads are exact as ported, so the memory must hold the clock's values
  for them too.
- Two hand ports read them by name and now go through the clock:
  `clock_step` (the ticks, `c.timer()`) and the condition scripts'
  variables (`read_condit_operand_into_ax`, `clock::story_byte`: the
  game time is variable [2]).
- Written outside the clock: only at the start (`initialize_system`,
  `start`, `play_intro`), by the load (`restore_from_save_memory`, told
  to the clock) and the interpreter's tick (4 times, a device event
  inside the tick's stretch, as the clock predicts).

So the clock can't stop writing its words: the memory is where the
original's code (the driver, the computed reads, the save) finds them,
and that code is exact. What can go is the other direction, the clock
reading the memory back (`Clock::get`'s compare): the writers outside
it are the start-up, the load and the interpreter's tick.

### The save image from the Rust state (2026-11-24)

`create_save_in_memory` (B427h) builds the image the save file is made
from: the map's cells packed, A2h bytes from CS:AAh, 11F8h from
DS:AA76h, and the story's part, 1261h bytes from DS:0. That last block
now comes from the Rust state (`hand/save_image.rs`, `story_part`):
the clock's words ([2]) and the cached records of every table there
(the locations, the troops, the characters, the smugglers, the player,
the story state's tables, the travel), laid over the memory for the
bytes no subsystem holds (0-1, 8A8h, FBBh-FD7h, 113Eh-11C0h,
11CEh-1260h: 311 of 4705). The runner prints `save image: N built, M
bytes of DS:0-1260h from the Rust state in the last, D differing from
the memory`; with a save loaded M is 4394 (all the tables' bytes) and D
0 in every suite game; `SAVE_TRACE=1` prints the bytes that differ.

For that the Rust state had to last. Before, every record was dropped
at each of the runner's stops (`native::outside`, the load and save
events, the rewinds), so a save made at a stop had only the clock's 2
bytes from Rust. Now:

- a save loaded fills every record from the loaded memory
  (`record_table::loaded`, from `after_restore`), as the clock was;
- at the runner's stops each kept record is checked against the memory
  and one that changed takes the memory's bytes, counted
  (`record_table::outside`, `at_stops`; the tables' lines say `N changed
  at the runner's stops`: only the sound's and the voice buffers' state,
  written by the interpreter's stepping to the stop);
- where the memory is put back to an earlier state (the shadow check's
  entry and the original's result, the harness's restores, a rewind),
  the Rust state is taken from it whole (`Machine::native_restored`, set
  by the runner to `native::restored`): the memory is its mirror at those
  points. Without it the harness's calls of `create_save_in_memory` built
  the image from records of a later state (run `c`, 6 of 7 calls).

Two more tables of one cover part of the gaps (2026-11-24): the events
waiting to be told (`hand/events.rs`, `Which::Events`, 2Ah bytes at
118Fh: the flag, the count and ten entries of kind, teller and place;
`events::entry` reads one, the words in the memory past the tenth) and
the messages kept (`hand/messages.rs`, `Which::Messages`, ten words at
1179h; their count is the economy's). The ports' accesses go through
them (the plain ones by `add_table.py`, the computed `NEXT_EVENT + 4 *
i` by hand); the moves with string instructions stay in the memory and
the tables follow them. And the phrase arguments (`hand/phrase_args.rs`,
`Which::PhraseArgs`, 16 words at 11EBh: the phrase each code 80h..8Fh
stands for, by its low nibble; named slots `CAPTION`, `PLACE`,
`SMUGGLER_ITEM`, `SUBJECT`, `DETAIL`, `SKILLS`, `DIRECTION`,
`TROOP_HOME`; `c.phrase_slot(i)` / `c.set_phrase_slot(i, v)` for the
computed ones). The image now has 4488 bytes from Rust (217 left: 0-1,
8A8h, FBBh-FD7h, 113Eh-118Eh but the messages, 11BBh-11C0h, 11CEh-11EAh,
120Bh-1260h). Without `REC_INPLACE` the save's long copy stretch bails at an
interrupt and the generated code copies the memory, so only the
`REC_INPLACE` games build it from Rust.

`shadow.sh` takes `GAMES="start12 day1 ..."` to run some of its games
(each two in about 7 minutes), like `validate.sh`'s `STEPS`.

### Memory owned by Rust (the pilot: the events, 2026-11-24)

Ownership turned around: instead of the Rust state following the
memory (a cache checked against it), the bus serves a subsystem's
addresses from its Rust state. A subsystem registers its range with
the bus (`pc::hw::Owned`, `Hardware::own`): every read and write of
those addresses on the bus, by any code (the interpreter, the generated
code, the drivers' lifted code, the ports, their string instructions),
goes to it; the BIOS's and DOS's direct writes too (`Hardware::poke`).
`mem` keeps a copy, written through, for what looks at the memory
whole: snapshots, the state hashes, the shadow check's entry and
compare, the in-place interrupts' scratch stepping (`state_at`), the
services' reads (`mem_read`). Where the tools replace `mem` (a snapshot
loaded, the shadow check's swaps and the stretch checks through an
interrupt) each owner takes its bytes back from it (`Hardware::absorb`).
The bus's cost is one range compare per access (`owned_lo..owned_hi`):
the suite's games run at the same speed (day 23: about 60 MIPS).

The pilot is the events waiting (`hand/events.rs`): `EventsMemory`
holds the typed `Events` and is the owner of DS:118Fh-11B8h (registered
on first use); `c.events()` reads the struct, `c.update_events(..)`
writes the bytes that changed on the bus. The events left the generic
record tables (no cache, no compare, no sync-ins: nothing can write
them behind the struct's back). The save image's story part counts the
owned bytes as from the Rust state (4488, as before).

An owner can hold several ranges (`Owned::ranges`); the bus finds it
by a map of owners by address (`owner_map`, one array access behind the
span compare). The services' reads and `state_at`'s overlay read
through the owners too (`Hardware::peek`).

**The proof, `OWN_POISON=1`** (`--rec on` only; its default since 2026-11-25, below): `mem` holds CCh at the
owned addresses instead of a copy, never written; the snapshots and
the state hashes copy the owners' bytes in first and poison again
(`copy_owned`, `poison_owned`). Code that read an owned address other
than through its owner would read CCh. With it all seven suite games
are equal (states, saves, screens), and the memory dumps
(`STATE_DUMP`) show CCh there: the owners' bytes exist only in Rust.

**The clock owns its memory** (2026-11-24): `ClockMemory` over the
`Clock` holds its eight words ([2], 146Eh, 2788h, 46DBh, 46DDh,
0CE7Ah, 0CE7Ch, 0CEEAh). The graphics driver's polling of the ticks
(through the pointer the game gives it), the interpreter's tick when an
event falls inside the tick's stretch, a save's restore and the
original's reads through null pointers all go to it. The mirror's read
and compare (`Clock::mirror`, the sync-ins, the ticks counted outside)
and its `outside`/`loaded` work are gone: nothing can write the words
behind the clock. Day 23 with the poison: 65 MIPS.

**Every record table owns its memory** (2026-11-24): each of the 30
tables (the troops, the locations, the characters, the smugglers, the
story state's tables, the text box, the mouse, the sound, the video,
the messages, the phrase arguments, ...) is a `TableMemory` registered
with the bus, all at the first use of any. `record_table::get` and
`set` read and write it (set: the changed bytes on the bus); the cache,
its compare with the memory, `follow`'s refresh, the work at the stops
and at a load, and `lay_over` are gone. The generated code's writes
(the voice buffers' 376 a game) and the interpreter's at the stops (the
sound's) now land in the tables themselves. With `OWN_POISON` all seven
suite games are equal (70 MIPS on day 23), and the save image's story
part has 4488 bytes from the owners in every game, the new games too
(4301 before: tables not used yet were not cached). The image reads
the block on the bus (`save_image::story_part`), so it is the owners'
bytes; it counts where the memory's own copy differs (0, but CCh with
the poison).

**The graphics tools read through the owners, and `--rec on` keeps no
copy** (2026-11-25): `gfx::Mem`, the view of the memory the graphics
code decodes draw operations from (the HD compositor, the room capture
`--rooms`, the driver check `GFX_VERIFY`, the trace `--gfx-trace`, the
web host's compositor), is the raw memory with an overlay
(`gfx::Overlay`): `Hardware::view()` serves the owned bytes from their
owners. The runner's other readers go through the bus too
(`Hardware::peek`, `poke`: the phase print, the gfx buffers' report,
`--call-with`'s words, the room harness's location and room records);
the memory dumps (`STATE_DUMP`) copy the owners in first. Then nothing
needs the copy: in `--rec on` runs `mem` holds CCh at the owned
addresses (`Hardware::keep_copy(false)`; `OWN_COPY=1` keeps a copy
written through). The shadow check keeps it, its entry snapshots being
raw memory. `tools/lift/viewcheck.sh` runs day 23 with every graphics
tool on (HD ×2 with its shots, the trace, the driver check, the room
capture of the 27 rooms), copy against no copy: the trace (63602
lines), the 134 files written and the logs are identical, and the
driver check has no mismatch.

**The map's cells own their memory** (2026-11-25, `hand/map_cells.rs`):
the planet's C5FCh cells, a byte each at [DD00h]:0 (the map resource;
bits 4..5 the state the game changes and the save keeps, packed four to
a byte, the rest the drawing's), are a `MapCells` owner, registered
where [DD00h] is surely the map's (the game's start in
`initialize_resources`, a save made or restored, the map's statistics;
the zoomed globe repoints [DD00h] at the sprite sheet while it draws).
The globe's and the map's drawing read them on the bus tens of
thousands of times a frame, so the bus got two changes, kept for the
owners to come: the span compare became a table by 256-byte page
(`owned_pages`, 8 KB: none, some, or all of one owner's), and an owner
whose bytes are one array (`Owned::direct`) is read and written
directly where a page is all its (no owner map, no call). Day 23's 200
s of play: 62 MIPS before, 64 with the page table, 55 with the map
through the owner map, 64.5 with the direct pages. Each save the
harness makes checks the map's block (317Fh bytes, read on the bus)
against the cells' own packing (`MapCells::packed`): 0 differing in
the eight of validate's run c. All checks equal (the three suites, the
view check, 258947 shadow calls, validate).

**The loose variables own their memory: the whole story block is Rust
state** (2026-11-25, `hand/variables.rs`): the 217 bytes of DS:0-1260h
no table owned (`SAVE_UNOWNED=1` lists the runs of such bytes at each
save image) are 37 named variables and small tables in `VARS` (name,
offset, size): the random word, the player's place and last place, the
spice's accounts of the day, the shipment, the two people in the frieze,
the attack planned, the followed troop's note, the "nowhere" location
record reset troops point at (0FBCh), the statistics' text buffers, the
palace plan's sprite list (120Bh) and the palace's room list (1225h),
... `Variables` holds their bytes and owns them (registered with the
record tables); the ports keep `c.word(g::PLACE)`, which the bus serves
from it. The record tables' owners became direct arrays too
(`Owned::direct`). Every save image's story block is now 4705 of 4705
bytes from the Rust state. Day 23: 63.6 MIPS. All checks equal (the
three suites, the view check, 258947 shadow calls, validate).

**The dialogue table and the book own their memory: the whole save is
made from the Rust state** (2026-11-25). A save image is the map's
packed cells, then three blocks: A2h bytes at CS:00AAh, 11F8h at
DS:AA76h and the story block (DS:0-1260h, owned since the loose
variables). The two others are now owned too:
- `hand/dialogue_table.rs`: DS:AA76h is resource BDh, loaded at start-up:
  a head of 136 words (17 groups of 8 lists) pointing at the dialogue
  lists' 4-byte entries (flags, condition, phrase; FFFFh ends a list).
  The state the game changes is bit 7 of an entry's flags, set once it
  was said. `DialogueTable` (a direct array) is registered with the
  record tables; the resource's load writes into it through the bus (the
  DOS reads through `poke`). Day 23: 253 of the 988 entries said.
- `hand/book.rs`: the book, the dialogue lines kept for the player's
  journal, is a list of words in the code segment from CS:00AAh, the
  space of the start-up code (`initialize_resources`' calls at 00B0h),
  which runs once: each the entry's number and the speaker (bits 11..15),
  0 ending it; [11BDh] the next free word, [11BFh] the book's page.
  `Book` is registered only where the start-up code is surely past (a
  line noted, the Ctrl-V lines, a save made or restored), so that code is
  never read from it. Day 23: 19 lines.

Every image the harness builds now has all of its blocks from the Rust
state: the story's 4705 bytes, the dialogue table's 4600, the book's 162
and the map's 12671 (checked against the cells' packing). The runner
reports `dialogue: N of 988 entries said, 136 lists, M lines in the
book`. Day 23: 62.7 MIPS. All checks equal (the three suites, the view
check, 258947 shadow calls, validate).

**The save file written and read in Rust** (2026-11-25,
`hand/save_file.rs`): `SaveImage` is a save by block (the day, the
map's packed states, the book, the dialogue table, the story block):
made from the machine (`from_machine`, the blocks on the bus, so from
their owners), written as the file (`to_file`: the day word, the
header F7h / the last run's count / the size, the image packed as
`compress_sav` packs it), read from one (`from_file`) and laid into
the machine (`apply`, as `restore_from_save_memory`: the map's states
into bits 4..5 of the cells, the other blocks whole). The game's own
save and load still run, checked against it:
- each file the game writes (a new `pc::Machine::file_hook` on DOS's
  40h and 3Fh, set by the runner) must equal the one made from the Rust
  state at that moment, whichever code made it (the generated code in
  the suite, the ports in the shadow check);
- each save the game reads whole must pack back to itself (the load
  menu's 2-byte reads of a slot's day are not checked);
- after each restore by the port, the image applied again must change
  nothing (not checked when the image itself changed while the restore
  ran: the harness's calls from any state, with the source over the
  stack).

The runner reports `save files: W written by the game, 0 differing from
the Rust state's; R read, 0 not packing back to themselves; N restores,
0 bytes the Rust load would change after them`. In the full check: 22
files written in the suite, 27 in validate, all equal; every file read
packs back; 12 restores in the shadow games and 18 in validate's runs
a and b, all 0 (8 not checked, the source over the stack). Writing the
file natively in place of the game's routines (the instruction counts
then no longer the original's) belongs to the native subsystems that
come next.

**The first rules in Rust: the planet's day** (2026-11-25,
`hand/ecology.rs`): pure functions of the typed state (the cells of kind
10h around a place, a wind-trap's water after a day, the day's growth of
kind-10h cells into 20h by the shift-register seed), returning the
outcome and how it was found; `grow_water`, `spread_spice` and
`count_10_bytes` are now their 8086 frame (the outcome applied through
the owners, the original's instruction count charged by path, its
registers set). The runner reports `ecology: N days grown by the rules
(M cells), K wind-traps watered`. Checked: the rules' unit tests, the
three suites, the view check, the shadow check of start12/start21 and of
the three entries on day13/day23 (0 diff), then the whole full check: the
shadow check of all seven games (258947 ok, 0 diff) and validate (0 with
differences; run a alone checks 4 growths, 24 counts and 24 days'
watering). In every check run the growth found no cell of kind 10h to
turn (0 cells grown in 16 days): that path of the rule is covered by its
unit test only so far.

**The troops' new day and the time step as rules** (2026-11-25):
- `hand/troop_day.rs`: a raided location's raid over (`today - ends`
  below FEh), the location freed (the raid bit off, a sietch again, its
  byte 0Bh 5, one more sietch held), a troop restless after more than 8
  days at its job, the location's first troop reporting when exactly 3
  idle troops are elsewhere. `troop_day_update` (6E20h) is their frame.
- `hand/clock.rs` (the clock's tick, advance, day and slot were already
  its methods): whether the time moves (no voice, not stopped, the phase
  below C8h), the change of day between two times (the high nibbles of
  their low bytes), the desert's fatigue after a slot (one less, 0 below
  10h and the remarks over). `time_step` (1B0Dh) and the new slot
  (1B23h) are their frame.

Checked: the rules' unit tests, the three suites, the view check, the
shadow check of all seven games (258947 ok, 0 diff) and validate (0 with
differences: 75 calls of 6E20h, 188 of 1B0Dh, 79 of 1B23h checked
equal).

**A troop's work and the spice's accounts as rules** (2026-11-25):
- `hand/troop_work.rs`: a troop's effective motivation (20 more while
  encouraged; attacking at the player's place 30 more, at most 100;
  jobs 8 and 9 always 100; others at most 100; in the phases 64h-67h 40
  less, at least 10) and its production rate (the motivation plus its
  first skill's top bits, times its size, a quarter unarmed, times the
  place's spice as the original's `inc ax` / `mul ah` computes it, 9
  bits), with the trend bits of its word 10h (8 up, 4 down).
  `troop_motivation` (6EFDh) and `troop_rate` (708Ah) are their frame.
- `hand/spice_accounts.rs`: the day's income (the stock plus what was
  paid out less the stock at the day's start, 0 below), its fall or rise
  against the day before, and `update_totals` raising it during the day.
  `new_day` (1C46h) and `update_totals` (C02Eh) are their frame.

Checked: the rules' unit tests (9 over the rule modules), the three
suites, the view check, the shadow check of all seven games (258947 ok,
0 diff) and validate (0 with differences; 142 calls of 6EFDh, 37 of
708Ah, 64 of 1C46h, 75 of C02Eh checked equal).

**The rules' paths** (2026-11-25, `hand/rule_paths.rs`): the frames
count each path of the rules they take (`rule paths: ecology: cell grown
N, troop day: raid over N, ...`, every path listed, 0 included). The
suite's games reach few of them: the time is stopped most of the time
(the monkey's clicks open dialogues), and no save holds a cell of kind
10h (days 3 to 354 decoded: kinds 0, 20h, 30h only), so a day's growth
never turns one. Validate's new run **k** calls the rules' ports with
chosen inputs from day 23's state (`--call-with`, which now also takes
`[seg:off]=hex` words outside DS: the growth's seed at CS:65B4h, the
map's cells) and shadow-checks them: every path is reached and equal but
the idle troops' report (exactly 3 idle troops elsewhere; not set up
yet) and the time stopped (which play reaches all the time).

**The Harkonnens' attacks as rules** (2026-11-26, `hand/harkonnen.rs`):
whether a target is picked today (from the attack day [1156h], in phase
5Ch, not with the player at the palace 7C8h) and which places can be one
(below kind 28h, discovered, not 2C0h; the one with the most of the
player's troops is picked by the frame's calls); whether the Harkonnens
may take a place (from phase 3Ch, or 70h after [1154h]), the quiet days
(the time's bit 10h) and the draw (the random word's top bit, rotated
left); a raid's end (the day + 2), its radius 5, its region mark (8000h
rotated left by the place's region) and the garrison's bound (1 on a
quarter of the random word). `pick_attack_location` (1E43h),
`harkonnen_take` (1DD7h) and `location_raided` (7443h) are their frame.
The games reach almost none of these paths (one takeover window on day
23): validate's run k calls the three ports with chosen inputs for each
(17 more paths), all reached and shadow-equal. Checked: unit tests, the
three suites, the view check, the shadow check (258947 ok, 0 diff),
validate (0 with differences).

**The smugglers' trade as rules** (2026-11-26, `hand/smuggler_trade.rs`):
the day's restock (a kind none left of and sold there, bit 80h of its
price, gets 0 to 3 from the random word rotated left two), a visit (the
days away, 1 the first time; the kind first offered, the random word's
low three bits modulo the kinds offered), the debt's days, the next
offer (the next kind in stock after the last one, wrapping round the
kinds at most twice, at twice its price's low seven bits), the answers
(a refusal offends on 1 draw in 8, else drops the offer; a haggle
offends on 1 in 4, runs out of patience when the answers so far plus
the draw's bit 0 reach the smuggler's patience, else takes an eighth
off the price; the mood one on, 0 to 3, or marked 10h when offended),
a purchase on credit (a new debt when there was none), and the talk's
end (the debt paid; how the talk ended, 40h refused or 20h haggled, in
the smuggler's flags; or Duncan Idaho's shipment offer taken by the
answers given). New ports: `open_deal` (2388h), `answer_buy` (241Ah),
`answer_refuse` (2431h), `answer_haggle` (2453h), `end_of_talk` (24EEh);
the visit, the selection, the purchase, the haggle's price and the
restock in `new_day` now use the rules. The three answers are the
answer list's click handlers, reached by `jmp bx` at D451h, whose
callers read no flags: `flags_used.py` lists them with that site (no
coverage run answers a smuggler). No game reaches the trade: validate's
run k calls the ports with chosen inputs (16 more paths, all reached
and shadow-equal; the answers go on into the dialogue's next line,
interrupts there leave parts of it interpreted). Checked: unit tests,
the three suites, the view check, the shadow check (258947 ok, 0
diff), validate (0 with differences).

**The troops' movement and job changes as rules** (2026-11-26,
`hand/troop_moves.rs`): the tick's choice for each troop (it waits,
bits 430h of word 12h, or a small one, below 14h, is offered to merge;
then by its state: skipped, travelling, or its job's handler), the
steps a tick (8 with the ornithopter, bit 40h, else 4; 7 on setting
out), a step toward its place (along the larger of the x distance in
the row's scale units and the y one; close below 7; the step across
only when the seed's top bit is set; the seed turned when the larger
distance halves to more than 0), the arrival (a place the Harkonnens
hold is always found; a spy shows a place not found before; meeting the
place's own troop; else the troops there told; not found, a spy or an
attacker drops its figure and a search for equipment, jobs 3, 7, 0Bh,
goes on to its next place, taking the equipment it came for where one
is spare), setting out (on its way, only the target changes and a
search ends; an attacker leaving a Harkonnen place where it was the
last of the player's leaves it to them; for a place below kind 28h it
stays when the Harkonnens hold it, else loses 3 motivation) and a job
given (irrigation at 7C8h is bulb growing while its byte 1Ah is 0; a
job other than 2 marks the activity, 2000h shifted left by it, in word
12h). `troops_tick` (6C6Fh), `troop_move` (8308h), `troop_step`
(8604h), `troop_arrived` (8357h, with its next place, 841Fh),
`troop_set_out` (84A6h) and `set_troop_job` (6AD4h) are their frame.
Validate's run k reaches every path with chosen inputs, all
shadow-equal.

**Every rule path reached** (2026-11-26). `troops_meet` (7429h, in
`hand/map.rs`) is ported: the player's troops meeting a place's own
troop (an arrival where the troop is the place's first, the attack
jobs): away from the player's place `loc_071b2` with AL 7; a place of
kind 28h or more raided (on into `location_raided`), a sietch only
freed of its Harkonnen mark, then the garrison and the end of the raid
(`location_raided`'s tail from 747Ch, shared). The meeting at an
arrival is an arrival at an empty place (the troop linked first): run
k's earlier input made the troop the place's first before linking,
which looped the chain. Run k now also sets up the three paths no game
reaches: a chain of two troops at 3A0h (troop 1 first, troop 2 after
it) for a merge in the tick, an attacker leaving a Harkonnen place
where a Harkonnen troop stays (abandoned), and a new day with both
troops idle and unmotivated, one with bit 80h of byte 12h (DL 3: the
idle report). Every path of every rule is now reached in run k (only
"time: stopped" stays 0 there: play reaches it constantly), all
shadow-equal.

**The troops' jobs as rules** (2026-11-26, `hand/troop_jobs.rs`): the
job handlers' decisions and figures. Spice mining: a waiting troop works
only in its own slot of the time of day (the time's low nibble its
number's); its tally (word 0Eh) gains the rate, a skill point each 80h
crossed; the harvest counted in tenths; the place's spice lowered by the
rate plus its leftover over its worth (not below 0; the original's `div`
faulting is left to the interpreter). Espionage: its times from skill 1
((50h - it) / 2 and half that, signed); its report (the Harkonnens'
strength there per its rate); found out past half its skill on a draw
not below it. Bulb growing: the counter wrapping grows the bulbs (byte
1Ah 10h). A wind-trap built when its assembly carries past FFh (byte 1Bh
5 then). Irrigation: a step of skill 2 / 4, at least 1; on a carry 0Ch
of water grows the place (radius up to 0Ch, byte 0Eh down 2 not below
-52h), too little dries it up. Prospecting: its rate (worth x 16 over
motivation + skill 0), the share done in hundredths, found once the time
reaches it. Military training: an exercise counting down from FF40h -
skill 1; a drill's countdown C8h, FAh, 12Ch or 190h (by the equipment)
over twice the trainers' strength above its skill plus its motivation (at
least 1Eh). The seven handlers in `hand/troops.rs` are their frame.
Validate's run k reaches all 22 paths with chosen inputs (the place
prospected, bit 40h, for a harvest not held; bit value 2 of byte 19h for
irrigation), all shadow-equal.

The new port shifted the random inputs `--call-each` gives every later
entry (one random stream for all), and two ports met inputs no run gave
them before. `rects_missing` (9C54h) came out with AX different from
the original after a stretch of some 600000 instructions. Its cause,
found by logging every compare of both sides: the list's size is read
by `mov cx, [di]`, in DS, while its entries are compared in ES; the
port read the size in ES (the same in the game, where DS = ES; the
harness's ES was A000h). Fixed, with no limit left; the port also sees
the pushes its loop makes when its lists run over the stack, as the
original reads them. `lowest_record` (C835h), over some 55000 records
(its words running over the whole segment, the stack included, through
interrupts), ended with CX 1 where the original's is 0, both when run
through the interrupts and again stopping at them (another such call
differed in SP on its first try only); reading each record's word only
after the last stretch's interrupts were settled did not change it.
Cause not found: it leaves more than 400h records to the interpreter,
far beyond any list of the game. `CALL_EACH_TRACE=ENTRY` prints each
harness call's registers to that entry.

**Replacement assets (the HD art, the 3D talking heads).** The HD
layer stays what it is: a follower of the driver's calls
(`pc::gfx::GfxEvent`: each call's registers, the marks a room, a
character and a head are drawn between) and of a `gfx::Mem` view; it
replaces what is drawn by the identity of the sprite drawn (its hash,
the head's key), and it never reads the game's memory but through the
view. So it sees the same bytes whichever code ran (the original's,
the generated, a port) and wherever the bytes live (memory or a Rust
owner). A 3D talking head is one more renderer behind the same marks:
the head's begin and end give the frame where it is drawn, the mouth
and eye groups drawn between them give the pose (as the talking pages
already play them from the game's groups), and who speaks and in which
room is game state the view reads (the talker, the conversation, the
location, owned by their tables now, so typed state the renderer can
also ask for by name rather than by address). What it needs from here
on, kept in the design: the events and the view only, no hook inside
a port; output composited over the HD frame, not into the 320 × 200
index buffer the original draws (the compositor's `present` is where
it joins).

### The troops and the locations (in Rust with a mirror)

`hand/record_table.rs`: the game's record tables, the troops (43h of
1Bh bytes at 8AAh) and the locations (46h of 1Ch bytes at 100h), are
kept with the machine (`hand/native.rs` holds the subsystems' state);
the `Troop` and `Location` views (`hand/game.rs`) read and write through
them, with the clock's mirror and check. A troop is also a typed
`TroopRecord` (`hand/troop_table.rs`): `Troop::record` / `store` give a
port the whole record (the harvest's held troop clears its rate and
word 0Eh that way). Writes a port
makes without the view (through `Ctx`) are followed, a save loaded and
the tools' stepping are told; the generated code (the original's code
in Rust, finishing a port that gave up at a stop) is counted apart when
it ran since the record was last verified (`Rec::generated_runs`: a
routine taken from the generated table, or a return into the generated
code from a call it made; a hand port's own calls are marked and don't
count). The runner prints both (`troops: N sync-ins (M written by the
generated code)`, and the same for `locations:`), and the suite wants 0
sync-ins for both in every game, as it does for the clock. `TROOPS_TRACE=1` prints each sync-in and
each write a port makes into the table without the view.

What the sync-ins showed: the troops' job handlers (the table at
CS:6C26h, called from `troops_tick`) had no ports and ran as generated
code. Ported: jobs 0 (`job_harvest`, the spice), 1, 4, 5, 8, 9 and 10;
the sync-ins are now 0 to 2 per suite game (they were up to 53). Job 6
(739Eh) never ran in any run, so it has no generated code to compare
with: left until a run reaches it.

The jobs' exits returned flags their caller doesn't read, but
`flags_used.py` listed them as unknown (all read): no coverage run had
the call through the job table, as the old runs all start a new game,
where the troops have no jobs yet. Coverage from the saves
(`$LIFT_DATA/cov/cov-save*.txt`) and the table itself (`flags_used.py`
takes the job table's targets as known for that call site) make them
known: mask 0, and their exits (tails into `add_skill`,
`set_troop_activity`, `give_troop_job_unless_same`, whose flags are not exact) are no
longer compared.

### The text box (in Rust with a mirror)

`hand/text_box.rs`: the layout of the box the dialogue's text goes in
(1Ch bytes at 4784h: the margins, the words laid out, the room left, the
inner width, the pen, the inner corner, the style, the line height, the
gaps still a pixel wider, the box shown) is a typed `TextBox`, kept as a
table of one record in `hand/record_table.rs` (so with the same mirror,
checks and counts; `text box:` in the runner's and the suite's output).
The ports read and change it through `Ctx::text_box` /
`update_text_box`; the suite wants 0 sync-ins. The generated code sets
it a few times per game (ports that gave up: counted apart).

The dialogue's text being played (`hand/dialogue_text.rs`, 0Eh bytes at
47C6h: the next phrase, the phrase shown, the head's sentences and frame
table, the phrases left, the sentence kind, the flags, the last sentence
block) is a second table of one, the same way (`Ctx::dialogue_text` /
`update_dialogue_text`; `dialogue text:` in the output). Reads through
SS (the head's tables, while DS is the head's sheet) read the mirror.

The conversation and scene state (`hand/conversation.rs`, 24h bytes at
47A2h: the speaker, the line state, the scene's flags and count, the
device's caller, the first speaker, the command and phrase strings' far
pointers, where a phrase goes on, the pending list, the append point,
the group, the mode, the two heads, the talker) is a third (the
records may now be up to 24h bytes; `conversation:` in the output). The
word the original pushes over the mode and the two heads is
`Conversation::mode_word`.

The map view (`hand/map_view.rs`, 0Ch bytes at 46E3h: the rect shown,
which view is up ([46EBh]: 80h the map zoomed in, 40h a place's view),
the changes seen since it was drawn, the routine that redraws it) is a
fourth (`Ctx::map_view` / `update_map_view`; `map view:` in the
output). The generated routines that fill its rect (given 46E3h in DI)
are counted apart.

The map's selection (`hand/map_selection.rs`, 0Fh bytes at 46EFh: the
troop selected, the record shown, the map screen toggled in, the troop
panel and its equipment panel, the animated sprites' frame, the caption's
kind and location, the panel to draw, the place under the cursor) is a
fifth (`Ctx::map_selection` / `update_map_selection`; `map selection:`
in the output). The bytes after it (46FEh-470Fh) are scratch of the
troop panel's computations, left in memory.

Two more from the map's block: the flight (`hand/flight.rs`, 6 bytes at
4727h: flying, the map marker's state, the tick the ring of points last
moved, the steps flown) and the message typed out on the message line
(`hand/typed_message.rs`, 0Ah bytes at 473Fh: the far pointer to its
next character, the pen, the colour; the frame task `sub_46b5` types
it). `flight:` and `typed message:` in the output.

The tables of one share their code: a typed view implements
`record_table::Single` (its `Which`, `from_bytes`, `to_bytes`) and
`record_table::single` / `set_single` / `update_single` keep it (with DS
not the game's, they use the bytes there). Adding one is a `Which`
variant, a field on `Native`, the view, two `Ctx` methods and the name
in `suite.sh`'s loop: `tools/lift/add_table.py SPEC.json` does all but
the view (see its notes), and `tools/lift/drop_consts.py` drops the
globals left unused.

Outside the map's block: the screen buffers (`hand/screen_buffers.rs`,
0Ch bytes at DBD4h: the front buffer's far pointer, the screen's
segment, the segment drawn to, the second buffer's far pointer; the
back buffer [DC32h] apart). The most used word of all the ports
(`active`, [DBDAh]); the generated code switches it often (counted
apart). `screen buffers:` in the output.

The mouse and its cursor (`hand/mouse_state.rs`, 14h bytes at DC34h:
the buttons and the buttons last returned, the position, the range,
where the cursor was drawn, the hide count, hidden for a rect) the same
way; the driver's callback writes it (counted with the generated
code). `mouse:` in the output.

The sound's state (`hand/sound_state.rs`, 14h bytes at DBC0h: the voice
file's position and bytes left, the settings, the music loaded, playing
and asked for, the MIDI driver's returns, when the music was picked).
The music driver's tick in the timer interrupt (generated code, AE28h,
EFC7h) writes it some 5000 times a game: all counted apart, none
unforeseen. Porting that tick would move those writes into Rust.
`sound:` in the output.

The video playing (`hand/video_state.rs`, 40h bytes at DBE6h, the
longest record: the frame counters, the video asked for and open, the
file's position and bytes left, where the frames start, the ring buffer
the file is read ahead into (where data goes, the next chunk, the frame
waiting, where it wrapped, the bytes buffered), the frame's voice and
palette chunks, the timing). The 32-bit file offsets are `u32` fields.
`video:` in the output.

The player's travel on the map (`hand/travel.rs`, 0Dh bytes at 11C1h,
named from the listing: a position kept, the location flown to, the
heading (a byte angle), no target to home on, the screen kind, the
travel held (a call, a dialogue), the heading kept, the step's carried
fraction). `travel:` in the output.

The font's pen (`hand/font_pen.rs`, 8 bytes at D82Ch: where the next
character goes, where the line started). `font pen:` in the output.

The two voice buffers (`hand/voice_buffers.rs`, 8 bytes each at 3811h:
the data's far pointer, its size, the PCM driver's state, the voice
file's part) are the first table of more than one with a typed view:
`record_table::nth` / `update_nth` keep record `i` (and `single` is
`nth(0)`); `Ctx::voice_buffer(i)` / `update_voice_buffer(i, f)`. The
ports that reach a buffer through SI still write its bytes (followed).
`voice buffers:` in the output. The PCM driver's interrupt sets the
states; its lifted code (a driver's space, not seg000) did not count as
the original's code, so its writes showed as unforeseen. `Rec::
generated_runs` now counts the drivers' lifted code and each step of
the interpreter as well (nothing but the hand ports is left out).

The characters (`hand/characters.rs`, 10h records of 10h bytes at
FD8h, the talker's being FD8h + 10h × [47C4h]): where each is (its
place word and position), where a click on it goes (+4, `jmp [si+4]`),
two game times the speaker's mood counts from, +0Eh, and flag bits
(+0Fh). `Ctx::character(i)` / `update_character(i, f)`; the fixed
addresses into the table (some named `BYTE_0FD8`, `WORD_1018`, ..., now
gone) go through it. Most ports still reach a record through SI
(followed). Fields at +6, +0Ch and +0Eh are not understood yet.
`characters:` in the output.

Further reading of the listing named more of it: a character's byte
0Eh is its number, its bit in four sets over the characters at DS:0Eh
(`MET`, ever spoken to), 10h (`PARTY`, following the player: flag 40h,
`joined_at` +8, `left_at` +0Ah), 12h (`PRESENT`, at the player's
place) and 14h (`TALKED_HERE`, spoken to in this room). Its +0/+2
(`x`, `y`) are where it is in the same form as the player's [4]/[6]: a
map position, or with 80h in y's low byte the location y's high byte
indexes (x's low byte then the room). The player's own pair is a table
of one (`hand/player.rs`, `Ctx::player` / `update_player`; `player:`
in the output).

Other names found in the listing: [227Dh] `CINEMATIC`
(was `MAP_VIEW_FLAG`: counted up while the intro, the end video and two
scenes play full screen), [FBh] `MAP_INTERFACE`, [C6h] `BOOK`, [EAh]
`EVENT_KIND`, [46D9h] `GAME_ENDING` (how the game has ended, 80h once
shown; long read here as a caller on the communicator). DCE4h-DCFFh and
4710h-476Fh are mixes.

The six records of 11h bytes at 10D8h, once taken for troops, are the
smugglers (`SMUGGLERS`): the five slots are the five kinds of
equipment they sell (0E8h + the slot is the command phrase naming it,
the ornithopter first), restocked each day, with their prices beside
them; the current one is at [10B4h] (character 13's word 0Ch). Named
with them: [9Dh] `SMUGGLER_PRICE` (an eighth off each haggle,
`haggle_smuggler_price`), [11F1h] `SMUGGLER_ITEM`, [1Ch]-[20h] the current
smuggler's bits, patience, days since the last visit, days in debt and
the spice owed (`SMUGGLER_DEBT`: a purchase is on credit,
`buy_from_smuggler_on_credit`), [22h] `DEBTS`, [1141h] `ITEMS_OFFERED`
(index 0 of `CHANCES`). The smugglers are a table too
(`hand/smugglers.rs`, `Ctx::smuggler(i)` / `update_smuggler(i, f)`:
`location`, `patience`, `flags`, `visited_on`, `stock`, `prices`,
`debt`, `debt_since`; `smugglers:` in the output). The daily restock
goes through it; the other ports reach a smuggler through SI or DI
(followed).

[114Eh], once `MAP_POSITION_RECORD`, is `PLACE`: the record of the
location the player is in (set on arriving, 0 outside one); [1150h]
`LAST_PLACE` is set with it and kept after leaving.

The spice and the Emperor's demands are named too: [A0h] `SPICE` in
stock, [A6h]/[AEh] the spice gained this phase and the one before,
[1170h] the stock when the phase began, [1172h] `SPICE_PAID` (to the Emperor or a smuggler) this
phase; [BCh] `SPICE_DEMANDED`, [B4h] the four amounts offered,
[C0h] the one chosen, [BEh] `SHIPMENT_RATIO` (shipped × 80h ÷
demanded), [BFh] the shipment's bits, [C3h] `DEMANDS` made, [118Dh]
`SHIPMENT_DUE` (a day), [CFh] the days left, [1158h] `SHIPMENT_READY`.
The port of `loc_02566`, once `endgame_2566`, is the shipment
(`ship_spice_to_emperor`): it runs when the player is in room 8 with
character 3 present and an amount chosen.

The messages: `loc_026da` (`add_message`, once `note_event`) keeps up
to ten phrases at 1179h (`MESSAGES`, the oldest dropped when full,
`loc_0272f`), [C8h] `MESSAGE_COUNT`, [C9h] `UNREAD_MESSAGES`; the two
entries offered for them (new, old) are off without unread ones and
when all are unread. A comment there once took them for a sietch's
troops. The music driver's tick runs as generated code when the timer
interrupt comes inside generated code; that is where most of the
sound's counted writes come from.

More names from the listing (the scratch `named_raw.py` pattern: a raw
`c.byte`/`c.word(0x..)` whose address has exactly one name in
`globals.rs` is routed through it):

- [473Bh] `REDRAW`: what the hour's update redraws at its end (1..7Fh
  the room, 80h the whole screen).
- UI elements are 0Eh bytes (the rectangle x0, y0, x1, y1, flags at +8,
  sprite at +0Ah; `loc_0d6fe` the hit test). 1BE2h `TEXT_BOX` (from the
  speech bubble's rectangle) with `TEXT_BOX_FLAGS` (once the misnamed
  `TEXT_PTR`), the head's at 1BF0h (`HEAD_ORIGIN_X`) with
  `HEAD_BOX_FLAGS`, the picture's at 1BFEh with `PICTURE_FLAGS`, the two
  characters present at 1C0Ch/1C1Ah ([1152h]/[1153h]; `BOOK_COUNTERS`
  reuses 1C0Ch).
- 1190h `PENDING_EVENTS`: up to ten events waiting to be told (kind,
  teller in the high byte, location record), the first at `NEXT_EVENT`
  / `NEXT_EVENT_PLACE`; `add_pending_event`, `drop_oldest_event`,
  `drop_told_events`, `find_pending_event`.
- A scene polygon's state: `POLYGON_EDGES` (22D9h), the colour steps,
  the line step, its style, colour, first point and the end of its
  right side (`POLYGON_*`, 22DBh-22DFh, 47ECh-47F4h).
- The UI list: `HOVERED_ITEM` (DCE7h), `ITEM_COUNT` (DCE8h),
  `MORE_ITEM` (DCE5h, the slot with the more mark); `LAST_ACTION_TIME`
  (DC5Ah, the timer at the last click or scene change). The stack of UI
  screens: `UI_STACK` (21BEh), `UI_STACK_LAST`, `UI_STACK_TOP` (21DAh).
- [C2h] `ENDGAME_STAGE` (0 before the endgame; from 7 the hour's update
  stops).
- [487Eh] `FLIGHT_VIDEO`; [DC02h] is the flight's next video, picked
  from the terrain (`next_flight_video`, once `pick_mode_dc02`; the
  docs that read a speed and a zoom there were wrong).
- [22FCh] `TEXT_SHEET`, where the text box's pixels are laid out.
- [4735h] `WALK_STEPS`, the steps walked outside a location.
- 197Ch `MAP_MARK` / `MAP_MARK_Y` (once `GLOBE_TILT_START` and local
  `MARK`/`CENTRE`), `OTHER_MARK` at 1980h swapped with it.

### The story state (DS:0-FFh, in Rust with a mirror)

DS:0-FFh is the condition scripts' variable space: a CONDIT operand
below 80h names a variable by its one-byte offset (`hand/script.rs`).
So the block mixes the lasting state with what the code works out only
for the scripts to test. The byte map (every direct `[xxh]` in the
listing with its routine) gave its layout, and every byte code touches
now has a name in `globals.rs` (the "story state" section at its end):

- 0: `RANDOM_BITS`, a random word rotated a few bits at a time; 2 the
  clock; 4-7 the player (tables already).
- 8-2Bh: the progress: the place and room (`ENTERING_ROOM`,
  `PREVIOUS_ROOM`), the story bits, the character sets, the speaker
  (`SPEAKER_TIME_SINCE`, `SPEAKER_FLAGS`, `SPEAKER_SAID_LINE`), the
  answers and requests counted (`ANSWER_COUNT`, `REQUESTS`), the
  smuggler talked to, `TALK_REASON` (once `STAGE`: why the scripts are
  asked for a line, 1 entering a room, 2 a join refused, 64h + a
  character leaving...), `SIETCHES_HELD` (once `SIETCHES_FOUND`: also
  down when one is lost), the charisma and the phase.
- 2Ch-4Ch: the troop talked about (`describe_troop`: `TOPIC_TROOP_*`,
  its record's fields, age, rate, the change of its skills) and
  `TALK_OUT_OF_REACH`.
- 4Dh-9Ch: the place talked about (`describe_place`, once
  `select_location`: `TOPIC_PLACE_*`): its fields, its needs; its
  troops counted by side and job, there and on their way
  (`count_place_troops`, `count_troop_at_place`), both sides'
  strengths (`measure_place_forces`) and the odds of striking
  (`strike_odds`: 80h x the larger / the smaller, negated when ours is
  the smaller; its doc had it the other way); a battle's losses.
- 9Dh-C9h: the economy: the smuggler's price, mood, the answer picked,
  the spice and its daily figures (`SPICE_INCOME`, once
  `SPICE_GAINED`: computed each day by `new_day`, not each phase, so
  [1170h] is `SPICE_YESTERDAY`; `SPICE_INCOME_RISE`/`_FALL`, the doc
  of `new_day` had them swapped), the map's and the armies'
  statistics (`MAP_PERCENT_10_20`/`_30`, `ARMY_SIZE`,
  `HARKONNEN_ARMY_SIZE`, `FIELD_SPICE_ESTIMATE`), the Emperor's
  demands, the endgame, the book, the messages.
- CAh-FFh: the situation: the five nearest-place slots of
  `nearest_places` (distance, record, direction; by kind below or from
  28h, mapped or not) with other bytes between them, the desert walk
  (`DESERT_FATIGUE`, once the unclear [F4h], `DESERT_RESCUES`), the
  message being read, the leader met, the attacks (`ATTACK_CLOCK`,
  `ATTACKS_PENDING`), `DAYS_IN_PHASE` (once `PHASE_CHANGED_FLAG`: a
  counter).

The ports that touch them got names too (`count_place_troops`,
`characters_at_place`, `attack_clock_tick`, `new_day`,
`estimate_field_spice`, `comment_on_troop`, `skill_level_phrase`,
`result_bars`, `update_totals`, `visit_smuggler`, ...), and troops.rs's
local aliases of these addresses became the globals.

Those six ranges are tables of one, each record at most 40h bytes
(`hand/progress.rs`, `topic_troop.rs`, `topic_place.rs`,
`place_forces.rs`, `economy.rs`, `situation.rs`; `Ctx::progress()` /
`update_progress(f)` and so on; `progress:`, `topic troop:`, `topic
place:`, `place forces:`, `economy:`, `situation:` gated by the suite).
Each view reads its fields at their globals' offsets, so the names and
the layout can't drift apart; 93h, C7h and FCh, which no code touches,
are kept as raw bytes. `add_table.py` routed 419 accesses. `Ctx::rep`
now tells the tables of the bytes a `rep movs`/`rep stos` writes (the
clear of 60h-92h went through the CPU's string op unseen).

### The rest of the 4770h block, and 1140h-11FFh

4770h-4783h and 47D4h-47EFh, once "a mix", hold three things, now
named and tables of one (`sequence:`, `phrase:`, `sentence:` gated):

- 4774h-477Bh, the story sequence (`hand/sequence.rs`): a script of
  steps the game plays by itself (`loc_01771` starts one with its
  script in CS, `loc_01707` runs the next step through the table
  CS:1475h). [4774h] was named `KEYBOARD_CURSOR`; it is
  `SEQUENCE_PLAYING`: while it is set a click of both buttons only
  steps the sequence, the hovered item blinks (`BLINK_PHASE`, the frame
  task 176Bh every 64h ticks) and the map's comments say no voice.
  With it `SEQUENCE_RETURN` (where the player goes back to),
  `SEQUENCE_MARKERS` (its scene's position markers) and `SEQUENCE_NEXT`.
- 477Ch-4783h, the phrase (`hand/phrase.rs`): the phrase file asked
  for and loaded, `PHRASE_CODE` (the last control code met while a
  phrase is put together), `VOICE_PHRASE` (once `TALKING_HEAD_TIME`:
  it is the phrase whose voice plays, 190h in the intro) and
  `TEXT_SHEET_TOP` (the text sheet's last blit).
- 47DCh-47E7h, the sentence being said (`hand/sentence.rs`):
  `TALKING`, `VOICE_TALKING`, `ENTRY_FLAGS`, the voice file's part,
  the number part (`NUMBER_PART`, `NUMBER_ENTRY`, `NUMBER_RECORD`, once
  dialogue.rs's own consts) and `NOTED_RECORD` (`note_point`'s).

47D4h-47DBh is `SCRATCH_RECT`, a rectangle put together for a draw,
left in memory; 476Eh-4773h (the head's zooms) stays with 4710h-476Fh.

In 1140h-11FFh, the remaining bytes the ports touch are named:
`SPEAKER_SLOT_2`, `BOOK_POSITION`, `REGIONS_TO_UNMARK`, `RESULTS_DATE`,
`LAST_TIME`, `SPICE_DEMAND_LAPSED`, `SKIP_HARKONNEN_TAKE`,
`TOPIC_PLACE_RECORD` (the location talked about, [11CEh]),
`ATTACK_TARGET`, `HARKONNEN_PLACE_ICONS`, `FOLLOWED_TROOP_PLACE` (troop
3's note). 11EBh is `PHRASE_ARGS`: the phrases a phrase's codes
81h..8Fh stand for, one word each by the code's low nibble (81h/82h a
place's name, 83h the equipment, 84h a job or an encounter's place
kind, 85h how long, 86h-88h a troop's skills, 89h a direction, 8Ah a
troop's word 12h low nibble). `note_point` (2E98h) notes a place's
name there, not a point. These stay in memory (a mix, no one
subsystem).

Settled since (2026-11-23): the characters, by talking to each in the
running game and reading the talker [47C4h] (`characters::character_id`):
Duke Leto 0, Jessica 1, Duncan Idaho 3, Stilgar 5, Chani 7, Harah 8, a
Fremen chief 0Fh; 0Dh is the smuggler (its talk picks [9Eh]
`SMUGGLER_MOOD`, 2388h). So [D5h] is `JESSICA_DAYS`, phase 38h takes
the Duke away (his location FFh), phase 1 puts Duncan in the palace.
[54h] is `TOPIC_PLACE_COUNT` (a location's count, byte 1Bh); [4722h]
`PLACE_VIEW_STRENGTH`, [118Fh] `PENDING_EVENTS_FLAG`, [0DCE4h]
`ITEM_SCROLL`. The rest of the characters from the game's own data: a
talker's head is resource talker + 2 (`open_talking_head_resource`), and
the resource names at [31FFh] (read from a memory dump) run LETO, JESS,
HAWA, IDAH, GURN, STIL, KYNE, CHAN, HARA, BARO, FEYD, EMPR, HARK, SMUG,
FRM1..3, GENERIC, matching every talker read above: 2 Thufir Hawat, 4
Gurney Halleck, 6 Liet Kynes, 9 the Baron, 0Ah Feyd, 0Bh the Emperor,
0Ch a Harkonnen (sentence bank 0Ah with its flag 10h). The troops' jobs
from the game's strings too (`game::troop_job`): the troop panel's list
of twelve names, and the orders SPECIALIZE IN SPICE / ARMY / ECOLOGY
(phrases 75h..77h) whose handlers (6A71h, 6A83h, 6A87h) give jobs 0, 4
and 8: 0 Spice Mining, 1 Spice Prospecting, 2 Awaiting orders, 4
Military Training, 5 Espionage, 6 Attacks, 8 Irrigation & Tree Care, 9
Wind-trap Assembly, 0Ah Bulb growing; 3, 7 and 0Bh Search for
Equipment. So a location's byte 1Bh is its water (the caption's strings
6Ch "water:" and 6Dh "No wind-trap"), and bit 20h of its byte 0Ah a
wind-trap built (`location_flag::WIND_TRAP`; `grow_water`, was
`grow_spice`). An arriving troop on job 5 that shows a new place is
espionage, not harvesting (a wrong comment). The location kinds by the
map's type strings 44h..47h (`game::location_kind`): below 20h a sietch,
20h the palace, 21h..27h a village, 28h..2Fh a fortress, 30h on a palace
again. A troop's word 12h low nibble ([31h], phrase 8Ah's argument) is
its home: the first word of the name of the place it comes from (in four
saves' memory it is its location's byte 0 for every troop that never
moved; `TOPIC_TROOP_HOME`). No open names left from this list. The strings come from a memory
dump: the command strings are numbered from 1 (string n at word n - 1 of
their offset table).

## Stage C: the native mode (the rules on the world, 2026-11-27)

The ports keep the 8086 frame: each runs the original's instructions'
count, sets its registers and flags, and gives up to the interpreter
wherever it can't go on exactly. The native mode runs the rules alone,
on the game's state with no machine, and grows piece by piece, each
checked against the original at every call, until a whole time step,
then the passing of time, runs natively: a save loaded, time advanced
in Rust, a save written (the end goal, a simulator without the
emulator).

**The world** (`hand/world.rs`): what a save keeps (the blocks of
`SaveImage`: the story block DS:0-1260h, the dialogue table, the book,
the map's cells' states) and the three random generators' seeds, which
the save doesn't keep (D824h, D826h, D828h). All of it is Rust state
already (Stage B: every byte of the save comes from the owners), so
`World::from_machine` is a copy of it. The typed records are read and
written through their views' byte layouts (`World::get`, `update`,
`nth`); the generators are its methods (`rand`, `rand_below`).

**The check** (`NATIVE_CHECK=1`): where a port the native rules cover
is entered, the world is taken from the machine and the rules run on
it; when the port returns (whole: not given up to the interpreter), the
machine's world must equal the rules'. The differences are printed by
table and field (or loose variable); the runner reports `native: PIECE:
N checked against the original, M equal, K not checked`. The port being
the shadow-checked image of the original, this is a check against the
original. Validate's run k has it on.

**The first piece: the new day** (`hand/native_day.rs`): `new_day`
(1C46h) and all it calls, read again from the listing as rules on the
world: the phase's days, the characters' rooms (`loc_01d66`, its limits
table CS:1D35h), the Harkonnens' attack picked (`loc_01e43`: the place
with the most of your troops below state 8, its troops marked, event
0F08h added as `loc_029f0` adds one, the oldest dropped at ten), the
spice's accounts, the field spice estimated (`loc_01cda`, `rand_below`),
the map's shares from the cells' states (`loc_0bfe3`), the income and
the armies counted (`loc_0c02e`), the statistics and their marks
(`loc_0bf26`; the digits it writes into the phrase file's string are
display, not state), the smugglers' restock (`rand`). The rules are
the frames' own (`spice_accounts`, `harkonnen`, `smuggler_trade`). The
suite's games pass no day in their 300 s, so the checks come from the
harness: in run k all 5 calls of 1C46h equal (an attack picked, a
restock, every income path). With one rule left out (the statistics)
every call differs, at the stats' words and marks.

**The troops natively** (`hand/native_troops.rs`, `native_jobs.rs`,
`native_moves.rs`): the whole troops' tick (`loc_06c6f`) and all it
calls: a troop's day (`loc_06e20`: the raid over, the place freed and
its people, the place growing and its circle drawn into the map's cells
by the midpoint walk and the latitude table, the restless, the idle
report), its motivation, rate, skills and their decay, the events'
roll, the held checks; the seven job handlers and the job changes
(`loc_06ad4`); merging, the steps, the arrival, settling, the chains
(`loc_0851f`, `loc_0858c`), the resets, moving on with carried
equipment. And the water's growth (`loc_063f0`: the wind-traps, the
day's spread by the seed in the code, CS:65B4h). Each is checked at its
own port's entry (`world::checked`, a stack: a checked piece calls
others). Run k: all equal, none left unmodelled for the troops' day and
tick; the suite's 7 games: some 2000 calls equal.

The world grew the time step's bytes outside the save
(`World::extras`: the day changed, the spice's tenths, the tick's
recheck and location, the troop selected and the one shown, a place's
spare equipment) and three tables of the game's (the steps' scales at
DS:4880h, the latitude table, its rows' base). The map's cells are
read and written as states from the save's packed block (`World::cell`:
the rules look at bits 4..5 alone).

**Not modelled, by name** (`world::nm`; what is left today: "The whole
game"): a case the rules don't cover
yet returns `None` with its reason; the runner prints `native not
modelled: PIECE: WHY N`, so the next rule to write is the one most
checks wait on. Left in run k: the place's forces measured and a troop
started (espionage), water spread on the map (irrigation, `loc_06515`'s
trail), a troop setting out (`loc_084a6`), troops meeting (the raids,
`loc_07429`), the attack job (6, no port yet), the phase 30h check.

**The whole time step natively** (2026-11-27, `hand/native_step.rs`,
`native_raids.rs`): `loc_01b23` and all it calls: the fatigue, the day
change and new day, the character 7 check, the troops' tick, the water,
the time of day's handlers (the Emperor's demand counting down, the
Harkonnens' take of a sietch with its picker `ui_comm`, the shipment's
event, the Harkonnens' growth), the place talked about described again
(its forces, troops, spare kinds, characters, the nearest places and
their octants); the raids (troops meeting, a place raided, rallied and
garrisoned), abandonment, revolts and the charisma, the irrigation's
water spread (the circle walk's trail span). The world keeps the map's
whole cells (`World::cells`: the terrain and marks the trail reads). The
time step is checked at each call with a step waiting (the others do
nothing: skipped, the world's copy being costly). Run k and the suite:
every check equal; left not modelled: the Emperor's next demand and
calls, the attack job (6, no port), the phase 30h check talking, phase
60h.

**The native simulation** (`NATIVE_SIM=1`, with `NATIVE_CHECK`): the
first step towards the simulator without the emulator. From the first
time step on, the rules carry their own world from step to step and
never take the machine's while they agree; after each of the original's
steps the carried world must equal the machine's, else what differed is
counted (`native sim: ...`, the first 20 printed) and the machine's world
taken. Fed from outside are the clock's words the step reads ([2], the
steps waiting) and the random state: the three seeds and the random bits
[0]. The latter is a finding: the main loop draws [0] from `rand` at
each pass (D84Bh, and the input's wait at DDA3h) and the frame tasks'
animations draw too, so the random state between two steps follows the
number of frames, the display's pace. A simulator without the display
can be exact step by step given the same random inputs, not over a long
run by itself, unless it counts the frames as the original does.

With the random state fed, in the suite's 7 games (52 steps, 26 carried
on equal) every difference is the player's: the save loaded after the
first step, the rooms walked into and the talks the monkey input starts
(the progress record's scene and speaker bytes, the troop talked about,
the player's place), the globe's view in the latitude table's other
words. No difference points at a rule the time step lacks.

**The simulator without the emulator** (2026-11-27, `hand/native_sim.rs`,
`crates/runner/src/simfile.rs`): `dune-run --dir GAME --save FILE
--sim-only STEPS --out DIR` builds the world from the game's files and
the save alone, advances it STEPS clock steps by the native rules (each
the clock's step, the time step, 30 main-loop draws of the random bits),
and writes `DIR/saves/DUNE37S9.SAV`. The world's parts the save lacks
come from what the game's start sets up (`initialize_resources`, 00D1h,
and the code before it): resource numbers to names through the table at
DS:31FFh of DNCDPRG.EXE (unpacked; DS F4Bh paragraphs into its image);
the latitude table from TABLAT.BIN (BAh, its words byte-swapped), the
steps' scales computed from it; the map's cells from MAP.HSQ (BFh, C5F9h
bytes) with the save's states in bits 4..5 and each place's cell (its
word 6) marked with bit 40h (the start-up code at 0192h); the rows' base
[0DCFEh] 62FCh; the growth seed from the code (CS:65B4h). The random
seeds start at 0 (the save doesn't keep them).

The runner's event `T:simcheck` compares that world with the machine's
just after the game loaded the same save: from the day 23 save, all
equal but what the save doesn't hold (the seeds, the time step's scratch
bytes set where used), two bytes the game changes on entering the room,
and the 3 bytes past the map. The event `T:sim:STEPS[:FRAMES]` runs the
simulator from the machine's world in a run, `load:9` loads its save.

From the day 23 save, 2000 steps (day 22 to 147) take 0.01 s. The game
loads the written save (the date 148), its next time steps equal to the
rules', and then ends the game: the Emperor's demands went unanswered for
four months ("my Sardaukars terror troops took control of the planet").
A simulated week's save loads the same way. The world's layout lost an
overlap on the way: the steps' scales (DS:4880h) are 63h words, not 300h
bytes running into the latitude table (DS:4948h, 318h bytes).

**The condition scripts and the phase changes** (2026-11-27,
`hand/native_script.rs`): `evaluate_condition_ax` (A396h) on the
scripts of CONDIT.HSQ (resource BCh, 2A9Bh bytes unpacked, loaded at a
segment's start, [AA72h] its far pointer): the world carries them
read-only (`World::conditions`; the simulator loads the file, equal to
the machine's byte for byte). A script is terms of operands (a story
variable's byte or word, a byte, a word) and operators (the table at
CS:A376h: compares, unsigned for `<`/`>`, signed for `<=`/`>=`, add,
sub, and, or); an operator with bit 80h closes a term, the terms are
combined left to right, FFh ends it; it holds when not 0.

A phase change (`set_game_phase`, 121Fh) runs the dialogue step for the
pseudo-speaker 10h in the book's mode (`loc_0b17a`, `loc_096b5`,
`loc_09f9e` with nothing shown): from the list [AB84h] the first entry
not said once whose condition holds, its action (the table at
CS:A107h: those it meets are written: the flag [47A5h], the last entry,
the next phase or group of phases, the endgame's stage), then marked
said and noted in the book. Then the phase's handler from CS:11E7h, read
at the phase over 2 as a byte offset: only phases that are multiples of
4 meet a handler's start (phases 2 mod 4 read a word across two
entries). The handlers set story bytes, discover places (`loc_0425b`;
place 603h raises phase 10h), raise charisma, add messages and events;
phase 5Ch's is in bytes the listing reads as data (decoded: [1038h] 5,
[11D0h] + 0Ch, [1156h] the day + 3, [1141h] + 1). The world addresses
the dialogue table (DS:AA76h on, the save's block) and keeps the
conversation record (47A2h). Run k: a crafted change into each
handler's phase (25), the phase change's step (48), the phase 30h check
(40): all equal. Not modelled: the handlers that start a sequence
(phases 0Ch, 48h, 58h: the cutscene, the clock stopped), phase 64h's
(`loc_01f13`, since written: the place furthest down without an
attacker of yours, character 7 there), phase 1's start, the other entry
actions.

**The conversations' dialogue step** (2026-11-27): the player's talks go
through `loc_09472` (the speaker's lists), the cutscenes' op 2 and the
phase change through `loc_09761`; all reach the dialogue step
`loc_09f9e`, now checked at its entry. For a person (speaker below
10h) it adds the speaker's mood (`loc_094f3`: the flags, the time since
met, the attack's target noted as the place) and, after the entry, the
dialogue entry's hook ([227Eh], once). Actions written besides the phase
change's: the flag [47A5h] cleared (2), the talk's reward (8: Jessica's
charisma and reach, Stilgar's hook, the Harkonnen's place discovered),
Jessica's remark (0Fh). Not modelled, named: a sequence for the phase
(3), answers offered (4, 5), action 9, a scene's voice entry (0Ah), a
person shown on the map (0Dh), Duncan's reward and remark, a smuggler's
deal, Stilgar's hook (2CCFh), the troop told about (0Eh), Thufir's sums.

The world keeps of the sentence only its noted record (47E6h), and of the
conversation record all but the shown text's paging (47B4h, 47B8h: where
a long phrase continues, set by laying the text out in the font: display;
47B6h, which skips an entry's action while a phrase resumes, is kept).
The suite's monkey play: 192 dialogue steps checked, all equal (89 not
checked: the original's port giving up to the interpreter, 2 at actions
not modelled). Run k: 79 of 80; the one differs by display alone: the
portrait shown sets bit 80h of [47A4h], and the text box and the voice
part draw from `rand_masked`, the generator the rules draw from too. As
with the main loop's frames, the display consumes the random state: the
simulator is exact step by step given it, not the original's own draws.

**The cutscenes** (2026-11-27, `hand/native_seq.rs`): a story sequence
is started by `loc_01771` (phases 0Ch, 48h, 58h's handlers: the script's
address, one more playing, the clock stopped, the room and sky to go
back to) and played by the main loop, `loc_01707` running its script's
ops (a byte op from the table at CS:1475h, its arguments after it) on
while they chain (0, 4, 6) to one that waits (2 a line said by a
speaker, `loc_09761`; 0Ah the clock run to the evening with its time
steps; 0Ch a drawing; 0Eh, 10h speaker 0Fh's line), FFh ending (the room
and sky given back, the clock started). The scripts are game data in the
code segment: the world carries that region (`World::code`, CS:1200h,
500h bytes, from the machine or the EXE). The simulator plays a sequence
at once after the step that started it (the player clicking through).
Not modelled then: ops 12h (a transition into a scene), 14h and 16h (the
ending and the credits), op 8; all since written.

The original's `loc_01707` gives up to the interpreter at each call, so
its check is deferred (`world::deferrable`): the rules' world is kept
and compared at the piece's next entry, the random state the display
drew between fed. A live phase 48h on the day 23 save, clicked through
(a click every 3 s): every check equal, the sequence's 8 steps among
them, with the cutscene's lines, its 13 time steps run to the evening
and all their troops' days and jobs. Run k: the three changes into a
cutscene's phase equal (30 of 30 phase changes).

**The simulator's idle player** (2026-11-27, decided with the user: it
hears and leaves). The events waiting are told by the clock's step
(`loc_02b2a`, before each time step) to a player idle on the main screen
(no call, no sequence, no travel, from phase 14h, 32h ticks since the
last): `loc_02ad8` tells the next (its teller present; its place
described, the teller's sentence group 10h in mode 20h), then its scene
(`loc_03542`: the teller's events at the place dropped, `loc_02a51`;
the teller's talk started, `loc_093df`), which waits for the player. The
simulator's player hears the event and leaves the scene: one event
between two steps (`native_script::idle_player`). The telling and the
drops are checked at their entries (the suite: 15 drops; the
cross-check: 2 tellings, equal). Phase 14h's own idle start
(`loc_02ba1`: after 1000 ticks with no party, phase 15h) is not
modelled.

The game's end due ([46D9h], played by the main loop, `loc_00d8e`)
stops the simulation. Every value goes through the same screen (the
sentence BAh + it, the date set to day 365, nothing restoring it), so
[46D9h] is the ending, not a call: 3 dead of the Water of Life
(`loc_02ccf`, a charisma below 64h), 2 lost in the desert (`loc_04182`'s
countdown on the way), 4 caught arriving at a place with Harkonnen
troops and none of your attackers (`loc_0503c`), 6 the player's place
fallen (`loc_074b6`, `loc_01bec`), 7 the Emperor's (a demand four days
late, or a call waiting). The simulator names the ending. From the day 23 save the idle player is called at
day 26, from the day 13 save at day 16; from the day 1 save (no demands
yet) 2000 steps run.

**The acting player** (2026-11-27, decided with the user: a script, then
a policy, `hand/native_player.rs`). The game's player actions as native
primitives, each the game's own routine without its screens: `ship` (the
spice shipped to the Emperor, `loc_02566`: paid, rated against the
demand, the flags, the demand's next day), `job` (a troop's job,
`loc_06ad4`), `go` (a troop sent to a place, `loc_084a6`). A script
(`--sim-script FILE`: `DAY ship AMOUNT|demand`, `DAY job TROOP JOB`, `DAY
go TROOP PLACE`) runs each action at the first step of its day; the
built-in player (`--sim-policy`) pays each demand waiting (in full when
the spice allows) and sets troops awaiting orders mining. The shipment
is checked at its entry (`world::scene_draws`: its scene's frames and
voice draw from the random generators, so the random state is fed; the
rule's own draw still shows in the demand's day): run k's five crafted
shipments (full, short, double, tiny with flag 8, many demands) all
equal.

The built-in player keeps the games going: from the day 23 save to day
68, from day 13 to day 46, from day 9 to day 52, each ended by the
Emperor's call once the spice no longer pays a demand (the demands grow
by 150 each).

More actions (2026-11-27): `recruit TROOP` (`loc_066ce`: a troop joins,
the joined count raising phase 4Ch at [1178h], charisma, awaiting
orders, its place's first growth; run k's three recruitments equal),
`buy` (the smuggler met: `loc_02388` opens the deal, phase 3Ch, the
mood, the next kind in stock at its price; `loc_023e6` buys on credit,
the debts, the stock, the player's place's equipment; run k: 2 and 2
equal; the smuggler's talk reward opens the deal too). The `job` action
and the built-in player go through the orders menu (`loc_06a89`): the
job given unless the same, the order allowed, the troop's comment
(`loc_07bb9`: the troop described, `loc_031f6`, the story's troop
talked about and its phrases; speaker 0Fh's sentence 0Fh), whose
entries may forbid the order (action 2), the job and word 12h then given
back; allowed, a troop with an activity loses its harvester.
`describe_troop` is checked at its entry: the suite's 50 and run k's 8
equal; the orders menu's own calls give up to the interpreter (its
display), its parts checked apart. Recruiting and buying need the
player at the place: the script vouches for the visit, or travels.

**Travel** (2026-11-27, decided with the user: instant, the flight's
time not simulated; `hand/native_travel.rs`). `travel PLACE` runs the
arrival as `loc_03ff5` does once the flight reaches the place: the place
and the last place noted, the battle check (`loc_0503c`: the battle's
balance, the Harkonnen place, ending 4 when caught), the losses cleared,
the place discovered, its kind and number noted (visited for kinds 20h
up), the people moved on (`loc_02170`: to the place nearest them, a
room 2..12 by `loc_021fa`'s roll, their next state at place 1), the
party following (`loc_040c3`), room 1, and the room's scene
(`loc_02dbf`, `loc_035ad`: in the comm room the shipment its bearer
brings; each person here, `loc_03520`: its greeting `loc_096f1`, or its
waiting event `loc_02aaf` / `loc_02b00`, neither passing it over; its
events here dropped, the scene counted, its talk started). Checked at
their entries: the scene's persons 22 of 22 in the suite, the people
moved 1 and the battle check 4 in run k, all equal. Not modelled: the
night attack arriving at a Harkonnen place, the scene on the way. From
the day 23 save eight of twelve places end the game on arrival (their
Harkonnen troops), the other four take the player in.

The arrival also sets the place up as the panel `loc_02eb2` does
(`loc_02ec9`): the place noted ([47E6h], [11EDh], [11EFh]) and, unless
on the way, `loc_03090`: the dialogue reset, the visitors placed
(`loc_03127`: characters 0Ch..0Fh away, each troop of the place marked
in the room of its kind, `loc_0316e`: a Harkonnen one as the leader 0Ch,
one not yours as the troop told about 0Eh ([4756h]), yours in the slots
of 0Fh (4758h); in a palace the smuggler visited, `loc_02318`; the place
described), then the present bits [12h] and the first speaker. Checked
at their entries: `loc_03127` and `loc_03090` 108 of 108 each in the
suite. The visitors' slots (4756h..476Ch) are world extras; the
simulator's loader now starts every extra from the EXE's data segment
(the dialogue hook F66h among them) before its computed tables.

`room R` walks to room R of the place (`ui_click_move_room` at a place;
the exits' table at 13C4h is not in the world, so the script names the
room): a first visit noted, the talk's reason 1, the people of the room
left have their say (`loc_036d3`, each `loc_03520`; an entry may stop
the move), then reason 5 and the room entered (`loc_0405a`). The
game's autosaves on the way are not modelled.

`ask PERSON` presses the talk's button for a person here (`loc_090bd`'s
choice): out of the party asked to come (`loc_095e2`: allowed, the
person's sentence 5 (`loc_09f31`), whose entries may refuse; then the
party's bit 40h, its time stamped, [10h]); in it asked to leave
(`loc_09533`, sentence 6; Stilgar's case in phase 5Dh, `loc_01e01`);
the troop told about asked to join (`loc_095c1`: the talk's reason 2
with the Harkonnens' army ([0ACh]) at 1000 up and the quarter of 64h less [29h] above [36h], then as to
come; it joins, `loc_066ce`, the place's people listed again, troop
8E0h's motivation and [36h] 18h up, [476Ch]). The Harkonnen leader's
button (`loc_09584`) is not modelled. The button handlers are not
ported (the interpreter runs them): checked through their parts. From
the day 0 save, travelling to place 218h, room 2, `ask 14`: troop 967h
joins; at 234h troop 8E0h's leader refuses.

The built-in policy recruits too: once a day it flies to one of the
discovered places safe to arrive at (not the Harkonnens'; the battle
check skipping it, or no troops of either side) that has a troop not yet
anyone's, walks to that troop's room and asks it to join; the joined
troops are then set mining. From the day 0 save 2000 steps now run to
day 125 with an army of 398 (none before); from day 23 nothing is left
to recruit.

**Talking** (2026-11-28). `talk PERSON` is a click on a person here
(`loc_09215`: the handler in its record's word 4, the stubs at 92F2h:
`loc_093aa` with the person's number; the troop told about described
first): the talker, the speaker started (`loc_093df`) and the talk,
`loc_09472`: the speaker's record, [1Bh] 0, from the entry pending
([47BAh]) or the speaker's group ([47BEh]) the first entry said,
trying the groups up to the fourth; the entry after it left pending
(FFFFh after the last, action 6: the talk is over). The smuggler saying
nothing starts over in his first group, in mode 20h. `next` is a click
on the talk's text (the talk goes on from the entry pending). The native
entry search now gives back where its list goes on, as `loc_09f9e`
leaves SI. The leader's (0Ch) and the troop slots' (0Fh) talks are not
modelled. A simulated run first sets up the room the save is in, as the
game's drawing of it after loading does (the people present, the
visitors). Phase 1's start (`loc_0100b`, [100Bh] 1) is modelled. The
policy talks to everyone present once a day before its recruiting: from
the day 0 save the story moves on to phase 1 (it stayed at 0 before).
The bench's day 0 save is past the game's start-up step (`00B9h`, the
phase change twice: the list's first two entries are said), so the run
does not repeat it. The suite's 192 dialogue steps stay equal.

The policy also visits: once a day, after talking in each room of its
place that holds someone, it flies to a person out of the party at a
discovered, safe place, walks to their room and talks there. Duncan's
remark (action 0Fh, `loc_024a3`: before phase 10h bit 10h of [0FF7h];
later the talk's end, [0C0h], [0BFh] and the message 0Bh at [0BEh]'s
level, `loc_026da`) is modelled. From the day 0 save the story reaches
phase 2 and stops there: Stilgar's next-phase entry holds, but his
sietch (3D8h) is undiscovered. In the game a flight finds places on its
way (`loc_040f9`, with someone in the party: the 9x9 cells around the
position scanned, an undiscovered place whose phase has come and that
lies within the heading's cone discovered, the guide's remark); the
instant travel has no way to find them.

**The route traced** (2026-11-28, decided with the user: still instant,
but the flight's way walked). `travel` now first follows the straight
line from the player's map position to the place's, a point every 4
rows or 200h of x at most, and runs the encounter scan at each as the
flight's scene does (`loc_035ad`: a guide on a gauge [1152h], someone in
the party [10h]): `loc_040f9`'s 9 rows of 9 cells (the map rows by the
latitude table, `map_func`), each undiscovered place whose phase byte
(0Bh) has come and within 60h of the heading: the remark's phrases
([11F3h], [11F5h], [0E1h]), the talk's reason 3, the place discovered,
and the flight's course turned to it (`loc_04944` / `loc_04965`: the
target [11C5h], [11C8h] 0, the heading [11C7h], [11CCh] 80h). The
guide (`loc_0366f`) then says its remark (`loc_096d8`) and the player
dismisses it ([23h] 0). A place found on the way is where the flight
lands, as the game turns to it. Checked at `loc_040f9`'s entry with
crafted flights in run k (next to undiscovered places, four headings):
23 of 23 equal, ten of them discovering. Joining the party now gives a
gauge (`loc_09673`, as the talk's end `loc_09849` does; a third in the
party is not modelled), leaving takes it off (`loc_09655`). The policy
asks each person it talks with to come along while a gauge is free:
from the day 0 save a Fremen guide (4) joins on day 1. The story still
stops at phase 2: Stilgar's sietch's phase byte is 44h, so no flight
finds it before then (phase 44h's handler, `loc_01133`, discovers it).

`troop K` is a click on your troop in slot K here (character 0Fh,
`loc_0937e` / `loc_09381`: the slot talked of [476Ch], the troop's phase
64h in phases 60h..63h, `loc_01ebe`; the troop described, then the talk
as 0Fh). The policy talks to the troops in the room too, and its visits
include the places with troops of yours. Reading the next-phase entries
(action 0Bh) and their condition scripts: 1 to 2 is Leto's (two troops
joined), 2 to 3 a troop of yours talked to at place 250h (the place
talked about 0205h); from the day 0 save the policy now reaches phase 3
by day 125. No entry nor code takes phase 3 on (no set_game_phase of 4;
the lists' entries for phase 4 on need it), so phase 3's way out is
still to find, best on the running original.

**Phase 3's way out, found on the running original** (2026-12-01,
dune-remake's `tools/autoplay`, by input only; docs/autoplay-route.md
there): with a companion in the party, a flight from Carthag-Tuek to the
desert eastwards (the destination map clicked away from the markers)
has the companion spot a sietch ("It looks like a sietch, there on the
left", "GO TOWARDS THIS PLACE"): place 02A4h (kind 8, index 16). Its
chief, the stillsuit maker, gives the stillsuits; his entry raises the
phase 3 -> 4. The policy never discovers that sietch, since it only
travels between known places: a desert flight with its discovery is the
missing step. (2 -> 3 was confirmed there too: Carthag-Tuek's chief,
our troop, written at 1000:A21E.)

**Story stages unlocked as starting points** (2026-11-28). The script
action `phase PP` moves the story on artificially, each phase in turn
as the game reaches it: the phases it sets through `set_game_phase`
(10h, 30h, 3Ch, 4Ch, 50h, 60h, 64h: their handlers, discoveries,
sequences, people moved) that way, any other as action 0Bh does (one
up, the phase change's step, phase 1's start); a sequence a handler
starts plays at once. What the talks would have done on the way does
not follow (their other actions, the flags their conditions read, the
troops joined), so a stage unlocked is an approximation of a game there.
The policy now waits while a sequence plays or an ending is due. The
time step's revisit of a Harkonnen place (`loc_01bec`: its battle
checked again, an ending raised becomes 6) is modelled (the suite: 52 of
52 equal at its entry). From the day 0 save with `0 phase PP` and the
policy, 3000 steps (to day 187):

| unlocked | reached | | unlocked | reached |
|---|---|---|---|---|
| 0 | 3 | | 28h | 28h |
| 4 | 8 | | 30h | 30h |
| 8, 0Ch | 0Eh | | 38h | 3Ch |
| 10h | 12h | | 40h, 48h | the same |
| 18h | 20h | | 64h | 64h |
| 20h | 24h | | 50h, 58h, 60h, 68h | the end on day 2 (the player's place fell) |

The policy moves the story on from several unlocked stages by itself;
from 50h on the player ends up at a place the Harkonnen place check
holds and the revisit ends the game (why the place is held there is not
traced yet; most likely the late stages expect a world the story would
have built).

## Tools in place

| Tool | What it checks |
|---|---|
| `--rec shadow` (`REC_ONLY`, `REC_BUDGET`, `REC_SAMPLES`) | Each port's call against the original, from the same state. |
| `tools/lift/validate.sh` | All ports in two 10-minute games and the harness, plus `--rec on` screenshots. |
| `tools/lift/hashcmp.sh` | One game, plain emulation against `--rec on`, the whole memory every 10 s (`STATE_HASH=1`). |
| `OWN_COPY=1 REC_INPLACE=1 tools/lift/suite.sh check` | The ownership with a copy written through in the memory (the shadow check's way). Without `OWN_COPY` (the default of `--rec on`, the two suites above) the owned addresses hold CCh in the memory, so the seven games are equal only if nothing reads them but through their owners. |
| `tools/lift/viewcheck.sh` | The graphics tools (HD, trace, driver check, room capture) on day 23 with and without the copy: everything they write must be identical. |
| `tools/lift/suite.sh record\|check` | Seven games from the start and from the saves, against a stored reference (states, screens and a save written near the end). |
| `tools/lift/flags_used.py` | Which routines' returned flags any caller reads. |
| `tools/lift/add_table.py`, `drop_consts.py` | Not checks: add a table of one and route the ports' accesses to it; drop the globals left unused. |
| `tools/lift/dead_flag_ops.py` | Not a check: drop single flag operations whose flags no path shows (`--dry` lists them per port). |
| `tools/lift/merge_runs.py` | Not a check: merge back-to-back stretches of a port (`--dry` lists them). |
| `tools/lift/driver_flags.py` | Not a check: the flags each driver entry reads on entry (none). |
| `tools/lift/hoist_runs.py` | Not a check: hoist the stretch both arms of an `if` start with into one before it, its count the branch's (`c.run(A, if cond { n } else { m })`). |
| `tools/lift/name_results.py [--list] MODULE...` | Not a check: the named call returning a routine's CF/ZF answer as a `bool`, and its call sites rewritten to it (`--list`: the sites that read a result). |
| `tools/lift/fix_warnings.py` | Not a check: remove the imports and `code::` constants a rewrite left unused. |
| `tools/lift/name_regs.py [--list] MODULE...` | Not a check: the named call returning the registers a routine hands back as values, and its call sites rewritten to it (`--list`: the sites that read a register after a call). |
| `tools/lift/name_args.py [--list] MODULE...` | Not a check: the named call taking the registers a routine is handed as arguments, and its call sites rewritten to pass the values their `set_reg` lines held (`--list MODULE`: its routines, their docs and the registers their callers set right before). |
| `tools/lift/view_fields.py troop` (or `location`) | Not a check: a record field read or written raw (`c.byte(di.wrapping_add(0x0a))`) becomes the view's accessor (`Location(di).flags(&mut c)`) in ports whose doc names the register a troop or a location (DI also in the troops' jobs: "the location's"), where the local is bound once from the register; the view reads through the record cache, the memory its mirror (21 sites so far; the other ~500 raw reads are of records the docs don't type, or of fields without an accessor). |
| `tools/lift/shadow.sh [ENTRIES] [SECS]` | The shadow check of every port (or ENTRIES) in the suite's seven games, with per-entry counts. |
| `tools/lift/name_calls.py` | Not a check: regenerate `hand/entry.rs` (a constant per routine with a name: the port's, else the listing's label) and write `c.call(entry::NAME, ret)` / `c.jump(entry::NAME)` for the numbers, and `entry::NAME` for a routine handed as an argument (`run_for_each_troop`, `add_task`, `transition_drawn`, ...) (2106 sites, then 191 more: 125 calls to ports added since, 66 routine arguments; run again after adding or renaming ports). |
| `--save FILE` + event `T:load:1` | Real play from any point of the game (the test saves, Day 1 to 23). |
| event `T:save:N` | The game's state as it serialises it (`DUNE37SN.SAV` in the output folder). |

## The suite made clean (done)

`suite.sh check` first found two of the seven games different from plain
emulation (the random generator's state, from 100 s and 230 s). Four
causes, all in how Rust code met interrupts, none in what a port
computes:

1. **A hand port's `c.interp` (an INT or far call) ran its instruction
   without checking for an event due right then.** The generated code
   counts the INT in its block's check; the hand ports' `run` before it
   doesn't. `Ctx::interp` now checks first. (Day 1: a timer tick due at
   `int 33h` in `get_mouse_pos_etc` came after the mouse call instead of
   before it.)
2. **A port write that reschedules the devices, mid-block.** The plain
   run loop updates the devices before the next instruction; Rust code
   only at its next block start, so the update (and the time it computes
   the next event from) came a few instructions late. The lifter now
   starts a block after every `OUT` (and `POPF`, which can turn
   interrupts on), as it did after `STI`. (Loading: the sound driver's
   IRQ test loop ran one pass more.)
3. **`STI` in hand ports without its one-instruction hold** where the
   STI is the last instruction counted: `Ctx::sti` keeps the hold.
4. **`POPF` turning interrupts back on in hand ports** (`read_game_port`,
   E948h): the count now stops right after it, so a pending interrupt is
   taken there.

The suite also wasn't hermetic: the game reads and writes its saves in
the output folder, and saves left there by an earlier run changed the
next. Each case now starts from an empty folder.

Tools to find such a point: `TRACE_IRQ=INSN` (every interrupt taken,
every device update and idle skip, every sound port write, from that
instruction count on; diff a plain run with a `--rec on` one),
`STATE_FROM=SECONDS` with a small `--shot-every` and `NO_PNG=1`,
`STATE_DUMP=1`.

## The whole game (2026-12-27)

Until now no save went past day 23, so the late game (the attacks, the
endings, the last scenes) was only reached by the harness's random
calls, if at all. dune-remake's autoplay
(`tools/autoplay/walkthrough.py`, its `docs/walkthrough.md`) now plays
the game from the boot to the credits by input alone, 39 days, and
leaves for each of its 68 steps a snapshot of the machine and the
inputs that led there. `tools/lift/walk.py MODE` replays them here,
each step from the snapshot before it to its own, which the machine must
equal at the end: registers, all of memory, instruction count. The
steps run side by side, so the 21,924 s of game take about four minutes.

| MODE | What it does |
|---|---|
| `plain` | The interpreter alone: the recording holds on this machine. |
| `cov` | What the whole game runs (`cov-walk.txt`, merged into the lift's coverage). |
| `on`, `inplace` | The Rust code plays, the second with interrupts in place. |
| `shadow` | Every port's calls against the original (12 of each a step). |
| `native` | The native rules at every call. |
| `ported` | As `inplace`, with the live check below, and `unported.txt`: the instructions the game runs that no hand port accounts for. |
| `noint` | `--rec native` with the runner built without the interpreter. |
| `find` | For a step that differs: the moment the state parts from plain emulation's, narrowed in rounds, then the shadow check around it. |

Results (2026-12-27, all 68 steps):

| Check | Result |
|---|---|
| `ported` (in place, the live check on) | Every step equal, no difference on the way. Of 7,332 stretches run, 7,294 were compared with the original; the 38 others (in the decompression, the map's cell loops, the timer's calibration and the allocator; `unchecked.txt`) rest on the steps' ends. |
| The code the game runs | 16,805 instructions of seg000, 16,729 in hand ports; the other 76 are the start-up after the timer's calibration, and stretches counted at another address. |
| `native`, in place | 248,267 calls checked, all equal; 199 not compared (190 where the port gave up to the interpreter, 8 phrases left before their last page, 1 with a time step inside). |
| `native` | 243,952 checked, all equal; 4,398 not compared, most of them covered in place. |
| `noint` (no interpreter in the program) | Every step plays to its end. See below. |

**Without the interpreter.** Interrupts come at the ends of the generated
blocks there, so the runs end some instructions off. 31 steps end equal
all the same, 33 with equal memory a few instructions on or back, 4 with
other memory (25, 30, 35, 72). That is the game, not the code: plain
emulation with its speed off by 1 in 25,000 parts from the recording in
each of the eight steps tried, step 35 by as much (309,117 bytes; 309,029
without the interpreter). `--whole` plays all the inputs in one game; it
is no proof for `noint`, since the recorded clicks stop fitting once the
game has parted (one run ended at 10,347 s, the game left for DOS), but
it goes where the recording never does. It found the one place without
Rust code, 401Fh: the picture after Paul, lost in the desert, is brought
back (3723h). The address is a number put in BP for a routine that calls
BP; `listing_leaders.py` now finds these.

**The silent driver.** The walk's games name no sound card, and the game
then loads the same small driver, which does nothing, for the music and
for the sound. It had never been lifted: the suite's and the soak's games
name both cards (`ADP220 SBP2227`). A slot of the game's can now have
several lifted drivers (`dune_gen::drivers`), told apart by their code.

**What the walk never reaches** was called with chosen inputs instead
(`--call-with`, the state after the call from `STATE_HASH=1`), played
plain, with `--rec on` and in place: the desert's rescue, the Water of
Life at both charismas, the way out of the mirror, the menus' last
handlers, `5FB0h`: 16 calls, each equal in all three.

What the late game took:

- **The attack** (`hand/attack.rs`: troop job 6, 739Eh), **the scenes'
  steps** (`hand/scene_steps.rs`: the table at CS:1475h, a script's byte
  by byte), **the end** (`hand/ending.rs`: the last script's pictures,
  their fades, the credits), **the orders** (`hand/orders.rs`: the troop's
  menu, its jobs, its equipment, its moves, the clicks on the map) and
  **the communicator's messages** (`hand/comm.rs`). The keyboard's
  interrupt handler (`irq::keyboard_callback`, EFE7h) is a port now too.
- **The menus' handlers.** A click on a menu's entry jumps to its handler
  through a register (D451h), so no direct call names them, and many
  were still generated: the talk with each character, asking one to come
  or stay, the flight skipped to its end, waiting for the evening.
- **[46D9h] is how the game has ended** (`g::GAME_ENDING`), not a caller on
  the communicator, as the ports had it. The walk shows the screen it
  opens to be the game over's (`show_game_over`, 0D8Eh). Ending 3 is new:
  dead of the Water of Life, when Stilgar's offer is taken with a charisma
  below 64h (`water_of_life`, 2CCFh).

What went wrong on the way, and the rule each gives:

- **A word an interrupt writes, read in mid-stretch** (the tick [0CE7Ah],
  the BIOS clock, the video's buffers while it reads ahead): in place, the
  interrupt due later in the stretch has not come yet, so the value is
  the right one only if the read is the stretch's last instruction. Such
  stretches are split there.
- **Equal at the end does not mean equal on the way.** The main loop waits
  for the next tick, and the wait takes up a few instructions too many or
  too few: a port with a wrong count can play the whole game to the same
  end. And the shadow check gives up at a wait the interrupts end, so
  what a port does after one was only ever checked by such ends. Most of
  the menus' handlers are of this kind (they show a phrase, then go on).
  `REC_LIVE=N` closes the hole: while a port plays the game, the original
  is stepped beside it, over the first N runs of each stretch, on a scratch
  CPU with its writes kept aside; at the port's next boundary CS:IP, the
  registers and flags read later, and what was written must be the
  original's (`Machine::live_check`). Put to the proof with a count wrong
  by two (`order_move`, found by a shadow run with a long budget): the
  step still ended equal, and the check named the stretch.
- **`repne scasw` counts an instruction for each word it looks at.** One
  port counted the instruction alone (964Fh, "come with me"). `on` played
  the whole game equal all the same; `inplace` ended 24 steps one or two
  instructions off, and `find` led to the address.
- **A handler nothing reaches is assumed to have all its flags read, and
  so is all it calls.** Registering one (931Fh) took 250 routines out of
  the flags table. Its site belongs in `flags_used.py`'s list of call
  tables.


**The native rules' check, rewritten.** The rules used to run before the
original, on the world as it stood, with the display's random draws fed
at the end. Over the whole game that gave false differences. Now the
world is kept, the original runs, and the rules run on the kept world
afterwards (`world::Pending`), with what the display did meanwhile known:

- Each random draw the display makes (the blinking, the text box, the
  voice's lips) is logged with the seed before and after it, and the rules'
  own draws take it exactly where the seed stands there
  (`World::rand` and its like).
- A phrase the player clicks away before its last page is compared at the
  page it had reached, and said so in the count.
- What only the display uses is left out by name (`DISPLAY_BYTES`): the
  head's step, the line's state bits, the map mode's bit 40h, the sky.

It showed rules wrong or missing, since written: the room drawn on
the way into and out of a story sequence and after a shipment (its
visitors placed, the dialogue reset), the ending's steps 12h and 14h, a
new line clearing the phrase to go on with, and the regions unmarked
(`loc_05584`). The simulator still leaves those marks waiting: the
region table is a resource (3Ah), not in its world.

**Still not modelled**, and not reached by the won game: arriving at a
Harkonnen place by night (the attack from outside), the scene shown on
the way of a travel, the Harkonnen leader's talk button, a third in the
party's gauge. The other reasons a rule gives up (`world::nm`) are guards
against broken tables.

## What is left of the exact ports

- `loc_01566` and `loc_0491c`, long out of the table because no run
  reached them, are in it: the whole game does (the ending's fades, step
  72; steps 22 and 24).
- `map_click_pick` (81ECh, the map's click handler set through a
  register): in the table, but never compared. Of the suite's games only
  day13 reaches it (4 times, 2 sampled), and eight more seeds from that
  save reach it no more; the calls it gets run the whole chain behind a
  map click (resource, troop set out, screen pop) and end in a bail.
  Checked since 2026-11-23 by `validate.sh`'s run `e`. That run scripts
  the clicks (no monkey) on the day13 save: SEE DUNE MAP, a troop, MOVE
  TROOP, a sietch on the small map. `map_click_pick` and `move_troop_to`
  (82DAh) verify equal there.
- The flight room: run `f` of `validate.sh` (2026-11-23) flies from the
  same save. It clicks SEE DUNE MAP, TAKE AN ORNITHOPTER, a sietch on
  the cockpit's map, then SKIP TO DESTINATION, and calls the flight
  ports each. `draw_flight_room` (37F4h), `redraw_flight_room` (4ABEh)
  and `say_entry_mask_20` (9F8Bh) are checked there, and the scene's
  record (3551h) and the answer offers (A244h, A248h) are reached.
  Never checked: 11, down from 17.
- `start_script_at_si` (13C8h) is left out of run `f`. Called each, it
  reaches the start-up's own writes into the code segment (the PIT,
  EFDDh), like `parse_command_line`: the harness's (counted apart since
  2026-11-24, see below).
- Every call checked, not 20 (2026-11-23): run `f` with `REC_BUDGET`
  2e9 and `REC_SAMPLES` raised found two wrong ports the default check
  had passed. `message_subject` (4586h) took 0 as the subject near a
  shown place (14,910 of 70,351 calls); `play_wormsuit_video` (0E77h)
  ended in a jump to the other `ui_head_animate_down` (1803h, not 181Eh:
  two labels share the name). A bisect over `REC_HAND_SKIP` found the
  first; `REC_DEBUG` (the service's CS:IP and stack at a mismatch) the
  second. `tools/lift/audit_calls.py` checks every call and tail jump of
  the ports against the listing, the XREF picking between shared names;
  it finds nothing else.
- Run `g` of `validate.sh` calls `play_game_over_video` (0E66h) and
  `play_wormsuit_video` (0E77h) once each, 20 s a call, `REC_BUDGET`
  raised: both equal (with interpreted parts). Never checked: 9. With
  `REC_SAMPLES` 20000 (and `REC_FROM` 68 on the save), runs `a`, `b`,
  `e`, `f` show no difference.
- Runs `h` and `i` (2026-11-23). `h` takes the day23 save out of the
  palace and flies from the room (TAKE AN ORNITHOPTER, a sietch, SKIP TO
  DESTINATION): the landing reaches `play_sal_scene` (488Ah), equal with
  interpreted parts. `i` asks Chani to stay and back (STAY HERE twice):
  `say_entry_mask_20` (9F8Bh) checked twice. Never checked: 7. Left:
  `start`, `play_intro`, `game_loop` (they never return), 0E6Ch, C8FBh
  (videos), 13C8h (skipped, as above), and `play_chapter_video` (B1EEh).
  B1EEh has no caller in the code: it is the handler of the book's
  top-left element (DS:1C28h, its rectangle 0,4..28h,2Eh), live only
  when the chapter has a video ([243Eh], from the table at 2426h by the
  chapter's entry, B254h). The book opens from the frieze's element
  1B10h (18h,9Bh..45h,B0h); none of the six saves is at a chapter with a
  video, so it stays unchecked.
- No differences left (2026-11-24). The five that stayed in every
  validation (`SAL_polygon` 3BE9h, `swap_byte_arrays` 99B2h, 9BACh,
  `hnm_decode_typed_chunk_video_to_bp` CCF4h, `parse_command_line`
  E4ADh) came only from the harness's random calls (runs `a`, `b`), and
  each was marked: the original wrote into code (its own or a driver's)
  or began with a driver's code not the lifted one, so it ran other code
  than the Rust version follows. Such a call that differs is now counted
  apart (`ShadowStats::foreign`, the report's `rec foreign:` lines, the
  TSV's `foreign` and `first_foreign` columns, and the summary's "with
  harness calls running other code than the lifted"), not as a
  difference. A difference with no such mark still counts. The summary:
  0 with differences, 5 with such harness calls.
- Run `j` (2026-11-24): calls with chosen inputs (`--call-with
  ENTRY:REG=hex:[addr]=hex;...`, in `callall`), from the main-loop top
  of the day23 save, for the ports no save reaches: 0E6Ch with video 0Dh
  (as the load does, 0E51h), C8FBh with video 0Dh and the SAL scene's
  callback C4CDh (48DDh), `play_chapter_video` (B1EEh) with chapter
  video 19h at [243Eh] (the whole video, 110 s), and 13C8h with SI 1322h.
  13C8h is not the intro's: it is opcode 0 of the scene scripts (the
  handler table at 1475h, dispatched at 1731h; scripts start at 1771h,
  as the events at 102Fh and 1139h do with CS:1321h and 1313h); 1321h
  begins with opcode 0. All four equal (13C8h all in Rust, the videos
  with interpreted parts at the frame wait). Never checked: 3, `start`,
  `play_intro`, `game_loop`, which never return. Never ran to the end:
  12 (the three and the 9 below); the three videos never ran to the end
  either, but the count leaves out ports with skipped calls (counting
  every port with no call run all in Rust gives 45, mostly long calls
  over the budget). `STEPS="d j" validate.sh TAG` runs only those runs
  (each a few minutes, for when a whole check can't run at once), then
  the summary over all of the tag's runs.
- Never ran to the end: 14 (12 after run `j`), the never-checked ones without skips and 9
  that always bail, all at wait loops. With `REC_TRACE_BAIL=all` the
  bails are interrupts landing in the frame wait (E398h, in
  `wait_processing_frame_tasks`) and in the fade's loop (D2A4h..D2B1h,
  `fade_panel`): `ship_spice_to_emperor` (2566h), `play_sal_scene`,
  `settings_ui_draw`, `leave_and_fade`, `unwind_and_fade`, C8C1h and
  E3A0h itself; the two XMS calls go out to the driver. A shadow replay can't finish these with
  the clock's interrupts in them; the interpreted parts are equal.
- `exit_with_error`, `out_of_memory_error`: they end the program; no check
  can follow them. Leave them generated.
- The XMS routines (`xms_memory_func_1`, `initialize_himem_sys`,
  `xms_move_memory`), `reset_keyboard`, `clear_and_retry`: no run with
  the emulator's setup reaches them (not in any coverage file). Port them
  only together with a run that does.
- About 50 entries without a label in the listing: they start in the
  middle of an instruction or a routine, and only the harness reaches
  them. Leave them generated.

## Names for the ports named by their address (2026-11-19)

263 ports still had an address in their name (`sub_0737`, `place_7c02`,
`nearness_e1cb`, ...). 261 of them now say what they do, read from the
listing and the ports (the two others, `leave_and_fade` and
`unwind_and_fade`, only looked like addresses). Some of what that settled:

- `set_game_phase`'s table at 11E7h: each word serves two phases, 4k and
  4k + 1 (BX = phase >> 1); its handlers are `on_phase_XX` (XX the
  first of the two, hex), `on_phase_01` the one `next_phase_unless_done`
  calls at phase 1.
- The keyboard cursor's eight scorers (the table at DFA7h, indexed by
  the signs of DL and BL) are `nearness_right` ... `nearness_down_right`.
- [47A5h] is a go-ahead for an action the scripts are asked about
  (`allow_scripted_action`, `forbid_scripted_action`,
  `is_scripted_action_allowed`): set to FFh before, cleared or set to 80h
  by the scripts.
- Bit 80h of a troop's byte 10h marks a Harkonnen troop (the tallies add
  those to the Harkonnen strength): `lose_harkonnen_troop`,
  `raid_garrison_harkonnen_troop`, `grow_harkonnen_troops`, ...
- The intro's stills are named by their picture (`intro_still_56`, ...),
  the music's playlist at 37FAh (`shuffle_music_playlist`), the driver's
  function at 397Dh a fade (`fade_out_music`).

About 30 of the names are guesses from the code's shape (a troop bit
moved, a list selected) where the game meaning is still open; their doc
comments say what the code does. Still unclear: [1152h], named
`SPEAKER_SLOTS`, which `pick_one_of_two_speakers` uses as a speaker pick, and
[1B0Ch] (`draw_panel_button_frame`).

## Names for the memory the ports read by number (2026-11-19)

The calls and jumps name their targets (`hand/entry.rs`, generated by
`tools/lift/name_calls.py`), and the 243 data addresses the ports still
read or wrote by number (538 sites) are named in `globals.rs` (the last
section, "Named from the ports' raw accesses"), read from the listing
(its `seg001` part gives the data segment's first values, which show
the records' layouts) and the ports. What came out of it:

- The 0Ah-byte boxes are a rect, an outline colour and a fill colour
  (byte 9): `CAPTION_FRAME` 1668h, `PLACE_PANEL` 18E9h,
  `PLACE_PICTURE_BOX` 18F3h, `SKILLS_BOX` 1936h, `EQUIPMENT_BARS_BOX` 1940h,
  `ENDING_FRAME` 2254h.
- 13C4h is a word table of the rooms' lists (5 bytes an entry: the
  label's phrase and four button codes, bit 80h of a code = off): the
  phase handlers that clear bit 80h of [122Eh], [1245h], [1259h] turn
  palace rooms' buttons on (`PALACE_ROOM_n_BUTTON_m`).
- 4710h is the place view's inner box (left, top, right, bottom,
  `PLACE_BOX`), seeded from the map point [11C1h]; 4749h-474Fh the map
  pointer's box, 485Eh-487Ch the scrolling scene's record.
- The keyboard handler keeps each key's state at CE81h + scan code: CE9Dh
  Enter, CE9Eh Ctrl, CEBAh Space (they work as the mouse's buttons);
  `KEY_P_STATUS` (CE9Ah) is P in the same table.
- [D834h] is the area to redraw (`DIRTY_RECT`, was `RECT_D834`); 1AFEh
  the first frieze side's sprite word (`FRIEZE_LEFT_SPRITE`, was
  `WORD_1AFE`).
- D818h-D81Ch are scratch words several routines share (the map's span
  walks, `gfx_zero_block`, `location_balance`).

Settled from all their uses in the listing: [28E7h] is `TALK_MODE`
(was `VOICE_LANGUAGE`; dialogue.rs had it as `MAP_SCREEN`, panels.rs as
`SETTINGS_SECOND_BUTTON`): 0, 1 or 2, the settings' choice - 8, 2 set at
the start for the languages 0 and 3, 1 in the intro and on the map, no
text box with 0. [1152h]/[1153h] are `SPEAKER_SLOTS` (was `BOOK_PAGE`;
dialogue.rs's `GAUGES`): the two people the frieze shows with their
gauges (sprite 41h + the character, FFh none). dialogue.rs's own
`BOOK_PAGE` (11BFh) was `g::BOOK_POSITION`. [122Ah] is `PALACE_ROOM_2_LABEL` (was
`COUNTER_122A`).

The last doubts, settled from all their uses in the listing:

- [4948h] is `LATITUDE_TABLE` (was `TRIG_TABLE`): resource BAh
  (`TABLAT`, 18Ch words byte-swapped when loaded at 00D3h), 8-byte rows
  the globe's drawing reads; its lookup B5A0h is `latitude_lookup` (was
  `trig_lookup`).
- [4C60h] is `SCRATCH_BUFFER` (was `GLOBE_MAP`): many screens load into
  or build in it (the globe's map, resource 92h; the skill needs on the
  map; polygons; the text box's background; 900Bh clears 5960h words).
  troops.rs keeps `SPARE_EQUIPMENT_COPY` as an alias of it.
- [1B8Eh] is `PANEL_BUTTONS` (the panel's 6 UI elements, was screens.rs's
  `BUTTONS`); [1B9Ch] is `ARROW_CURSOR_BUTTONS` (was
  `UI_ELEMENTS_BY_CURSOR`): buttons 1 to 4, one per arrow cursor image.
- [0FD8h] is `CHARACTERS` (was `BYTE_0FD8`; troops.rs's `RECORDS_FD8`),
  [0FDBh] `CHARACTER_0_LOCATION` (was `FLAG_0FDB`); `loc_01d66` is
  `fix_character_rooms` (was `refresh_records_fd8`): a character at a
  location whose kind changed, or in a room past the kind's last, goes to
  room 1.
- The locals that were the same memory now use the global:
  `EIGHT_POINTS_ON` is `g::MAP_POINTER_BOX` (its left is 0 while the
  pointer is outside the view), `REDRAWING` `g::SKIP_BOX_RESTORE`,
  `FIRST_400` `g::ATTACK_TARGET` (the location attacked is the one with
  a troop of bit 400h), `SHOWN_LIST` / `SHOWN_INDEX`
  `g::CHARACTER_15_TROOPS` / `g::CHARACTER_15_SLOT`.

The local `KEYS_GLIDE` (cursor.rs) is `g::KEY_CTRL`, `POINT_4710` (map.rs)
`PLACE_BOX`; the other module-local constants that were the same memory
under the same or a weaker name use the global too (`SHOWN_TROOP`,
`MAP_BOX`, the glide fields, the troops' tick words, ...).
