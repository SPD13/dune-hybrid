//! The game's state with no machine: the native mode's world (Stage C of
//! `docs/readable-port-plan.md`).
//!
//! A [`World`] is what a save keeps (the blocks of
//! [`SaveImage`](super::save_file::SaveImage): the story block DS:0-1260h,
//! the dialogue table, the book, the map's cells' states) and the three
//! random generators' seeds, which the save doesn't keep. The native rules
//! (`hand/native_day.rs`, ...) run on it directly: no registers, no
//! instruction counts, no 8086 frame; the typed records are read and
//! written through their views' byte layouts ([`World::get`],
//! [`World::set`]).
//!
//! The check (`NATIVE_CHECK=1`): where the original is about to run a
//! piece the native rules cover, the world is taken from the machine and
//! the rules run on it; when the original's piece returns, the machine's
//! world must equal the rules' ([`World::differences`]). The runner
//! prints `native: ...` with the counts.

use super::record_table::{Single, Which};
use super::save_file::SaveImage;
use super::globals as g;
use pc::Machine;

/// A location record's fields.
pub mod place {
    pub const SIZE: u16 = 0x1c;
    pub const FIRST: u16 = 0x100;
    pub const NAME_FIRST: u16 = 0;
    pub const KIND: u16 = 8;
    pub const FIRST_TROOP: u16 = 9;
    pub const FLAGS: u16 = 0x0a;
    pub const RADIUS: u16 = 0x0b;
    pub const MAP_REGION: u16 = 0x10;
    pub const SPICE: u16 = 0x12;
    pub const EQUIPMENT: u16 = 0x14;
}

/// A troop record's fields.
pub mod troop {
    pub const SIZE: u16 = 0x1b;
    pub const FIRST: u16 = 0x8aa;
    pub const ID: u16 = 0;
    pub const NEXT: u16 = 1;
    pub const STATE: u16 = 3;
    pub const LOCATION: u16 = 4;
    pub const CHANGED_AT: u16 = 0x0a;
    pub const RATE: u16 = 0x0c;
    pub const WORD_0E: u16 = 0x0e;
    pub const BYTE_10: u16 = 0x10;
    pub const WORD_10: u16 = 0x10;
    pub const WORD_12: u16 = 0x12;
    pub const BYTE_12: u16 = 0x12;
    pub const DAY: u16 = 0x14;
    pub const MOTIVATION: u16 = 0x15;
    pub const SKILLS: u16 = 0x16;
    pub const EQUIPMENT: u16 = 0x19;
    pub const SIZE_FIELD: u16 = 0x1a;
}

/// The planet's growth seed in the code segment (`loc_065b6`'s word).
pub const GROWTH_SEED: u16 = 0x65b4;

/// The story block's end: a walk past it is beyond what the rules model.
pub const STORY_END: u16 = 0x1261;

/// The state the native rules run on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct World {
    pub save: SaveImage,
    /// [`g::RAND_SEED`] (D826h): `rand`'s.
    pub rand_seed: u16,
    /// [`g::RAND_MASKED_SEED`] (D824h): `rand_masked`'s.
    pub rand_masked_seed: u16,
    /// [`g::RAND_BELOW_SEED`] (D828h): `rand_below`'s.
    pub rand_below_seed: u16,
    /// The bytes of [`EXTRAS`], in order: the time step's state outside
    /// the story block (not saved).
    pub extras: Vec<u8>,
    /// The planet's growth seed, a word of the code (CS:65B4h, not saved).
    pub growth_seed: u16,
    /// The check's: the display's draws the rules have not come to yet
    /// ([`Draw`]). Empty in a simulator.
    pub display: Vec<Draw>,
    /// The condition scripts (CONDIT.HSQ where [AA72h] points: read-only).
    pub conditions: std::sync::Arc<Conditions>,
    /// The code segment's region the sequences' scripts are in
    /// ([`CODE_AT`], [`CODE_LEN`] bytes: read-only game data).
    pub code: std::sync::Arc<Vec<u8>>,
    /// The map's cells, whole (the resource's bytes: the terrain and the
    /// marks the drawing uses, bits 4..5 the state the save keeps). The
    /// rules read and write these; `save.map` is their states as loaded.
    pub cells: Vec<u8>,
}

/// The condition scripts' resource as loaded: `base` its offset in its
/// segment (the table's, [AA72h]), `bytes` from there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Conditions {
    pub base: u16,
    pub bytes: Vec<u8>,
}

/// The code region the world carries (the sequences' scripts).
pub const CODE_AT: u16 = 0x1200;
pub const CODE_LEN: usize = 0x500;

thread_local! {
    static CODE: std::cell::RefCell<Option<std::sync::Arc<Vec<u8>>>> = const { std::cell::RefCell::new(None) };
}

/// The machine's code region (read once).
fn code_of(m: &Machine) -> std::sync::Arc<Vec<u8>> {
    CODE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(v) = c.as_ref() {
            return v.clone();
        }
        let at = ((pc::LOAD_SEG as u32) << 4) + CODE_AT as u32;
        let v = std::sync::Arc::new((0..CODE_LEN as u32).map(|k| m.hw.peek(at + k)).collect::<Vec<u8>>());
        *c = Some(v.clone());
        v
    })
}

/// CONDIT.HSQ's size unpacked.
pub const CONDIT_LEN: usize = 0x2a9b;

thread_local! {
    static CONDIT: std::cell::RefCell<Option<((u16, u16), std::sync::Arc<Conditions>)>> = const { std::cell::RefCell::new(None) };
}

/// The machine's condition scripts (read once for where they are).
fn conditions_of(m: &Machine) -> std::sync::Arc<Conditions> {
    let (base, seg) = (peek_word(m, g::CONDITIONS), peek_word(m, g::CONDITIONS + 2));
    CONDIT.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, v)) = c.as_ref()
            && *k == (seg, base)
        {
            return v.clone();
        }
        let at = (seg as u32) << 4;
        let bytes = (0..CONDIT_LEN as u32).map(|k| m.hw.peek(at + ((base as u32 + k) & 0xffff))).collect();
        let v = std::sync::Arc::new(Conditions { base, bytes });
        *c = Some(((seg, base), v.clone()));
        v
    })
}

/// The memory outside the story block the rules read and write, by
/// offset and length: the day changed, the conversation record, the
/// sentence's noted record, the sequence record, the clock's stops, the
/// sky shown, the answers' mode, the talk's mode, the visitors' troops
/// (4756h..476Ch), the map view's mode, the dialogue entry's hook, the
/// clock's steps waiting, the
/// comm's caller, the trail's pattern, the
/// map's latitude table and its
/// rows' base (tables of the game's), a place's spare equipment, the
/// steps' scales by row (a table of the game's), the spice's tenths, the
/// tick's recheck and location, the troop selected on the map, the troop
/// shown.
pub const EXTRAS: [(u16, u16); 25] = [
    (g::DAY_CHANGED, 1),
    // The conversation record but the shown text's paging (47B4h, 47B8h).
    (0x47a2, 0x12),
    (0x47b6, 2),
    (0x47ba, 0x0c),
    (g::NOTED_RECORD, 2),
    (0x46eb, 1),
    (g::DIALOGUE_ENTRY_HOOK, 2),
    (0x4774, 8),
    (0x2788, 1),
    (0x46e0, 1),
    (g::ANSWER_MODE, 1),
    (g::TALK_MODE, 1),
    (g::CHARACTER_14_TROOP, 0x17),
    (0x46dd, 1),
    (g::GAME_ENDING, 1),
    (g::MOVE_TRAIL_PATTERN, 1),
    (g::LATITUDE_TABLE, 0x318),
    (0xdcfe, 2),
    (g::LOCATION_SPARE_EQUIPMENT, 7),
    (0x4880, 0xc6),
    (0x46e1, 2),
    (g::TROOPS_TICK_RECHECK, 1),
    (g::TICK_LOCATION, 2),
    (0x46ef, 2),
    (g::SHOWN_TROOP, 1),
];

/// Where `off` is kept in [`World::extras`].
fn extra(off: u16) -> usize {
    let mut k = 0;
    for (at, len) in EXTRAS {
        if off >= at && off < at + len {
            return k + (off - at) as usize;
        }
        k += len as usize;
    }
    panic!("the world has no byte DS:{off:04x}")
}

fn ds(off: u16) -> u32 {
    ((g::GAME_DS as u32) << 4) + off as u32
}

fn peek_word(m: &Machine, off: u16) -> u16 {
    m.hw.peek(ds(off)) as u16 | (m.hw.peek(ds(off) + 1) as u16) << 8
}

impl World {
    /// The machine's world (the owners' bytes, as the bus serves them).
    pub fn from_machine(m: &Machine) -> World {
        World {
            save: SaveImage::from_machine(m),
            rand_seed: peek_word(m, g::RAND_SEED),
            rand_masked_seed: peek_word(m, g::RAND_MASKED_SEED),
            rand_below_seed: peek_word(m, g::RAND_BELOW_SEED),
            extras: EXTRAS.iter().flat_map(|&(at, len)| (0..len).map(move |k| m.hw.peek(ds(at + k)))).collect(),
            conditions: conditions_of(m),
            code: code_of(m),
            cells: match super::map_cells::get(m) {
                Some(mc) => (0..super::map_cells::CELLS).map(|i| mc.cell(i)).collect(),
                None => {
                    let seg = m.hw.peek(ds(g::MAP_GFX_SEGMENT)) as u32 | (m.hw.peek(ds(g::MAP_GFX_SEGMENT) + 1) as u32) << 8;
                    (0..super::map_cells::CELLS as u32).map(|i| m.hw.peek((seg << 4) + i)).collect()
                }
            },
            display: Vec::new(),
            growth_seed: {
                let cs = ((pc::LOAD_SEG as u32) << 4) + GROWTH_SEED as u32;
                m.hw.peek(cs) as u16 | (m.hw.peek(cs + 1) as u16) << 8
            },
        }
    }

    /// Byte `off` of the story block (DS:0-1260h), the dialogue table
    /// (DS:AA76h on) or [`EXTRAS`].
    pub fn byte(&self, off: u16) -> u8 {
        if let Some(&v) = self.save.story.get(off as usize) {
            return v;
        }
        if let Some(&v) = off.checked_sub(super::dialogue_table::AT).and_then(|k| self.save.dialogue.get(k as usize)) {
            return v;
        }
        self.extras[extra(off)]
    }
    pub fn set_byte(&mut self, off: u16, v: u8) {
        if let Some(b) = self.save.story.get_mut(off as usize) {
            *b = v;
            return;
        }
        if let Some(b) = off.checked_sub(super::dialogue_table::AT).and_then(|k| self.save.dialogue.get_mut(k as usize)) {
            *b = v;
            return;
        }
        self.extras[extra(off)] = v;
    }
    /// Word `off` of the story block.
    pub fn word(&self, off: u16) -> u16 {
        self.byte(off) as u16 | (self.byte(off + 1) as u16) << 8
    }
    pub fn set_word(&mut self, off: u16, v: u16) {
        self.set_byte(off, v as u8);
        self.set_byte(off + 1, (v >> 8) as u8);
    }

    /// Byte `o` of the code segment's region ([`CODE_AT`]; `None` outside
    /// it).
    pub fn code_byte(&self, o: u16) -> Option<u8> {
        self.code.get(o.wrapping_sub(CODE_AT) as usize).copied()
    }

    /// Byte `o` of the condition scripts' segment (`None` outside the
    /// resource).
    pub fn condit(&self, o: u16) -> Option<u8> {
        self.conditions.bytes.get(o.wrapping_sub(self.conditions.base) as usize).copied()
    }

    /// Map cell `o`'s byte (its state in bits 4..5: 0, 10h, 20h, 30h); 0
    /// past the map.
    pub fn cell(&self, o: u16) -> u8 {
        self.cells.get(o as usize).copied().unwrap_or(0)
    }
    /// Map cell `o`'s byte set (past the map: the original writes the
    /// segment's other data there, not the world's).
    pub fn set_cell(&mut self, o: u16, v: u8) {
        if let Some(b) = self.cells.get_mut(o as usize) {
            *b = v;
        }
    }
    /// The save's packed map states from the cells (`MapCells::packed`'s
    /// layout: four to a byte, the first in the top bits).
    pub fn packed_map(&self) -> Vec<u8> {
        self.cells.chunks(4).map(|q| q.iter().fold(0u8, |b, &c| b << 2 | (c >> 4 & 3))).collect()
    }

    /// The game time ([2]).
    pub fn time(&self) -> u16 {
        self.word(2)
    }

    /// Record `i` of `T`'s table.
    pub(super) fn nth<T: Single>(&self, i: usize) -> T {
        let w = T::WHICH;
        let at = w.base() as usize + i * w.size() as usize;
        T::from_bytes(&self.save.story[at..at + w.size() as usize])
    }
    pub(super) fn set_nth<T: Single>(&mut self, i: usize, t: T) {
        let w = T::WHICH;
        let at = w.base() as usize + i * w.size() as usize;
        let b = t.to_bytes();
        self.save.story[at..at + w.size() as usize].copy_from_slice(&b[..w.size() as usize]);
    }
    /// The one record of `T`'s table.
    pub(super) fn get<T: Single>(&self) -> T {
        self.nth(0)
    }
    pub(super) fn update<T: Single>(&mut self, f: impl FnOnce(&mut T)) {
        let mut t = self.get();
        f(&mut t);
        self.set_nth(0, t);
    }

    /// The display's draws from generator `which` that come before the
    /// rules' next one: those made at the seed it now has ([`Draw`]).
    fn display_draws(&mut self, which: u8) {
        while let Some(k) = self.display.iter().position(|d| d.which == which) {
            let seed = match which {
                0 => &mut self.rand_seed,
                1 => &mut self.rand_masked_seed,
                _ => &mut self.rand_below_seed,
            };
            if *seed != self.display[k].before {
                return;
            }
            *seed = self.display[k].after;
            self.display.remove(k);
        }
    }

    /// `rand` (E3CCh): the next random word.
    pub fn rand(&mut self) -> u16 {
        self.display_draws(0);
        let p = self.rand_seed as u32 * 0xcbd1;
        self.rand_seed = (p as u16).wrapping_add(1);
        ((p >> 16) as u16 & 0xff) << 8 | self.rand_seed >> 8
    }

    /// `rand_masked` (E3B7h): the second generator's word (factor E56Dh)
    /// ANDed with `mask`.
    pub fn rand_masked(&mut self, mask: u16) -> u16 {
        self.display_draws(1);
        let p = self.rand_masked_seed as u32 * 0xe56d;
        self.rand_masked_seed = (p as u16).wrapping_add(1);
        (((p >> 16) as u16 & 0xff) << 8 | self.rand_masked_seed >> 8) & mask
    }

    /// `rand_below` (E3DFh): a random number 0..=`max`.
    pub fn rand_below(&mut self, max: u16) -> u16 {
        if max == 0 {
            return 0;
        }
        self.display_draws(2);
        let bits = 16 - max.leading_zeros();
        let mask = (0xffffu32 << bits) as u16 ^ 0xffff;
        loop {
            let p = self.rand_below_seed as u32 * 0xcbd1;
            self.rand_below_seed = (p as u16).wrapping_add(1);
            let v = (((p >> 16) as u16 & 0xff) << 8 | self.rand_below_seed >> 8) & mask;
            if v <= max {
                return v;
            }
        }
    }

    /// Where `self` and `other` differ, by table and field offset (at most
    /// `most` of them).
    pub fn differences(&self, other: &World, most: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut add = |s: String| {
            if out.len() < most {
                out.push(s);
            }
        };
        if self.save.day != other.save.day {
            add(format!("day {:04x} vs {:04x}", self.save.day, other.save.day));
        }
        for (name, a, b) in [
            ("rand seed", self.rand_seed, other.rand_seed),
            ("rand_masked seed", self.rand_masked_seed, other.rand_masked_seed),
            ("rand_below seed", self.rand_below_seed, other.rand_below_seed),
            ("growth seed", self.growth_seed, other.growth_seed),
        ] {
            if a != b {
                add(format!("{name} {a:04x} vs {b:04x}"));
            }
        }
        for (k, (a, b)) in self.save.story.iter().zip(&other.save.story).enumerate() {
            if a != b && !DISPLAY_BYTES.contains(&(k as u16)) {
                let at = k as u16;
                let wh = Which::ALL.iter().find(|w| at >= w.base() && at < w.end());
                let var = super::variables::VARS.iter().find(|v| at >= v.at && at < v.at + v.len);
                let place = match (wh, var) {
                    (Some(w), _) => format!("{} #{} +{:x}h", w.name(), (at - w.base()) / w.size(), (at - w.base()) % w.size()),
                    (None, Some(v)) => format!("{} +{:x}h", v.name, at - v.at),
                    (None, None) => format!("DS:{at:04x}"),
                };
                add(format!("{place} (DS:{at:04x}) {a:02x} vs {b:02x}"));
            }
        }
        // The display's: bits 80h and 1 of the line's state (the portrait
        // shown; the picture is no room of a place),
        // bit 40h of the map view's mode (the next phrase goes over the
        // map), the sky's palette shown, and in each of the latitude
        // table's rows the globe's turn (its last word; the rules read the
        // first two).
        let (portrait, view, sky) = (extra(0x47a4), extra(0x46eb), extra(g::SKY_PALETTE_SHOWN));
        let rows = extra(g::LATITUDE_TABLE);
        for (k, (a, b)) in self.extras.iter().zip(&other.extras).enumerate() {
            let display = if k == portrait {
                0x81
            } else if k == view {
                0x40
            } else if k == sky || (rows..rows + 0x318).contains(&k) && matches!((k - rows) % 8, 6 | 7) {
                0xff
            } else {
                0
            };
            if (a ^ b) & !display != 0 {
                let mut at = 0;
                let mut left = k as u16;
                for (o, len) in EXTRAS {
                    if left < len {
                        at = o + left;
                        break;
                    }
                    left -= len;
                }
                add(format!("DS:{at:04x} {a:02x} vs {b:02x}"));
            }
        }
        let n = self.cells.iter().zip(&other.cells).filter(|(a, b)| a != b).count();
        if n != 0 {
            let first = self.cells.iter().zip(&other.cells).position(|(a, b)| a != b).unwrap_or(0);
            add(format!("map cells: {n} bytes, the first at {first:04x}: {:02x} vs {:02x}", self.cells[first], other.cells[first]));
        }
        for (name, x, y) in [("book", &self.save.book, &other.save.book), ("dialogue", &self.save.dialogue, &other.save.dialogue)] {
            let n = x.iter().zip(y.iter()).filter(|(a, b)| a != b).count();
            if n != 0 {
                add(format!("{name}: {n} bytes"));
            }
        }
        out
    }
}

/// The native check's counts, kept with the machine.
#[derive(Default)]
pub struct NativeChecks {
    /// Per piece: (checked, equal, not checked: the original's piece gave
    /// up to the interpreter, or the rules can't run it).
    pub pieces: Vec<(&'static str, u64, u64, u64)>,
    /// Per piece and reason, the cases the rules don't model.
    pub why: Vec<((&'static str, &'static str), u64)>,
    /// The pieces the original is running (a stack: a checked piece may
    /// call another).
    pub pending: Vec<Pending>,
    /// Deferrable pieces waiting for their next entry.
    pub deferred: Vec<Pending>,
    /// Pieces whose phrase was cut to fit the text box: the rules say it
    /// whole, the original does what it brings about with its last page
    /// ([`phrase_over`]).
    pub cut: Vec<Pending>,
    /// The native simulation's state (`NATIVE_SIM`).
    pub sim: Sim,
}

/// A piece the original is running: the world it started with, and the
/// rules to run on it once the original is through (what the display did
/// meanwhile is known then: [`Draw`], the clock).
pub struct Pending {
    piece: &'static str,
    world: World,
    rules: Box<dyn FnOnce(&mut World) -> Option<()> + Send>,
    /// The clock's interrupt gave the time a step meanwhile.
    clock: bool,
    /// And that step was run (a wait inside the piece goes round the main
    /// loop's work): not the piece's own doing, so it can't be compared.
    stepped: bool,
    /// Its phrase was cut to fit the text box ([`NativeChecks::cut`]).
    cut: bool,
    /// The display drew a place's view, which takes the regions waiting to
    /// be unmarked: the map's regions ([`regions_unmarked`]).
    regions: Option<Vec<u8>>,
}

/// A random number the display drew (the rules leave the display out): the
/// generator (0 `rand`, 1 `rand_masked`, 2 `rand_below`), its seed before
/// and after. The rules take it where their own seed is the one before
/// ([`World::display_draws`]), so their own draws fall where the
/// original's do, whichever comes first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Draw {
    which: u8,
    before: u16,
    after: u16,
}

/// Bytes of the story block only the display uses: the head's animation
/// step ([E8h]), the flight's picture held ([11CAh]), the label of the
/// action list's troop entry ([1248h], `build_action_list`).
const DISPLAY_BYTES: [u16; 4] = [g::HEAD_ANIMATION_STEP, 0x11ca, g::PALACE_ROOM_8_LABEL, g::PALACE_ROOM_8_LABEL + 1];

/// Where the display's draws return to: the main loop's and the input's
/// wait's random bits (D84Eh, DDA3h), the creatures that cross a room
/// (0B78h-0C6Ch), the figures' places in it (4FC6h), a sentence's words
/// and parts (995Ch, 9F27h, 9A57h, 89E0h, 8DD6h), a head's idle picture (27D6h), an
/// animated picture's first frame (C5FAh), the voices' order (ACCBh,
/// ACD9h), the videos' alternate (C89Ah).
const DISPLAY_DRAWS: [u16; 17] =
    [0xd84e, 0xdda3, 0x0b78, 0x0b89, 0x0c5b, 0x0c6c, 0x4fc6, 0x995c, 0x89e0, 0x8dd6, 0x27d6, 0xc5fa, 0xaccb, 0xacd9, 0xc89a, 0x9f27, 0x9a57];

/// The registers a piece is entered with (its arguments).
#[derive(Clone, Copy, Debug)]
pub struct Regs {
    pub ax: u16,
    pub bx: u16,
    pub cx: u16,
    pub dx: u16,
    pub si: u16,
    pub di: u16,
    pub bp: u16,
}

impl Regs {
    pub fn of(m: &Machine) -> Regs {
        use pc::cpu::{AX, BP, BX, CX, DI, DX, SI};
        let r = &m.cpu.regs;
        Regs { ax: r[AX], bx: r[BX], cx: r[CX], dx: r[DX], si: r[SI], di: r[DI], bp: r[BP] }
    }
}

/// The port `frame` entered at `start`: with `NATIVE_CHECK`, entered at
/// its `entry`, the native `rules` run on the world before (with the
/// registers it is entered with) and must give the world it returns
/// with.
pub fn checked(
    m: &mut Machine,
    start: u16,
    entry: u16,
    piece: &'static str,
    rules: impl FnOnce(&mut World, Regs) -> Option<()> + Send + 'static,
    frame: impl FnOnce(&mut Machine, u16) -> Result<(), super::Bail>,
) -> Result<(), super::Bail> {
    if start != entry || !checking() {
        return frame(m, start);
    }
    deferred_compare(m, piece);
    let regs = Regs::of(m);
    before(m, piece, move |w| rules(w, regs));
    let r = frame(m, start);
    after(m, r.is_ok());
    r
}

/// The pieces whose original may give up to the interpreter and be
/// compared at their next entry instead: nothing but the display runs
/// between (the sequence's steps, between the player's clicks).
fn deferrable(piece: &str) -> bool {
    piece == "sequence step"
}

/// At a deferrable piece's entry: its last call, that the original gave up
/// on, compared with the machine now.
fn deferred_compare(m: &mut Machine, piece: &'static str) {
    let n = &mut super::native::native(m).native_checks;
    if let Some(k) = n.deferred.iter().position(|e| e.piece == piece) {
        let p = n.deferred.remove(k);
        compare(m, p, " (deferred)");
    }
}

/// A piece not checked, counted by the reason.
fn why(m: &mut Machine, piece: &'static str, why: &'static str) {
    let n = &mut super::native::native(m).native_checks.why;
    match n.iter_mut().find(|e| e.0 == (piece, why)) {
        Some(e) => e.1 += 1,
        None => n.push(((piece, why), 1)),
    }
}

/// The regions waiting are about to be unmarked, for a place's view drawn:
/// the map's regions (the sheet loaded now, resource 3Ah) kept for the
/// rule ([`super::native_raids::unmark_pending_regions`]).
pub fn regions_unmarked(m: &mut Machine) {
    if super::native::native(m).native_checks.pending.is_empty() {
        return;
    }
    let at = ((peek_word(m, g::SPRITE_SHEET + 2) as u32) << 4) + peek_word(m, g::SPRITE_SHEET) as u32;
    let regions: Vec<u8> = (0..0xc5f9).map(|k| m.hw.peek(at + k)).collect();
    for p in &mut super::native::native(m).native_checks.pending {
        p.regions = Some(regions.clone());
    }
}

/// The phrase just laid out was cut to fit the text box.
pub fn phrase_cut(m: &mut Machine) {
    for p in &mut super::native::native(m).native_checks.pending {
        p.cut = true;
    }
}

/// The last page of a phrase cut to fit the box was shown and the entry's
/// action run: the pieces that began it compared now.
pub fn phrase_over(m: &mut Machine) {
    for p in std::mem::take(&mut super::native::native(m).native_checks.cut) {
        compare(m, p, " (its last page)");
    }
}

/// The rules run on the world `p` started with, and compared with the
/// machine's now.
fn compare(m: &mut Machine, p: Pending, deferred: &str) {
    let Pending { piece, world: mut want, rules, clock, stepped, cut, regions } = p;
    WHY.with(|c| c.set(""));
    if stepped && piece != "time step" {
        WHY.with(|c| c.set("the clock's own time step meanwhile"));
    }
    if !WHY.with(|c| c.get()).is_empty() || rules(&mut want).is_none() {
        let reason = WHY.with(|c| c.get());
        why(m, piece, if reason.is_empty() { "?" } else { reason });
        return count(m, piece, 2);
    }
    if let Some(regions) = regions {
        super::native_raids::unmark_pending_regions(&mut want, &regions);
    }
    let got = World::from_machine(m);
    // The display's draws after the rules' last; the random bits [0] are
    // one of them.
    if want.display.iter().any(|d| d.which == 0) {
        want.save.story[0..2].copy_from_slice(&got.save.story[0..2]);
    }
    for which in 0..3 {
        want.display_draws(which);
    }
    // Between the player's clicks the hovered item's blink goes on, and the
    // interpreter, once the original gave up, draws numbers nobody notes.
    if deferred == " (deferred)" {
        want.set_byte(g::BLINK_PHASE, got.byte(g::BLINK_PHASE));
        want.save.story[0..2].copy_from_slice(&got.save.story[0..2]);
        (want.rand_seed, want.rand_masked_seed, want.rand_below_seed) = (got.rand_seed, got.rand_masked_seed, got.rand_below_seed);
    }
    // The list's next entry pending: the caller's, between the pages.
    if cut && piece == "dialogue step" {
        want.set_word(0x47ba, got.word(0x47ba));
    }
    if clock {
        want.save.story[2..4].copy_from_slice(&got.save.story[2..4]);
        want.save.day = got.save.day;
        want.set_byte(g::CLOCK_STEPS_PENDING, got.byte(g::CLOCK_STEPS_PENDING));
    }
    count(m, piece, 0);
    let d = want.differences(&got, 8);
    if d.is_empty() {
        count(m, piece, 1);
    } else if std::env::var("NATIVE_TRACE").is_ok() || super::native::native(m).native_checks.pieces.iter().find(|p| p.0 == piece).is_some_and(|p| p.1 - p.2 <= 8) {
        eprintln!("native {piece}{deferred} at time {:04x}: the rules' world vs the original's: {}", got.time(), d.join("; "));
    }
}

thread_local! {
    static WHY: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// A case the native rules don't model (yet): `None`, and why, for the
/// counts.
pub fn nm<T>(why: &'static str) -> Option<T> {
    WHY.with(|w| w.set(why));
    None
}

/// Why the rules last gave up (`nm`'s reason).
pub fn last_why() -> &'static str {
    WHY.with(|w| w.get())
}

/// Whether `NATIVE_CHECK` is on.
pub fn checking() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NATIVE_CHECK").is_ok_and(|v| v != "0"))
}

fn count(m: &mut Machine, piece: &'static str, what: usize) {
    let n = &mut super::native::native(m).native_checks;
    let k = match n.pieces.iter().position(|p| p.0 == piece) {
        Some(k) => k,
        None => {
            n.pieces.push((piece, 0, 0, 0));
            n.pieces.len() - 1
        }
    };
    let p = &mut n.pieces[k];
    match what {
        0 => p.1 += 1,
        1 => p.2 += 1,
        _ => p.3 += 1,
    }
}

/// Before the original runs `piece`: the machine's world, and the rules
/// to run on it at [`after`].
pub fn before(m: &mut Machine, piece: &'static str, rules: impl FnOnce(&mut World) -> Option<()> + Send + 'static) {
    let world = World::from_machine(m);
    let checks = &mut super::native::native(m).native_checks;
    if piece == "time step" {
        for p in checks.pending.iter_mut().chain(&mut checks.deferred).chain(&mut checks.cut) {
            p.stepped |= p.clock;
        }
    }
    // Another line instead of the last one's next page: that one's effects
    // never came.
    let dropped = if piece == "dialogue step" { std::mem::take(&mut checks.cut).len() } else { 0 };
    checks.pending.push(Pending { piece, world, rules: Box::new(rules), clock: false, stepped: false, cut: false, regions: None });
    for _ in 0..dropped {
        why(m, "dialogue step", "a phrase left before its last page");
        count(m, "dialogue step", 2);
    }
}

/// After the original's `piece` returned (`done`: whole, not given up
/// to the interpreter): its world compared with the rules'.
pub fn after(m: &mut Machine, done: bool) {
    let checks = &mut super::native::native(m).native_checks;
    let Some(p) = checks.pending.pop() else {
        return;
    };
    if done && p.cut {
        super::native::native(m).native_checks.cut.push(p);
    } else if done {
        compare(m, p, "");
    } else if deferrable(p.piece) {
        super::native::native(m).native_checks.deferred.push(p);
    } else {
        count(m, p.piece, 2);
    }
}

/// A random number drawn from generator `which`, the call returning to
/// `ret`: noted for the pieces running, if the display's.
pub fn drew(m: &mut Machine, which: u8, before: u16, after: u16, ret: u16) {
    if DISPLAY_DRAWS.contains(&ret) {
        display_seed(m, which, before, after);
    }
}

/// The display changed the seed of generator `which`.
pub fn display_seed(m: &mut Machine, which: u8, before: u16, after: u16) {
    let checks = &mut super::native::native(m).native_checks;
    for p in checks.pending.iter_mut().chain(&mut checks.deferred).chain(&mut checks.cut) {
        p.world.display.push(Draw { which, before, after });
    }
}

/// The clock's interrupt gave the time a step: the pieces running carry on
/// with it as the display's.
pub fn clock_step(m: &mut Machine) {
    let checks = &mut super::native::native(m).native_checks;
    for p in checks.pending.iter_mut().chain(&mut checks.deferred).chain(&mut checks.cut) {
        p.clock = true;
    }
}

/// The cases not modelled, by piece and reason.
pub fn reasons(m: &mut Machine) -> Vec<((&'static str, &'static str), u64)> {
    super::native::native(m).native_checks.why.clone()
}

/// The counts, for the runner's report: (piece, checked, equal, not
/// checked).
pub fn counts(m: &mut Machine) -> Vec<(&'static str, u64, u64, u64)> {
    super::native::native(m).native_checks.pieces.clone()
}

/// The native simulation (`NATIVE_SIM=1`, with `NATIVE_CHECK`): from the
/// first time step on, the rules carry their own world from step to step,
/// never taking the machine's again while they agree. Fed from outside
/// are only the clock's words the step reads ([2], the steps waiting) and
/// the random seeds and the random bits [0] (the main loop draws them at
/// each pass and the frame tasks' animations between steps: they follow
/// the frames, which a simulator without the display doesn't have). After
/// each of the original's steps, the carried world must equal the
/// machine's: a difference is something outside the time step that
/// changed the state (the player, a dialogue, an event told); it is
/// counted by what differed, and the carried world takes the machine's.
#[derive(Default)]
pub struct Sim {
    world: Option<World>,
    pending: Option<World>,
    /// The rules' world after a step the original's port gave up on (the
    /// interpreter finished it): compared at the next step's start.
    deferred: Option<World>,
    pub steps: u64,
    pub deferred_equal: u64,
    /// The carried world dropped at a jump in time (a save loaded).
    pub restarts: u64,
    pub equal: u64,
    pub not_run: u64,
    pub seeds_fed: u64,
    pub resynced: Vec<(String, u64)>,
}

/// Whether `NATIVE_SIM` is on.
pub fn simulating() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NATIVE_SIM").is_ok_and(|v| v != "0"))
}

/// Before the original's time step: the carried world (or the machine's
/// at the first, or after a step not run) fed the clock and the seeds,
/// and stepped by the rules.
pub fn sim_before(m: &mut Machine) {
    let fresh = World::from_machine(m);
    let s = &mut super::native::native(m).native_checks.sim;
    // A step's deferred world from before a jump in time is no measure.
    if s.deferred.as_ref().is_some_and(|w| fresh.time().wrapping_sub(w.time()) > 1) {
        s.deferred = None;
    }
    if let Some(mut p) = s.deferred.take() {
        // What the frames and the clock change between steps, fed.
        p.save.story[0..4].copy_from_slice(&fresh.save.story[0..4]);
        p.save.day = fresh.save.day;
        let k = extra(0x46dd);
        p.extras[k] = fresh.extras[k];
        (p.rand_seed, p.rand_masked_seed, p.rand_below_seed) = (fresh.rand_seed, fresh.rand_masked_seed, fresh.rand_below_seed);
        let d = p.differences(&fresh, 6);
        if d.is_empty() {
            s.deferred_equal += 1;
            s.world = Some(p);
        } else {
            let what = d[0].split([' ', '(']).next().unwrap_or("?").to_string();
            match s.resynced.iter_mut().find(|e| e.0 == what) {
                Some(e) => e.1 += 1,
                None => s.resynced.push((what, 1)),
            }
            eprintln!("native sim (deferred) at time {:04x}: the carried world vs the machine's: {}", fresh.time(), d.join("; "));
            s.world = None;
        }
    }
    // A jump in time (a save loaded): the carried world starts over.
    if s.world.as_ref().is_some_and(|w| fresh.time().wrapping_sub(w.time()) > 1) {
        s.world = None;
        s.restarts += 1;
    }
    let mut w = s.world.take().unwrap_or_else(|| fresh.clone());
    // A sequence started at the last step plays between steps.
    if super::native_seq::play_sequence(&mut w).is_none() {
        w = fresh.clone();
    }
    w.save.story[2] = fresh.save.story[2];
    w.save.story[3] = fresh.save.story[3];
    w.save.day = fresh.save.day;
    let k = extra(0x46dd);
    w.extras[k] = fresh.extras[k];
    if (w.rand_seed, w.rand_masked_seed, w.rand_below_seed) != (fresh.rand_seed, fresh.rand_masked_seed, fresh.rand_below_seed) {
        s.seeds_fed += 1;
    }
    (w.rand_seed, w.rand_masked_seed, w.rand_below_seed) = (fresh.rand_seed, fresh.rand_masked_seed, fresh.rand_below_seed);
    // The random bits [0]: the main loop draws them from `rand` at each
    // pass (D84Bh, the input's wait at DDA3h), so they follow the frames.
    w.save.story[0] = fresh.save.story[0];
    w.save.story[1] = fresh.save.story[1];
    s.steps += 1;
    if super::native_step::time_step(&mut w).is_some() {
        s.pending = Some(w);
    } else {
        s.not_run += 1;
        s.pending = None;
    }
}

/// After the original's time step (`done`: whole): the carried world
/// compared with the machine's.
pub fn sim_after(m: &mut Machine, done: bool) {
    let got = World::from_machine(m);
    let s = &mut super::native::native(m).native_checks.sim;
    let Some(w) = s.pending.take() else {
        s.world = None;
        return;
    };
    if !done {
        s.world = None;
        s.deferred = Some(w);
        return;
    }
    let d = w.differences(&got, 6);
    if d.is_empty() {
        s.equal += 1;
        s.world = Some(w);
        return;
    }
    let what = d[0].split([' ', '(']).next().unwrap_or("?").to_string();
    match s.resynced.iter_mut().find(|e| e.0 == what) {
        Some(e) => e.1 += 1,
        None => s.resynced.push((what, 1)),
    }
    let n: u64 = s.resynced.iter().map(|e| e.1).sum();
    if n <= 20 || std::env::var("NATIVE_TRACE").is_ok() {
        eprintln!("native sim at time {:04x}: the carried world vs the machine's: {}", got.time(), d.join("; "));
    }
    s.world = Some(got);
}

/// The simulation's counts: (steps, equal, not run, seeds fed, resynced
/// by what).
pub fn sim_counts(m: &mut Machine) -> (u64, u64, u64, u64, Vec<(String, u64)>) {
    let s = &super::native::native(m).native_checks.sim;
    (s.steps, s.equal + s.deferred_equal, s.not_run, s.seeds_fed, s.resynced.clone())
}
