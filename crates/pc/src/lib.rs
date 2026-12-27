//! A minimal DOS PC: just enough machine and BIOS/DOS for DNCDPRG.EXE.
//!
//! The original program runs on the [`cpu`] interpreter. BIOS and DOS are
//! implemented in Rust behind `FE 38 nn` callback stubs in the ROM area, so
//! interrupt vectors the game hooks and chains keep working. Time is virtual:
//! derived from the instruction count at a configurable speed, so a run is
//! reproducible.

mod bios;
pub mod coverage;
mod dos;
pub mod fs;
pub mod gfx;
pub mod hw;
pub mod music;
pub mod rec;
pub mod sound;
pub mod state;

use std::collections::VecDeque;

pub use cpu::{self, Cpu, Step};
pub use fs::FileSystem;
pub use hw::Hardware;

use cpu::{AX, BX, CS, CX, DS, DX, ES, SP, SS};

/// Segment the program image is loaded at (matches Spice86/Cryogenic `-p 4096`,
/// so addresses line up with the reference disassembly and Cryogenic).
pub const LOAD_SEG: u16 = 0x1000;
pub const PSP_SEG: u16 = LOAD_SEG - 0x10;
const ENV_SEG: u16 = 0x0f00;
/// The game's data segment at run time (relocated 0F4Bh).
pub const GAME_DS: u16 = LOAD_SEG + 0x0f4b;
/// `[DBCDh]`: the music driver's status byte (bit 7 playing, bit 6 fading).
const GAME_MUSIC_STATUS: u16 = 0xdbcd;

/// Top of conventional memory (640 KB).
pub const MEM_TOP_SEG: u16 = 0xa000;
/// BIOS stub area: one 8-byte stub per interrupt vector.
pub const STUB_SEG: u16 = 0xf000;
const STUB_BASE: u16 = 0x1000;
/// DOS's private data (InDOS flag …).
const DOS_DATA_SEG: u16 = 0x0070;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunExit {
    /// Reached the requested virtual time.
    Deadline,
    /// INT 21h/4Ch.
    Exited(u8),
    /// HLT with interrupts disabled: nothing can wake the CPU.
    Stuck,
    /// An opcode the interpreter does not implement.
    Invalid { cs: u16, ip: u16, opcode: u16 },
    /// Reached [`Machine::break_at`] (which is then cleared).
    Break,
    /// Built without the interpreter: CS:IP is code with no Rust version.
    Unlifted { cs: u16, ip: u16 },
    /// An interrupt taken in place in a port's stretch returned
    /// (`Machine::nested_return`).
    Nested,
}

/// [`Step::Invalid`]'s opcode for "no interpreter in this build".
pub(crate) const NO_INTERP: u16 = 0xffff;

/// What [`Machine::tooled_step`] did.
enum Tooled {
    /// An instruction ran (interpreted or by the host).
    Step(Step),
    /// Rust ran: loop again.
    Again,
    /// Stop the run.
    Exit(RunExit),
}

/// A DOS file handle: the host file plus the name it was opened under (so a
/// snapshot can reopen it).
pub(crate) struct OpenFile {
    pub name: String,
    pub f: Box<dyn fs::DosFile>,
}

#[derive(Default, Clone, Copy)]
pub struct Mouse {
    pub x: i32,
    pub y: i32,
    pub buttons: u16,
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub visible: i32,
    /// When buttons last went down (virtual ns) and a deferred release.
    pressed_at: u64,
    deferred: Option<u16>,
}

/// The game samples buttons with INT 33h/3 instead of queuing clicks, so a
/// press is held at least this long (virtual time) before a release applies.
const MIN_BUTTON_HOLD_NS: u64 = 60_000_000;

pub struct Machine {
    pub cpu: Cpu,
    pub hw: Hardware,
    pub fs: Box<dyn FileSystem>,
    /// Virtual CPU speed.
    pub ns_per_insn: f64,
    /// Virtual time skipped while halted.
    idle_ns: u64,
    pub exited: Option<u8>,
    pub mouse: Mouse,
    /// BIOS keyboard buffer (scan << 8 | ascii) for INT 16h.
    pub bios_keys: VecDeque<u16>,
    /// Text written to the console (INT 21h 02/09/40, INT 10h 0Eh).
    pub console: String,
    /// Diagnostics: unhandled services etc.
    pub log: VecDeque<String>,
    files: Vec<Option<OpenFile>>,
    dta: (u16, u16),
    /// Interrupt counters for diagnostics.
    pub int_counts: [u64; 256],
    /// Log INT 33h calls (diagnostics).
    pub trace_mouse: bool,
    /// Diagnostics: (virtual ns, file, position, length) of every file read.
    pub trace_reads: Option<Vec<(u64, String, u64, u32)>>,
    /// Identifies the loaded program; snapshots only restore onto the same one.
    pub program_id: u64,
    /// Battery saver: skip ahead when the game spins polling the mouse.
    pub idle_skip: bool,
    idle: IdleDetector,
    /// The current `run_until` deadline (recompiled code stops before it).
    pub(crate) run_deadline: u64,
    /// Virtual nanoseconds skipped by the battery saver (diagnostics).
    pub idle_skipped_ns: u64,
    /// Next time a device needs servicing, or a host input is due
    /// (`host_inputs`): what code running ahead must stop at.
    next_event: u64,
    /// Next time a device needs servicing.
    dev_next: u64,
    /// Host inputs scheduled at their virtual times (`schedule_input`):
    /// applied before the first instruction at or after their time, as
    /// when the host stops the run there (`run_until`'s deadline) and
    /// applies them, but without stopping it, so code running ahead
    /// (`--rec on`) takes them in place too.
    host_inputs: VecDeque<(u64, HostInput)>,
    /// While an interrupt taken in place inside a port's stretch runs
    /// (`rec_run`): the CS, IP and SP its IRET returns to, where
    /// [`Machine::run_until`] gives back to the port.
    pub(crate) nested_return: Option<(u16, u16, u16)>,
    /// The instruction count the run loop last checked for events (they
    /// are not taken twice at one count, see `rec_run`).
    pub(crate) checked_at: u64,
    /// After an interrupt taken in place where the stretch had popped words
    /// before it (`rec_run`): the start and the bytes the handler left
    /// over those words, which the port still pops. They go back once the
    /// port's stretch is done (see [`Machine::rec_stack_fixup`]).
    pub(crate) stack_fixup: Option<(u32, Vec<u8>)>,
    /// While sleeping (HLT or battery saver): when to wake up.
    sleep_until: Option<u64>,
    sleep_is_idle_skip: bool,
    /// Song start/stop/fade tracking for replacement soundtracks.
    pub music: music::MusicTracker,
    /// Songs (bit n = song n) whose FM rendition is muted because the host
    /// plays a replacement recording.
    pub replaced_songs: u16,
    /// Graphics driver call recording (off unless enabled).
    pub gfx: gfx::GfxRecorder,
    /// Code coverage of seg000 (decompilation tooling), when set.
    pub coverage: Option<Box<coverage::Coverage>>,
    /// Stop [`Machine::run_until`] before executing this CS:IP (tools only).
    pub break_at: Option<(u16, u16)>,
    /// Recompiled routines (see [`rec`]), when set.
    pub rec: Option<Box<rec::Rec>>,
    /// State the recompiled code keeps in Rust (its subsystems moved out
    /// of the 8086 memory, kept in step with it), made on first use. Not
    /// in snapshots: it syncs in from the memory after one is restored.
    pub native: Option<Box<dyn std::any::Any + Send>>,
    /// Called when the machine's memory was put back to an earlier state
    /// (the shadow check's entry and the original's result, a snapshot
    /// restored): the Rust state in `native` takes it from the memory,
    /// its mirror at those points (dune-rec's `native::restored`).
    pub native_restored: Option<fn(&mut Machine)>,
    /// A file written or read by the program (DOS's 40h and 3Fh): its
    /// name, whether written, and the bytes (dune-rec's save checks,
    /// `save_file::on_file`).
    pub file_hook: Option<fn(&mut Machine, &str, bool, &[u8])>,
}

/// Detects the game's busy-wait: back-to-back INT 33h/3 polls with nothing
/// but a handful of instructions in between and an unchanged mouse.
#[derive(Default)]
struct IdleDetector {
    last_insn: u64,
    last_state: (i32, i32, u16),
    streak: u32,
    pending: bool,
}

/// Polls closer than this many instructions count as a tight loop.
const IDLE_GAP: u64 = 400;
/// Consecutive tight polls before skipping time.
const IDLE_STREAK: u32 = 32;

impl Machine {
    /// Build a machine with `exe` loaded and ready to run. `cmdline` is the
    /// command tail (e.g. "ADP220 SBP2227").
    pub fn new(exe: &[u8], cmdline: &str, fs: Box<dyn FileSystem>) -> Result<Machine, String> {
        let mut m = Machine {
            cpu: Cpu::new(),
            hw: Hardware::new(),
            fs,
            ns_per_insn: 1e9 / 20e6,
            idle_ns: 0,
            exited: None,
            mouse: Mouse { max_x: 639, max_y: 199, visible: -1, ..Default::default() },
            bios_keys: VecDeque::new(),
            console: String::new(),
            log: VecDeque::new(),
            files: Vec::new(),
            dta: (PSP_SEG, 0x80),
            int_counts: [0; 256],
            trace_mouse: false,
            trace_reads: None,
            program_id: state::fnv64(exe),
            idle_skip: true,
            idle: IdleDetector::default(),
            run_deadline: 0,
            idle_skipped_ns: 0,
            next_event: 0,
            dev_next: 0,
            host_inputs: VecDeque::new(),
            nested_return: None,
            checked_at: u64::MAX,
            stack_fixup: None,
            sleep_until: None,
            sleep_is_idle_skip: false,
            music: music::MusicTracker::default(),
            replaced_songs: 0,
            gfx: gfx::GfxRecorder::default(),
            coverage: None,
            break_at: None,
            rec: None,
            native: None,
            native_restored: None,
            file_hook: None,
        };
        for _ in 0..5 {
            m.files.push(None);
        }
        bios::install(&mut m);
        dos::load_exe(&mut m, exe, cmdline)?;
        Ok(m)
    }

    /// Set the virtual CPU speed in instructions per second.
    pub fn set_speed(&mut self, ips: f64) {
        // Keep virtual time continuous across the change.
        let now = self.now_ns();
        self.ns_per_insn = 1e9 / ips;
        let base = (self.cpu.instructions as f64 * self.ns_per_insn) as u64;
        self.idle_ns = now.saturating_sub(base);
    }

    #[inline]
    /// The segments the game loaded its drivers at (0 until loaded): the
    /// first word of each driver table it fills (seg000:e5e5, e775, e7ce).
    pub fn driver_segments(&self) -> [(&'static str, u16); 3] {
        let w = |off: usize| {
            let a = GAME_DS as usize * 16 + off;
            u16::from_le_bytes([self.hw.mem[a], self.hw.mem[a + 1]])
        };
        [("graphics", w(0x38b7)), ("sound", w(0x398b)), ("music", w(0x396f))]
    }

    pub fn now_ns(&self) -> u64 {
        self.now_at(self.cpu.instructions)
    }

    /// Virtual time when the instruction count is `insns`.
    #[inline]
    pub(crate) fn now_at(&self, insns: u64) -> u64 {
        (insns as f64 * self.ns_per_insn) as u64 + self.idle_ns
    }

    pub fn log(&mut self, msg: String) {
        if self.log.len() >= 2000 {
            self.log.pop_front();
        }
        self.log.push_back(msg);
    }

    /// Run until virtual time `deadline_ns` (or an exit condition).
    pub fn run_until(&mut self, deadline_ns: u64) -> RunExit {
        self.run_deadline = deadline_ns;
        loop {
            if let Some(code) = self.exited {
                return RunExit::Exited(code);
            }
            if self.nested_return.is_some_and(|r| r == (self.cpu.sregs[CS], self.cpu.ip, self.cpu.regs[SP])) {
                return RunExit::Nested;
            }
            let mut now = self.now_ns();
            // Sleeping (HLT, or the battery saver skipping a busy-wait): time
            // passes without instructions. The wake time persists across
            // calls, so results do not depend on how a run is sliced.
            if let Some(wake) = self.sleep_until {
                if now < wake {
                    let target = wake.min(deadline_ns).min(self.host_next());
                    self.idle_ns += target - now;
                    if self.sleep_is_idle_skip {
                        self.idle_skipped_ns += target - now;
                    }
                    now = target;
                }
                if now >= wake {
                    self.sleep_until = None;
                }
            }
            if now >= deadline_ns {
                return RunExit::Deadline;
            }
            self.hw.now_ns = now;
            if now >= self.host_next() {
                self.apply_host_inputs(now);
                // Still asleep: as after a deadline there, the sleep goes on.
                if self.sleep_until.is_some() {
                    continue;
                }
            }
            if now >= self.dev_next || self.hw.reschedule {
                self.update_devices(now);
            }
            if self.cpu.accepts_irq() && self.hw.irq_pending() {
                self.take_irq(now);
            }
            self.checked_at = self.cpu.instructions;
            if self.cpu.halted {
                if !self.cpu.flag(cpu::IF) {
                    return RunExit::Stuck;
                }
                self.sleep_until = Some(self.dev_next.max(now + 1));
                self.sleep_is_idle_skip = false;
                continue;
            }
            if self.hw.trace_ports.is_some() {
                self.hw.trace_pc = (self.cpu.sregs[CS], self.cpu.ip);
            }
            let watch_music = self.music.watch[0] != 0;
            if watch_music || self.gfx.active() {
                let pc = self.cpu.phys(self.cpu.sregs[CS], self.cpu.ip);
                if watch_music && let Some(entry) = self.music.hit(pc, self.cpu.instructions) {
                    self.on_music_call(entry);
                }
                if self.gfx.active() {
                    self.watch_gfx(pc);
                }
            }
            // The plain emulator: one test, then the interpreter. Recompiled
            // code, coverage and breakpoints all go through `tooled_step`.
            let step = if self.rec.is_none() && self.coverage.is_none() && self.break_at.is_none() {
                self.cpu_step()
            } else {
                match self.tooled_step() {
                    Tooled::Step(s) => s,
                    Tooled::Again => continue,
                    Tooled::Exit(e) => return e,
                }
            };
            match step {
                Step::Ok | Step::Halt => {}
                Step::Callback(n) => {
                    self.service(n);
                    self.idle_check();
                }
                Step::Invalid { cs, ip, opcode: NO_INTERP } => return RunExit::Unlifted { cs, ip },
                Step::Invalid { cs, ip, opcode } => return RunExit::Invalid { cs, ip, opcode },
            }
        }
    }

    /// The devices brought up to `now` (an event due, or a port write that
    /// rescheduled them), before the next instruction.
    pub(crate) fn update_devices(&mut self, now: u64) {
        let resched = self.hw.reschedule;
        self.hw.trace_sb = trace_irq_from().is_some_and(|f| self.cpu.instructions >= f);
        self.dev_next = self.hw.update(now);
        self.next_event = self.dev_next.min(self.host_next());
        if trace_irq_from().is_some_and(|f| self.cpu.instructions >= f) {
            eprintln!("update insn {} at {:04x}:{:04x} now {now} resched {resched} next {} pending {}", self.cpu.instructions, self.cpu.sregs[CS], self.cpu.ip, self.next_event, self.hw.irq_pending());
        }
        self.music.refresh(&self.hw.mem);
        self.gfx.refresh(&self.hw.mem);
        self.rec_driver_check(now);
        if let Some(b) = self.mouse.deferred {
            if now >= self.mouse.pressed_at + MIN_BUTTON_HOLD_NS {
                self.mouse.buttons = b;
                self.mouse.deferred = None;
            }
        }
    }

    /// A pending interrupt taken before the next instruction: its frame
    /// pushed, CS:IP at its vector. False if the controller had none.
    pub(crate) fn take_irq(&mut self, now: u64) -> bool {
        let Some(v) = self.hw.acknowledge_irq() else { return false };
        self.int_counts[v as usize] += 1;
        if trace_irq_from().is_some_and(|f| self.cpu.instructions >= f) {
            eprintln!("irq {v:02x} insn {} at {:04x}:{:04x} now {now}", self.cpu.instructions, self.cpu.sregs[CS], self.cpu.ip);
        }
        if self.hw.io_log.recording {
            self.hw.io_log.events.push(hw::IoEvent::Irq { vector: v, at: self.cpu.instructions });
        }
        self.cpu.interrupt(&mut self.hw, v);
        true
    }

    /// One step with the decompilation tooling on (`rec`, `coverage` or
    /// `break_at` set); kept out of line so the plain emulator's loop stays
    /// as it was. Shadow checks finishing here first (a harness's breakpoint
    /// at a routine's return must not cut its check off), then the
    /// breakpoint, then Rust (which, one block at a time, stops at it).
    #[inline(never)]
    fn tooled_step(&mut self) -> Tooled {
        if self.rec.is_some() {
            self.rec_pending();
        }
        if self.break_at == Some((self.cpu.sregs[CS], self.cpu.ip)) {
            self.break_at = None;
            return Tooled::Exit(RunExit::Break);
        }
        if self.rec.is_some() && self.rec_hook() {
            return Tooled::Again;
        }
        if let Some(c) = &mut self.coverage {
            c.before(&self.cpu, &self.hw);
        }
        let step = match self.host_step() {
            Some(s) => s,
            None => {
                // A run started inside a driver (a snapshot): not checked yet.
                #[cfg(not(feature = "interp"))]
                if self.rec_driver_here() {
                    return Tooled::Again;
                }
                let (cs, ip, n0) = (self.cpu.sregs[CS], self.cpu.ip, self.cpu.instructions);
                let s = self.cpu_step();
                if let Some(r) = &mut self.rec {
                    r.count_interp(cs, ip, self.cpu.instructions - n0);
                }
                s
            }
        };
        if let Some(c) = &mut self.coverage {
            c.after(&self.cpu);
        }
        Tooled::Step(step)
    }

    /// The interpreter, one instruction; the one place it is called. Built
    /// without it ([`RunExit::Unlifted`]): [`Step::Invalid`] with opcode
    /// [`NO_INTERP`], CS:IP unchanged.
    #[inline]
    pub(crate) fn cpu_step(&mut self) -> Step {
        if self.hw.watch.is_some() {
            self.hw.watch_who = crate::hw::WHO_INTERP << 32 | (self.cpu.sregs[CS] as u64) << 16 | self.cpu.ip as u64;
        }
        #[cfg(feature = "interp")]
        return self.cpu.step(&mut self.hw);
        #[cfg(not(feature = "interp"))]
        return Step::Invalid { cs: self.cpu.sregs[CS], ip: self.cpu.ip, opcode: NO_INTERP };
    }

    /// After a service: if the idle detector saw the program polling for
    /// input, sleep until the next device event (nothing the loop polls can
    /// change before then). True if it did.
    pub(crate) fn idle_check(&mut self) -> bool {
        if !self.idle.pending {
            return false;
        }
        self.idle.pending = false;
        if trace_irq_from().is_some_and(|f| self.cpu.instructions >= f) {
            eprintln!("idle insn {} at {:04x}:{:04x} now {} next {}", self.cpu.instructions, self.cpu.sregs[CS], self.cpu.ip, self.now_ns(), self.next_event);
        }
        if self.dev_next > self.now_ns() {
            self.sleep_until = Some(self.dev_next);
            self.sleep_is_idle_skip = true;
            return true;
        }
        false
    }

    /// A BIOS/DOS service the CPU reached ([`Step::Callback`]). While shadow
    /// checking records, its effect is logged; while it replays, the logged
    /// effect is applied instead of running the service again.
    pub(crate) fn service(&mut self, n: u8) {
        if self.hw.io_log.replay.is_some() {
            self.replay_service(n);
        } else if self.hw.io_log.recording {
            // What the service may write: INT 10h/21h anything (file reads,
            // palette reads, text mode); the others only the BIOS data area
            // and the interrupt frame on the stack (flag write-back, INT 16h
            // re-execution). A write outside these would show up as a
            // difference in the replay, never hide one.
            let stack = self.cpu.phys(self.cpu.sregs[SS], self.cpu.regs[SP]) as usize;
            let regions: Vec<(usize, usize)> = if matches!(n, 0x10 | 0x21) {
                vec![(0, self.hw.mem.len())]
            } else {
                vec![(0x400, 0x500), (stack, (stack + 8).min(self.hw.mem.len()))]
            };
            let before = Box::new(self.cpu.clone());
            let saved: Vec<Vec<u8>> = regions.iter().map(|&(a, b)| self.hw.mem[a..b].to_vec()).collect();
            self.hw.io_log.recording = false;
            self.callback(n);
            self.hw.io_log.recording = true;
            let mut writes = Vec::new();
            for (&(a, _), old) in regions.iter().zip(&saved) {
                // Compare in chunks (fast), bytes only where a chunk differs.
                for (k, (c_old, c_new)) in old.chunks(256).zip(self.hw.mem[a..].chunks(256)).enumerate() {
                    if c_old != c_new {
                        for (i, (x, &y)) in c_old.iter().zip(c_new).enumerate() {
                            if *x != y {
                                writes.push(((a + k * 256 + i) as u32, y));
                            }
                        }
                    }
                }
            }
            let after = Box::new(self.cpu.clone());
            self.hw.io_log.events.push(hw::IoEvent::Callback { n, before, after, writes });
        } else {
            self.callback(n);
        }
    }

    fn callback(&mut self, n: u8) {
        self.int_counts[n as usize] += 1;
        match n {
            0x08 => bios::timer_tick(self),
            0x09 => bios::keyboard_irq(self),
            0x0a..=0x0f | 0x70..=0x77 => bios::eoi(self, n),
            0x10 => bios::int10(self),
            0x11 => self.cpu.regs[AX] = 0x0021,
            0x12 => self.cpu.regs[AX] = 640,
            0x15 => bios::int15(self),
            0x16 => bios::int16(self),
            0x1a => bios::int1a(self),
            0x21 => dos::int21(self),
            0x2f => dos::int2f(self),
            0x33 => bios::int33(self),
            0x67 => {
                self.set_ah(0x84);
            }
            0x00 => self.log(format!("divide error at {:04x}:{:04x}", self.cpu.insn_cs, self.cpu.insn_ip)),
            0x06 => self.log(format!("invalid opcode #UD near {:04x}:{:04x}", self.cpu.insn_cs, self.cpu.insn_ip)),
            _ => {}
        }
        if matches!(n, 0x10..=0x1a | 0x21 | 0x2f | 0x33 | 0x67) {
            self.write_back_flags();
        }
    }

    /// Software-interrupt services return status in FLAGS; the stub's IRET
    /// would restore the caller's FLAGS, so patch the stacked copy.
    fn write_back_flags(&mut self) {
        const ARITH: u16 = 0x08d5;
        let sp = self.cpu.regs[SP].wrapping_add(4);
        let stacked = self.cpu.read16(&mut self.hw, SS, sp);
        let v = (stacked & !ARITH) | (self.cpu.flags() & ARITH);
        self.cpu.write16(&mut self.hw, SS, sp, v);
    }

    // ---- register helpers for the service code ----
    pub(crate) fn ah(&self) -> u8 {
        (self.cpu.regs[AX] >> 8) as u8
    }
    pub(crate) fn al(&self) -> u8 {
        self.cpu.regs[AX] as u8
    }
    pub(crate) fn set_ah(&mut self, v: u8) {
        self.cpu.set_reg8(4, v);
    }
    pub(crate) fn set_al(&mut self, v: u8) {
        self.cpu.set_reg8(0, v);
    }
    pub(crate) fn set_cf(&mut self, on: bool) {
        self.cpu.set_flag(cpu::CF, on);
    }
    pub(crate) fn mem_read(&self, seg: u16, off: u16) -> u8 {
        self.hw.peek(cpu::linear(seg, off) & cpu::A20_OFF)
    }
    pub(crate) fn mem_write(&mut self, seg: u16, off: u16, v: u8) {
        let a = cpu::linear(seg, off) & cpu::A20_OFF;
        self.hw.poke(a, v);
    }
    pub(crate) fn mem_read16(&self, seg: u16, off: u16) -> u16 {
        self.mem_read(seg, off) as u16 | (self.mem_read(seg, off.wrapping_add(1)) as u16) << 8
    }
    pub(crate) fn mem_write16(&mut self, seg: u16, off: u16, v: u16) {
        self.mem_write(seg, off, v as u8);
        self.mem_write(seg, off.wrapping_add(1), (v >> 8) as u8);
    }
    /// ASCIIZ string at seg:off.
    pub(crate) fn read_asciiz(&self, seg: u16, off: u16) -> String {
        let mut s = String::new();
        for i in 0..128u16 {
            let c = self.mem_read(seg, off.wrapping_add(i));
            if c == 0 {
                break;
            }
            s.push(c as char);
        }
        s
    }

    pub fn regs_string(&self) -> String {
        let c = &self.cpu;
        format!(
            "AX={:04x} BX={:04x} CX={:04x} DX={:04x} SI={:04x} DI={:04x} BP={:04x} SP={:04x} DS={:04x} ES={:04x} SS={:04x} CS:IP={:04x}:{:04x} F={:04x}",
            c.regs[AX], c.regs[BX], c.regs[CX], c.regs[DX], c.regs[cpu::SI], c.regs[cpu::DI], c.regs[cpu::BP], c.regs[SP],
            c.sregs[DS], c.sregs[ES], c.sregs[SS], c.sregs[CS], c.ip, c.flags()
        )
    }

    // ---- host input ----

    /// When the next scheduled host input is due (`u64::MAX`: none).
    pub(crate) fn host_next(&self) -> u64 {
        self.host_inputs.front().map_or(u64::MAX, |e| e.0)
    }

    /// Schedule a host input at virtual time `at` (after those already
    /// scheduled at that time).
    pub fn schedule_input(&mut self, at: u64, e: HostInput) {
        let i = self.host_inputs.partition_point(|x| x.0 <= at);
        self.host_inputs.insert(i, (at, e));
        self.next_event = self.dev_next.min(self.host_next());
    }

    /// Drop the host inputs scheduled.
    pub fn clear_inputs(&mut self) {
        self.host_inputs.clear();
        self.next_event = self.dev_next;
    }

    /// The scheduled host inputs due at `now`, applied.
    pub(crate) fn apply_host_inputs(&mut self, now: u64) {
        while let Some(&(at, e)) = self.host_inputs.front()
            && at <= now
        {
            self.host_inputs.pop_front();
            match e {
                HostInput::Key(sc, pressed) => self.key(sc, pressed),
                HostInput::Mouse(x, y, b) => self.mouse_input(x, y, b),
            }
        }
        self.next_event = self.dev_next.min(self.host_next());
    }

    /// Host keyboard: set-1 make code, `pressed` false sends the break code.
    pub fn key(&mut self, scancode: u8, pressed: bool) {
        self.hw.key_scancode(if pressed { scancode } else { scancode | 0x80 });
    }

    /// Host mouse in screen pixels (320×200) and button mask (1 L, 2 R, 4 M).
    pub fn mouse_input(&mut self, px: i32, py: i32, buttons: u16) {
        // initialize_mouse probes the driver's granularity (seg000:e996): this
        // driver keeps single units, so the game picks a scaler of 0 and works
        // in screen pixels directly.
        let now = self.now_ns();
        let m = &mut self.mouse;
        m.x = px.clamp(m.min_x, m.max_x.max(m.min_x));
        m.y = py.clamp(m.min_y, m.max_y.max(m.min_y));
        if buttons & !m.buttons != 0 {
            m.pressed_at = now;
        }
        if m.buttons & !buttons != 0 && now < m.pressed_at + MIN_BUTTON_HOLD_NS {
            m.deferred = Some(buttons);
            m.buttons |= buttons;
        } else {
            m.deferred = None;
            m.buttons = buttons;
        }
    }

    /// Audio produced so far (interleaved stereo f32 at 48 kHz), drained.
    pub fn take_audio(&mut self) -> Vec<f32> {
        let now = self.now_ns();
        self.hw.audio_catch_up(now);
        std::mem::take(&mut self.hw.audio.out)
    }

    /// The current mode 13h frame as RGB888.
    pub fn screen_rgb(&self, out: &mut [u8]) {
        self.hw.vga.render_rgb(&self.hw.mem, out);
    }

    /// Call `seg:off` as a far procedure with the current registers and step
    /// the CPU (no interrupts or devices) until it returns, at most
    /// `max_insns` instructions. For tests and tools.
    pub fn call_far(&mut self, seg: u16, off: u16, max_insns: u64) -> Result<(), String> {
        self.call(seg, off, true, max_insns)
    }

    /// Call `seg:off` as a near procedure (CS = `seg`), like [`Self::call_far`].
    /// The graphics recorder follows the call when it is enabled.
    pub fn call_near(&mut self, seg: u16, off: u16, max_insns: u64) -> Result<(), String> {
        self.call(seg, off, false, max_insns)
    }

    fn call(&mut self, seg: u16, off: u16, far: bool, max_insns: u64) -> Result<(), String> {
        const RET_CS: u16 = 0xffff;
        const RET_IP: u16 = 0xffff;
        let ret_cs = if far { RET_CS } else { seg };
        let ss = self.cpu.sregs[SS];
        let sp = self.cpu.regs[SP].wrapping_sub(if far { 4 } else { 2 });
        self.cpu.regs[SP] = sp;
        self.mem_write16(ss, sp, RET_IP);
        if far {
            self.mem_write16(ss, sp.wrapping_add(2), RET_CS);
        }
        let done_sp = self.cpu.regs[SP].wrapping_add(if far { 4 } else { 2 });
        self.cpu.sregs[CS] = seg;
        self.cpu.ip = off;
        for _ in 0..max_insns {
            if self.cpu.sregs[CS] == ret_cs && self.cpu.ip == RET_IP && self.cpu.regs[SP] == done_sp {
                return Ok(());
            }
            if self.gfx.active() {
                let pc = self.cpu.phys(self.cpu.sregs[CS], self.cpu.ip);
                self.watch_gfx(pc);
            }
            if let Some(c) = &mut self.coverage {
                c.before(&self.cpu, &self.hw);
            }
            let step = self.cpu_step();
            if let Some(c) = &mut self.coverage {
                c.after(&self.cpu);
            }
            match step {
                Step::Ok => {}
                Step::Callback(n) => self.callback(n),
                Step::Halt => return Err(format!("HLT at {}", self.regs_string())),
                Step::Invalid { cs, ip, opcode } => return Err(format!("invalid opcode {opcode:04x} at {cs:04x}:{ip:04x}")),
            }
        }
        Err(format!("no return after {max_insns} instructions: {}", self.regs_string()))
    }

    /// Close every open file (flushes in-memory saves).
    pub fn close_all(&mut self) {
        for f in self.files.iter_mut().flatten() {
            f.f.close();
        }
    }
}

// ---- snapshots ----

impl Machine {
    /// Snapshot the whole machine (compressed). Call between `run_until` calls.
    pub fn save_state(&mut self) -> Vec<u8> {
        self.hw.copy_owned();
        let s = self.save_state_inner();
        self.hw.poison_owned();
        s
    }

    fn save_state_inner(&mut self) -> Vec<u8> {
        use std::io::Seek;
        let mut w = state::Writer::default();
        let c = &self.cpu;
        for r in c.regs {
            w.u16(r);
        }
        for r in c.sregs {
            w.u16(r);
        }
        w.u16(c.ip);
        w.u16(c.flags());
        w.bool(c.halted);
        w.u64(c.instructions);
        w.bool(c.irq_inhibit);
        w.u32(c.addr_mask);
        w.f64(self.ns_per_insn);
        w.u64(self.idle_ns);
        self.hw.save(&mut w);
        let m = &self.mouse;
        for v in [m.x, m.y, m.min_x, m.max_x, m.min_y, m.max_y, m.visible] {
            w.i32(v);
        }
        w.u16(m.buttons);
        w.u32(self.bios_keys.len() as u32);
        for &k in &self.bios_keys {
            w.u16(k);
        }
        w.u16(self.dta.0);
        w.u16(self.dta.1);
        // Battery-saver detector: part of the timing, so part of the state.
        let i = &self.idle;
        w.u64(i.last_insn);
        w.i32(i.last_state.0);
        w.i32(i.last_state.1);
        w.u16(i.last_state.2);
        w.u32(i.streak);
        w.bool(i.pending);
        w.u64(self.idle_skipped_ns);
        w.u64(self.dev_next);
        w.bool(self.sleep_until.is_some());
        w.u64(self.sleep_until.unwrap_or(0));
        w.bool(self.sleep_is_idle_skip);
        w.u8(self.music.current);
        w.u32(self.files.len() as u32);
        for f in &mut self.files {
            match f {
                Some(of) => {
                    w.bool(true);
                    w.str(&of.name);
                    w.u64(of.f.stream_position().unwrap_or(0));
                }
                None => w.bool(false),
            }
        }
        state::pack(self.program_id, &w.buf)
    }

    /// Restore a snapshot taken with [`Machine::save_state`] on the same program.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        use std::io::{Seek, SeekFrom};
        let raw = state::unpack(self.program_id, data)?;
        let mut r = state::Reader::new(&raw);
        let mut cpu = Cpu::new();
        for v in cpu.regs.iter_mut() {
            *v = r.u16()?;
        }
        for v in cpu.sregs.iter_mut() {
            *v = r.u16()?;
        }
        cpu.ip = r.u16()?;
        let flags = r.u16()?;
        cpu.set_flags(flags);
        cpu.halted = r.bool()?;
        cpu.instructions = r.u64()?;
        cpu.irq_inhibit = r.bool()?;
        cpu.addr_mask = r.u32()?;
        let ns_per_insn = r.f64()?;
        let idle_ns = r.u64()?;
        self.hw.load(&mut r)?;
        let mut m = self.mouse;
        m.x = r.i32()?;
        m.y = r.i32()?;
        m.min_x = r.i32()?;
        m.max_x = r.i32()?;
        m.min_y = r.i32()?;
        m.max_y = r.i32()?;
        m.visible = r.i32()?;
        m.buttons = r.u16()?;
        let nkeys = r.u32()?;
        let mut keys = VecDeque::new();
        for _ in 0..nkeys {
            keys.push_back(r.u16()?);
        }
        let dta = (r.u16()?, r.u16()?);
        let idle = IdleDetector {
            last_insn: r.u64()?,
            last_state: (r.i32()?, r.i32()?, r.u16()?),
            streak: r.u32()?,
            pending: r.bool()?,
        };
        let idle_skipped_ns = r.u64()?;
        let next_event = r.u64()?;
        let sleeping = r.bool()?;
        let wake = r.u64()?;
        let sleep_is_idle_skip = r.bool()?;
        let current_song = r.u8()?;
        let nfiles = r.u32()? as usize;
        let mut files = Vec::with_capacity(nfiles);
        for _ in 0..nfiles {
            if r.bool()? {
                let name = r.str()?;
                let pos = r.u64()?;
                let mut f = self.fs.open(&name).ok_or_else(|| format!("snapshot needs {name}"))?;
                f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
                files.push(Some(OpenFile { name, f }));
            } else {
                files.push(None);
            }
        }
        // Commit only once everything parsed.
        self.close_all();
        self.cpu = cpu;
        self.ns_per_insn = ns_per_insn;
        self.idle_ns = idle_ns;
        self.mouse = m;
        self.bios_keys = keys;
        self.dta = dta;
        self.files = files;
        self.idle = idle;
        self.idle_skipped_ns = idle_skipped_ns;
        self.dev_next = next_event;
        self.next_event = next_event.min(self.host_next());
        self.sleep_until = sleeping.then_some(wake);
        self.sleep_is_idle_skip = sleep_is_idle_skip;
        self.music.current = current_song;
        self.hw.audio.opl_muted = current_song != 0 && self.replaced_songs & (1 << current_song) != 0;
        self.music.events.clear();
        self.gfx.reset();
        self.exited = None;
        Ok(())
    }
}

/// A host input scheduled in the machine ([`Machine::schedule_input`]).
#[derive(Clone, Copy, Debug)]
pub enum HostInput {
    /// Set-1 make code, pressed (else the break code).
    Key(u8, bool),
    /// Screen pixels and the button mask, as [`Machine::mouse_input`].
    Mouse(i32, i32, u16),
}

impl Machine {
    /// Called by INT 33h/3: track tight polling loops.
    pub(crate) fn note_mouse_poll(&mut self) {
        if !self.idle_skip {
            return;
        }
        let insn = self.cpu.instructions;
        let state = (self.mouse.x, self.mouse.y, self.mouse.buttons);
        let tight = insn.wrapping_sub(self.idle.last_insn) < IDLE_GAP;
        let quiet = state == self.idle.last_state && self.bios_keys.is_empty() && !self.hw.key_pending();
        self.idle.last_insn = insn;
        self.idle.last_state = state;
        if tight && quiet {
            self.idle.streak += 1;
            if self.idle.streak >= IDLE_STREAK {
                self.idle.streak = 0;
                self.idle.pending = true;
            }
        } else {
            self.idle.streak = 0;
        }
    }
}

impl Machine {
    /// Graphics recorder: a call into a driver slot, or the innermost call returning.
    #[inline]
    fn watch_gfx(&mut self, pc: u32) {
        let sp = self.cpu.regs[SP];
        if self.gfx.returns_at(pc, sp) {
            let now = self.now_ns();
            self.gfx.leave(now, &self.hw);
        }
        if let Some(slot) = self.gfx.slot_at(pc) {
            self.on_gfx_call(slot);
        }
        if self.gfx.mark_returns_at(pc, sp) {
            self.gfx.end(&self.hw);
        }
        if pc == gfx::MARK_ROOM || pc == gfx::MARK_CHARACTER || pc == gfx::MARK_HEAD {
            self.on_mark(pc);
        }
    }

    /// The game enters a marked routine (a near call: return IP on the stack).
    #[cold]
    fn on_mark(&mut self, pc: u32) {
        let (ss, sp, cs) = (self.cpu.sregs[SS], self.cpu.regs[SP], self.cpu.sregs[CS]);
        let ret = self.cpu.phys(cs, self.mem_read16(ss, sp));
        let mark = match pc {
            gfx::MARK_ROOM => gfx::Mark::Room { room: self.cpu.regs[AX] as u8 },
            gfx::MARK_CHARACTER => gfx::Mark::Character,
            _ => gfx::Mark::Head,
        };
        self.gfx.begin(mark, ret, sp.wrapping_add(2), &self.hw);
    }

    #[cold]
    fn on_gfx_call(&mut self, slot: u8) {
        let c = &self.cpu;
        let ss = c.sregs[SS];
        let sp = c.regs[SP];
        // Far call: return IP, CS on the stack.
        let ret_ip = self.mem_read16(ss, sp);
        let ret_cs = self.mem_read16(ss, sp.wrapping_add(2));
        let drv = self.gfx.drv;
        let call = gfx::DriverCall {
            slot,
            at_ns: self.now_ns(),
            ax: c.regs[AX],
            bx: c.regs[BX],
            cx: c.regs[CX],
            dx: c.regs[DX],
            si: c.regs[cpu::SI],
            di: c.regs[cpu::DI],
            bp: c.regs[cpu::BP],
            ds: c.sregs[DS],
            es: c.sregs[ES],
            ss,
            flags: c.flags(),
            drv,
            y_offset: self.mem_read16(drv, gfx::DRV_Y_OFFSET),
            depth: 0,
        };
        let ret = self.cpu.phys(ret_cs, ret_ip);
        self.gfx.enter(call, ret, sp.wrapping_add(4), &self.hw);
    }

    /// The game is entering one of its music driver's entry points.
    fn on_music_call(&mut self, entry: usize) {
        use music::MusicEvent::*;
        let c = &self.cpu;
        let e = match entry {
            0 => {
                let (seg, off) = (c.sregs[cpu::ES], c.regs[cpu::SI]);
                let data: Vec<u8> = (0..32u16).map(|i| self.mem_read(seg, off.wrapping_add(i))).collect();
                let song = self.music.identify(self.fs.as_mut(), &data);
                Play { song }
            }
            1 => Stop,
            2 => Resume,
            3 => Fade { ticks: c.regs[AX], volume: c.reg8(3), balance: c.reg8(7) },
            _ => Volume { volume: c.reg8(0), balance: c.reg8(4) },
        };
        let now = self.now_ns();
        if let Play { song } = e {
            self.hw.audio_catch_up(now);
            self.hw.audio.opl_muted = song != 0 && self.replaced_songs & (1 << song) != 0;
            self.hw.audio.reset_opl_quiet(now);
        }
        self.music.push(now, e);
    }
}

/// What the game's music system is doing, read from game memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MusicState {
    /// Song the game last started and has not stopped (see [`SONG_NAMES`]);
    /// 0 = none or unrecognized.
    pub song: u8,
    /// Driver status: bit 7 playing, bit 6 fading.
    pub status: u8,
    /// A digitized voice/effect is playing on the Sound Blaster.
    pub voice: bool,
    /// Milliseconds since the FM music last produced sound (muted or not):
    /// a long quiet while a song is "playing" means it ended on its own.
    pub quiet_ms: u32,
    /// FM music level on the Sound Blaster Pro mixer (left high nibble):
    /// how loud the game currently wants its music.
    pub fm_volume: u8,
}

/// Song numbers used by the game, in its resource order.
pub const SONG_NAMES: [&str; 10] = ["SEKENCE", "WATER", "WORMSUIT", "WORMINTR", "WARSONG", "MORNING", "SIETCHM", "BAGDAD", "ARRAKIS", "CRYOMUS"];

impl Machine {
    pub fn music_state(&self) -> MusicState {
        MusicState {
            song: self.music.current,
            status: self.mem_read(GAME_DS, GAME_MUSIC_STATUS),
            voice: self.hw.audio.sb_playing(),
            quiet_ms: (self.hw.audio.opl_quiet_ns(self.now_ns()) / 1_000_000).min(u32::MAX as u64) as u32,
            fm_volume: self.hw.audio.fm_volume(),
        }
    }
}

/// Diagnostics: `TRACE_IRQ=INSN` prints every interrupt taken, device
/// update, idle skip and sound port write from that instruction count on
/// (stderr), to find where two runs part.
fn trace_irq_from() -> Option<u64> {
    static FROM: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *FROM.get_or_init(|| std::env::var("TRACE_IRQ").ok().and_then(|v| v.parse().ok()))
}
