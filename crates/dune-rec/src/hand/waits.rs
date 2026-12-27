//! Waits on the timer: the PIT interrupt moves [0CE7Ah] on; these loops
//! read it until it has moved far enough. Each read is its own stretch,
//! so the port bails (or, in a shadow replay, settles the interrupt) at
//! the tick, as the original meets it.

use super::sound;
use super::frame;
use super::entry;
use super::globals as g;
use super::pure;
use super::{B, Ctx, W, r8, entered};
use pc::{
    Machine,
    cpu::{AX, BX, CF, CX, DI, IF, SI},
    rec::Bail,
};


/// `pushf` then `sti`; `hold`: the STI is the last instruction counted so
/// far, so its one-instruction hold is still on (else the next instruction
/// is already in the `run`, and the hold is over).
fn pushf_sti(c: &mut Ctx, hold: bool) {
    let f = c.m.cpu.flags();
    c.push(f);
    if hold {
        c.sti();
    } else {
        c.set_flag(IF, true);
    }
}

/// `popf`.
fn popf(c: &mut Ctx) {
    let f = c.pop();
    c.m.cpu.set_flags(f);
}

/// `wait_a_bit` (E387): AX ticks of the timer, interrupts on meanwhile
/// (the flags kept); AX and CX kept.
pub fn wait_a_bit(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe387)?;
    let mut c = Ctx::new(m);
    let (ax, cx) = (c.reg(AX), c.reg(CX));
    if ax == 0 {
        c.run(0xe387, 4 + 3)?;
        c.push(ax);
        c.push(cx);
        c.set_reg(CX, 0);
        let cx = c.pop();
        c.set_reg(CX, cx);
        c.pop();
        return c.ret();
    }
    c.run(0xe387, 4 + 2)?;
    c.push(ax);
    c.push(cx);
    c.set_reg(CX, ax);
    pushf_sti(&mut c, true);
    let mut n = ax;
    loop {
        c.run(0xe38f, 1)?;
        let t0 = c.timer();
        c.set_reg(AX, t0);
        // The ticks are read right after a stretch of their instruction
        // alone (see `ticks.rs`).
        loop {
            c.run(0xe393, 1)?;
            let t = c.timer();
            c.cmp(W, t0, t);
            c.run(0xe398, 1)?;
            if t != t0 {
                break;
            }
        }
        c.run(0xe39a, 1)?;
        n = n.wrapping_sub(1);
        c.set_reg(CX, n);
        if n == 0 {
            break;
        }
    }
    c.run(0xe39c, 4)?;
    popf(&mut c);
    let cx = c.pop();
    c.set_reg(CX, cx);
    let ax = c.pop();
    c.set_reg(AX, ax);
    c.ret()
}

/// [`wait_a_bit`] called: AX ticks of the timer.
pub(super) fn wait_ticks(c: &mut Ctx, ticks: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(AX, ticks);
    c.call(entry::WAIT_A_BIT, ret)
}

/// `wait_interruptable` (DDB0): AX ticks, or until a key or click
/// (`loc_0dd63` gives CF; then CF set). Registers kept (`save_regs` /
/// `restore_regs`), [0CEE8h] 0, the head drawn first unless [227Dh]
/// (`loc_0d64e`), the scancode cleared at the end (`kb_clear_scancode`).
/// Without an input, CF clear and NZ (`or al, 1`).
pub fn wait_interruptable(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xddb0)?;
    wait_at_ddb0(&mut Ctx::new(m))
}

/// [`wait_interruptable`] called: AX ticks, or until a key or click.
pub(super) fn wait_or_input(c: &mut Ctx, ticks: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(AX, ticks);
    c.call(entry::WAIT_INTERRUPTABLE, ret)
}

fn wait_at_ddb0(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0xddb0, 1)?;
    c.call(entry::SAVE_REGS, 0xddb3)?;
    let k = c.byte(g::CINEMATIC);
    c.run(0xddb3, 4 + (k == 0) as u32)?;
    let ax = c.reg(AX);
    c.push(ax);
    c.set_byte(g::KEY_HIT, 0);
    c.cmp(B, k as u16, 0);
    if k == 0 {
        c.call(entry::HIGHLIGHT_AT_ORIGIN, 0xddc3)?;
    }
    c.run(0xddc3, 4)?;
    c.set_reg(SI, 0xffff);
    c.set_reg(DI, 0xffff);
    let cx = c.pop();
    c.set_reg(CX, cx);
    c.sti();
    // The ticks, read right after a stretch of their instruction alone
    // (see `ticks.rs`).
    loop {
        c.run(0xddca, 1)?;
        let t0 = c.timer();
        c.push(t0);
        c.run(0xddce, 2)?;
        let cx = c.reg(CX);
        c.push(cx);
        let input = frame::user_input(c, 0xddd2)?;
        c.run(0xddd2, 3 + (!input) as u32)?;
        let cx = c.pop();
        c.set_reg(CX, cx);
        let t0 = c.pop();
        c.set_reg(AX, t0);
        if input {
            break;
        }
        c.set_reg(BX, t0);
        let d = loop {
            c.run(0xddd8, 1)?;
            c.set_reg(AX, t0);
            c.run(0xddda, 1)?;
            let t = c.timer();
            let d = c.sub(W, t0, t);
            c.set_reg(AX, d);
            c.run(0xdddf, 1)?;
            if d != 0 {
                break d;
            }
        };
        c.run(0xdde1, 2)?;
        let cx = c.add(W, cx, d);
        c.set_reg(CX, cx);
        if c.flag(CF) {
            continue;
        }
        c.run(0xdde5, 1)?;
        let al = c.or(B, d & 0xff, 1);
        c.set_reg8(r8::AL, al as u8);
        break;
    }
    c.run(0xdde7, 2)?;
    let f = c.m.cpu.flags();
    c.push(f);
    c.call(entry::KB_CLEAR_SCANCODE, 0xddeb)?;
    c.run(0xddeb, 2)?;
    popf(c);
    c.call(entry::RESTORE_REGS, 0xddef)?;
    c.run(0xddef, 1)?;
    c.ret()
}

/// `wait_for_pcm_voice_interruptable` (DDF0): with the voice off
/// ([0DBCDh] negative), NZ at once; with no voice playing (`loc_0aba3`
/// gives ZF), [`wait_interruptable`]; else until the voice ends (NZ) or a
/// key or click (`loc_0dd63`: CF).
pub fn wait_for_pcm_voice(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xddf0)?;
    let mut c = Ctx::new(m);
    let v = c.sound_state().present;
    c.run(0xddf0, 2)?;
    c.cmp(B, v as u16, 0);
    if v & 0x80 != 0 {
        return nz_ret(&mut c, 0xde07);
    }
    c.run(0xddf7, 1)?;
    if !sound::voice_file_open(&mut c, 0xddfa)? {
        c.run(0xddfa, 1)?;
        return wait_at_ddb0(&mut c);
    }
    c.run(0xddfa, 2)?;
    // Until the voice file closes, or a key or click.
    while sound::voice_file_open(&mut c, 0xddff)? {
        c.run(0xddff, 2)?;
        if frame::user_input(&mut c, 0xde04)? {
            c.run(0xde04, 2)?;
            return c.ret();
        }
        c.run(0xde04, 2)?;
    }
    c.run(0xddff, 1)?;
    nz_ret(&mut c, 0xde07)
}

/// [`wait_for_pcm_voice`] called: whether a key or click cut the wait for the voice short.
pub(super) fn voice_wait_cut_short(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0xddf0, ret)
}

/// DE07h-DE0Bh: `push ax; or al, 1; pop ax; ret` (NZ, CF clear).
fn nz_ret(c: &mut Ctx, at: u16) -> Result<(), Bail> {
    c.run(at, 4)?;
    let ax = c.reg(AX);
    c.push(ax);
    c.or(B, ax & 0xff, 1);
    c.pop();
    c.ret()
}

/// `audio_test_frequency` (A87E), with interrupts on (the flags kept):
/// unless `loc_0ae2f` gives ZF, the voice stopped, voice 0Bh started and
/// the sound driver's function at [3991h] called with SI 3811h; then the
/// ticks until `loc_0a9e7` gives NZ, times 800h, as [2884h] (low) and
/// [2882h] (high).
pub fn audio_test_frequency(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa87e)?;
    let mut c = Ctx::new(m);
    c.run(0xa87e, 3)?;
    pushf_sti(&mut c, false);
    if !sound::pcm_enabled(&mut c, 0xa883)? {
        c.run(0xa883, 3)?;
        popf(&mut c);
        return c.ret();
    }
    c.run(0xa883, 2)?;
    c.call(entry::PCM_STOP_VOC, 0xa888)?;
    c.run(0xa888, 2)?;
    c.set_reg8(r8::AL, 0x0b);
    c.call(entry::OPEN_VOC_RESOURCE, 0xa88d)?;
    c.run(0xa88d, 1)?;
    c.set_reg(SI, 0x3811);
    c.interp(0xa890, 0xa894)?;
    c.run(0xa894, 1)?;
    let t0 = c.timer();
    c.push(t0);
    c.run(0xa898, 1)?;
    while sound::pcm_done(&mut c, 0xa89b)? {
        c.run(0xa89b, 2)?;
    }
    c.run(0xa89b, 2)?;
    let t = c.timer();
    c.set_reg(AX, t);
    c.run(0xa8a0, 8)?;
    let bx = c.pop();
    c.set_reg(BX, bx);
    let d = pure::sub(W, t, bx);
    c.set_reg(AX, d);
    c.set_reg(CX, 0x800);
    c.mul16(0x800);
    let (lo, hi) = (c.reg(AX), c.reg(pc::cpu::DX));
    c.set_word(g::LIP_SYNC_STEP_HIGH, hi);
    c.set_word(g::LIP_SYNC_STEP_LOW, lo);
    popf(&mut c);
    c.ret()
}

/// `loc_0e85c` (start-up): the PIT's speed measured. With interrupts off,
/// the handlers installed (`loc_0e913`), INT 8 pointed at E8B8h (which
/// sets CS:[0E8D4h]) until it has run once, then at `pit_timer_callback`;
/// the count CS:[0E8D2h] it measured, when both its bytes are set, gives
/// CS:[0EFD9h] (rounded count / 1745h, less 1, from 0 to 0Ah); then the
/// PIT set to 1745h (on into `set_pit_timer_frequency`).
pub fn measure_pit_speed(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{CS, DX, ES};
    entered(start, 0xe85c)?;
    let mut c = Ctx::new(m);
    c.run(0xe85c, 2)?;
    c.set_flag(IF, false);
    c.call(entry::INSTALL_INTERRUPT_HANDLERS, 0xe860)?;
    c.run(0xe860, 6)?;
    c.xor(W, 0, 0);
    c.set_reg(AX, 0);
    c.set_sreg(ES, 0);
    c.set_reg(DI, 0x20);
    c.set_word_in(ES, 0x20, 0xe8b8);
    pushf_sti(&mut c, true);
    loop {
        c.run(0xe86e, 2)?;
        let v = c.byte_in(CS, 0xe8d4);
        c.cmp(B, v as u16, 0);
        if v != 0 {
            break;
        }
    }
    let ax = c.word_in(CS, 0xe8d2);
    let (al, ah) = (ax & 0xff, ax >> 8);
    let measured = ah != 0 && al != 0;
    let (q, r) = (ax / 0x1745, ax % 0x1745);
    let up = measured && (r << 1) >= 0x1745;
    let q1 = q.wrapping_add(up as u16).wrapping_sub(1);
    let neg = q1 & 0x8000 != 0;
    let q2 = if neg { q1.wrapping_add(1) } else { q1 };
    let n = 5
        + if ah == 0 {
            0
        } else if al == 0 {
            2
        } else {
            2 + 6 + up as u32 + 2 + neg as u32 + 2 + (q2 >= 0x0a) as u32 + 1
        }
        + 1;
    c.run(0xe876, n)?;
    popf(&mut c);
    c.set_word_in(ES, 0x20, 0xef6a);
    c.set_reg(AX, ax);
    c.or(B, ah, ah);
    if ah != 0 {
        c.or(B, al, al);
    }
    if measured {
        c.set_reg(DX, r);
        c.set_reg(CX, 0x1745);
        // `div cx` (its flags are overwritten by the `shl` below).
        let d2 = c.shl1(W, r, 1);
        c.set_reg(DX, d2);
        let mut a = q;
        if up {
            a = pure::inc(W, a);
        }
        a = pure::dec(W, a);
        if neg {
            a = pure::inc(W, a);
        }
        c.cmp(W, a, 0x0a);
        if a >= 0x0a {
            a = (a & 0xff00) | 0x0a;
        }
        c.set_reg(AX, a);
        c.m.cpu.write8(&mut c.m.hw, CS, 0xefd9, a as u8);
    }
    c.set_reg(AX, 0x1745);
    c.jump(entry::SET_PIT_TIMER_FREQUENCY)
}
