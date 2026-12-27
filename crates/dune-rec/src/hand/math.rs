//! Arithmetic helpers: the latitude table, random numbers, register save/restore.

use super::entry;
use super::pure;
use super::{Ctx, W, entered, globals as g, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CX, DI, DX, SI, SP, SS, Width},
    rec::Bail,
};

/// `tablat_lookup_from_bx_to_ax_bp` (B5A0): row BX of the latitude table
/// ([`g::LATITUDE_TABLE`], 8 bytes a row). BX is signed; a negative one
/// reads row -BX and negates its first word.
///
/// Exit: AX = value, BP = 2 × scale, BX unchanged. Flags from `shl bp, 1`.
pub fn latitude_lookup(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb5a0)?;
    let mut c = Ctx::new(m);
    let bx = c.reg(BX);
    let offset = bx.wrapping_mul(8);
    let negative = offset & 0x8000 != 0;
    c.run(0xb5a0, if negative { 12 } else { 10 })?;
    // push bx ... pop bx: the slot stays written below SP.
    c.below_sp(1, bx);
    // The flags go through the original's operations (a shift leaves some
    // of them as the previous operation set them).
    let entry = if negative {
        let e = pure::neg(W, offset);
        c.set_flag(CF, offset != 0);
        e
    } else {
        offset
    };
    let value = c.word(g::LATITUDE_TABLE.wrapping_add(entry));
    let scale = c.word(g::LATITUDE_TABLE.wrapping_add(entry).wrapping_add(2));
    let ax = if negative {
        let v = pure::neg(W, value);
        c.set_flag(CF, value != 0);
        v
    } else {
        value
    };
    c.set_reg(AX, ax);
    let bp = pure::shl1(W, scale, 1);
    c.set_reg(BP, bp);
    c.ret()
}

/// [`latitude_lookup`] called: row BX of the latitude table: its value (AX), twice its scale (BP).
pub(super) fn latitude_row(c: &mut Ctx, ret: u16) -> Result<(u16, u16), Bail> {
    c.call(entry::LATITUDE_LOOKUP, ret)?;
    Ok((c.reg(AX), c.reg(BP)))
}

/// `shl_cx_and_dx` (DB44): shifts CX and DX left by AL.
///
/// Exit: AX = CX = CX << AL, DX = DX << AL (counts mod 32). Flags from the
/// shift of DX (none changed for a zero count).
pub fn shl_cx_and_dx(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xdb44)?;
    let mut c = Ctx::new(m);
    c.run(start, 5)?;
    let count = c.reg8(r8::AL); // xchg cx, ax: CL is the old AL
    let cx = c.reg(CX);
    let shifted = pure::shl(W, cx, count);
    let dx = c.reg(DX);
    let dx = pure::shl(W, dx, count);
    c.set_reg(AX, shifted);
    c.set_reg(CX, shifted);
    c.set_reg(DX, dx);
    c.ret()
}

/// The shared tail of `sub_e16f` and its three variants (E173): given the
/// differences AX (along) and SI (across, before taking its absolute
/// value), a score for something ahead: AX + 2 × |SI| when AX ≥ 6 (signed)
/// and |SI| < 32h, else AX = SI = FFFFh (out of range).
///
/// `prefix` counts the variant's instructions before E173; `ops` does them
/// (with their flags) once the stretch is known not to bail; `along` and
/// `across` are what they leave in AX and SI.
fn nearness(
    c: &mut Ctx,
    entry: u16,
    prefix: u32,
    along: u16,
    across: u16,
    ops: impl FnOnce(&mut Ctx),
) -> Result<(), Bail> {
    let across_negative = across & 0x8000 != 0; // jns, on the last `sub si`
    let abs_across = if across_negative { across.wrapping_neg() } else { across };
    let too_close = (along as i16) < 6;
    let too_wide = abs_across >= 0x32;
    let n = prefix + 1 + across_negative as u32 + 2 + if too_close { 0 } else { 2 } + 3;
    c.run(entry, n)?;
    ops(c);
    if across_negative {
        c.neg(W, across);
    }
    c.cmp(W, along, 6);
    if !too_close {
        c.cmp(W, abs_across, 0x32);
    }
    if too_close || too_wide {
        c.set_reg(AX, 0xffff);
        c.set_reg(SI, 0xffff);
    } else {
        let a = c.add(W, along, abs_across);
        let a = c.add(W, a, abs_across);
        c.set_reg(AX, a);
        c.set_reg(SI, abs_across);
    }
    c.ret()
}

/// `sub_e16f`: how near a UI element lies right of the cursor (along = AX - DX, across = SI - BX); the right entry of the keyboard-move table at DFA7h.
pub fn nearness_right(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe16f)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    nearness(&mut c, start, 2, ax.wrapping_sub(dx), si.wrapping_sub(bx), |_| {
    })
}

/// `sub_e18c`: how near a UI element lies left of the cursor (along = DX - AX, across = SI - BX); the left entry of the keyboard-move table at DFA7h.
pub fn nearness_left(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe18c)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    nearness(&mut c, start, 4, dx.wrapping_sub(ax), si.wrapping_sub(bx), |_| {
        let _ = pure::sub(W, ax, dx);
    })
}

/// `sub_e192`: how near a UI element lies above of the cursor (along = BX - SI, across = AX - DX); the up entry of the keyboard-move table at DFA7h.
pub fn nearness_up(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe192)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    nearness(&mut c, start, 5, bx.wrapping_sub(si), ax.wrapping_sub(dx), |_| {
        let _ = pure::sub(W, si, bx);
    })
}

/// `sub_e19b`: how near a UI element lies below of the cursor (along = SI - BX, across = AX - DX); the down entry of the keyboard-move table at DFA7h.
pub fn nearness_down(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe19b)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    nearness(&mut c, start, 4, si.wrapping_sub(bx), ax.wrapping_sub(dx), |_| {
    })
}

/// `save_regs` (E270): pushes BX, CX, DX, SI, DI, BP for its caller, under
/// AX, which takes the place of its own return address. `restore_regs`
/// undoes it. Registers and flags unchanged.
pub fn save_regs(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe270)?;
    let mut c = Ctx::new(m);
    c.run(start, 12)?;
    let ret_slot = c.reg(SP);
    let ret = c.word_in(SS, ret_slot);
    for r in [BX, CX, DX, SI, DI, BP] {
        let v = c.reg(r);
        c.push(v);
    }
    let ax = c.reg(AX);
    c.set_word_in(SS, ret_slot, ax);
    c.push(ret); // push ax (the return address); ret
    c.ret()
}

/// `restore_regs` (E283): pops what `save_regs` pushed: BP, DI, SI, DX, CX,
/// BX, then AX from under them, and returns over it. Flags unchanged.
pub fn restore_regs(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe283)?;
    let mut c = Ctx::new(m);
    c.run(start, 10)?;
    let ret = c.pop();
    let ax_slot = c.reg(SP).wrapping_add(0x0c);
    let ax = c.word_in(SS, ax_slot);
    c.set_word_in(SS, ax_slot, ret);
    c.set_reg(AX, ax);
    for r in [BP, DI, SI, DX, CX, BX] {
        let v = c.pop();
        c.set_reg(r, v);
    }
    c.ret()
}

/// The game's linear congruential generator: seed = seed × `factor` + 1
/// (mod 2^16); returns AL = the new seed's high byte, AH = byte 2 of the
/// product. Flags from the `inc`.
fn lcg(c: &mut Ctx, seed_at: u16, factor: u16) -> u16 {
    let before = c.word(seed_at);
    let dx = c.reg(DX);
    c.push(dx);
    let seed = c.word(seed_at);
    c.set_reg(AX, seed);
    c.mul16(factor); // DX:AX = seed × factor
    let ax = c.reg(AX);
    let seed = c.inc(W, ax);
    c.set_word(seed_at, seed);
    let dl = c.reg8(r8::DL);
    c.set_reg(AX, (dl as u16) << 8 | seed >> 8);
    let dx = c.pop();
    c.set_reg(DX, dx);
    before
}

/// The draw just made noted for the check of the native rules, as the
/// display's when it is (by where it returns to: `world::drew`).
fn drew(c: &mut Ctx, which: u8, before: u16, seed_at: u16) {
    if super::world::checking() {
        let (after, ret) = (c.word(seed_at), c.word_in(SS, c.reg(SP)));
        super::world::drew(c.m, which, before, after, ret);
    }
}

/// `rand` (E3CC): the next random word (see [`lcg`]); DX kept.
///
/// The frame tasks the timer's handler runs draw from it too: the seed is
/// read and written each right after a stretch of its instruction alone
/// (see `ticks.rs`).
pub fn rand(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe3cc)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let dx = c.reg(DX);
    c.push(dx);
    c.run(0xe3cd, 1)?;
    let seed = c.word(g::RAND_SEED);
    let before = seed;
    c.set_reg(AX, seed);
    c.run(0xe3d0, 3)?;
    c.mul16(0xcbd1);
    let ax = c.reg(AX);
    let seed = pure::inc(W, ax);
    c.set_reg(AX, seed);
    c.run(0xe3d6, 1)?;
    c.set_word(g::RAND_SEED, seed);
    c.run(0xe3d9, 4)?;
    let dl = c.reg8(r8::DL);
    c.set_reg(AX, (dl as u16) << 8 | seed >> 8);
    let dx = c.pop();
    c.set_reg(DX, dx);
    drew(&mut c, 0, before, g::RAND_SEED);
    c.ret()
}

/// [`rand`] called: the next random word (AX).
pub(super) fn random_word(c: &mut Ctx, ret: u16) -> Result<u16, Bail> {
    c.call(entry::RAND, ret)?;
    Ok(c.reg(AX))
}

/// `rand_masked` (E3B7): a random word from the second generator, ANDed
/// with BX; ZF set when it is 0 (its callers read ZF alone). DX kept.
pub fn rand_masked(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe3b7)?;
    let mut c = Ctx::new(m);
    c.run(start, 11)?;
    let before = lcg(&mut c, g::RAND_MASKED_SEED, 0xe56d);
    drew(&mut c, 1, before, g::RAND_MASKED_SEED);
    let (ax, bx) = (c.reg(AX), c.reg(BX));
    let r = ax & bx;
    c.set_reg(AX, r);
    c.ret_zf(r == 0)
}

/// [`rand_masked`] called: a random word ANDed with BX (AX).
pub(super) fn random_masked(c: &mut Ctx, mask: u16, ret: u16) -> Result<u16, Bail> {
    c.set_reg(BX, mask);
    c.call(entry::RAND_MASKED, ret)?;
    Ok(c.reg(AX))
}

/// [`rand_masked`] called: whether the random word ANDed with BX is 0 (AX = it).
pub(super) fn rand_masked_zero(c: &mut Ctx, mask: u16, ret: u16) -> Result<bool, Bail> {
    c.set_reg(BX, mask);
    c.call_zf(0xe3b7, ret)
}

/// `loc_0e3df`: a random number 0..=BX from the third generator (factor
/// CBD1h, as [`rand`]): drawn under the next power of two, again while
/// above BX. AX = it (0 when BX is 0); CX, DX kept. Flags from the last
/// `cmp ax, bx` (from `or ax, ax` when BX is 0).
pub fn rand_below(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe3df)?;
    let mut c = Ctx::new(m);
    let bx = c.reg(BX);
    if bx == 0 {
        c.run(start, 8)?;
        let (cx, dx) = (c.reg(CX), c.reg(DX));
        c.push(cx);
        c.push(dx);
        c.set_reg(AX, 0);
        c.pop();
        c.pop();
        return c.ret();
    }
    let bits = 16 - bx.leading_zeros();
    let mask = (0xffffu32 << bits) as u16 ^ 0xffff;
    // The draws, purely, to count them.
    let mut seed = c.word(g::RAND_BELOW_SEED);
    let before = seed;
    let mut draws = 0;
    loop {
        draws += 1;
        let p = seed as u32 * 0xcbd1;
        seed = (p as u16).wrapping_add(1);
        let v = ((p >> 16) as u16 & 0xff) << 8 | seed >> 8;
        if v & mask <= bx {
            break;
        }
    }
    c.run(start, 7 + 3 * bits + 10 * draws + 3)?;
    let (cx, dx) = (c.reg(CX), c.reg(DX));
    c.push(cx);
    c.push(dx);
    let mut ax = bx;
    let mut m = 0xffffu16;
    loop {
        m = pure::shl1(W, m, 1);
        ax = pure::shr1(W, ax, 1);
        if ax == 0 {
            break;
        }
    }
    let m = !m;
    c.set_reg(CX, m);
    let mut v;
    loop {
        let seed = c.word(g::RAND_BELOW_SEED);
        c.set_reg(AX, seed);
        c.set_reg(DX, 0xcbd1);
        c.mul16(0xcbd1);
        let lo = c.reg(AX);
        let seed = pure::inc(W, lo);
        c.set_word(g::RAND_BELOW_SEED, seed);
        let dl = c.reg8(r8::DL);
        v = (dl as u16) << 8 | seed >> 8;
        v = pure::and(W, v, m);
        if v <= bx {
            break;
        }
    }
    c.set_reg(AX, v);
    let dx = c.pop();
    c.set_reg(DX, dx);
    let cx = c.pop();
    c.set_reg(CX, cx);
    drew(&mut c, 2, before, g::RAND_BELOW_SEED);
    c.ret()
}

/// [`rand_below`] called: a random number 0..=BX (AX).
pub(super) fn random_upto(c: &mut Ctx, max: u16, ret: u16) -> Result<u16, Bail> {
    c.set_reg(BX, max);
    c.call(entry::RAND_BELOW, ret)?;
    Ok(c.reg(AX))
}


/// `loc_00cf2`: AX (after `add al, bl`) rotated right by 5, AH then
/// shifted right by 3: BH = AH, DH = AL; BL, DL their old high bytes.
/// CL = 3.
pub fn unpack_unsigned(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0cf2)?;
    let mut c = Ctx::new(m);
    c.run(start, 10)?;
    unpack(&mut c);
    c.ret()
}

/// [`unpack_unsigned`]'s instructions (counted by the caller).
fn unpack(c: &mut Ctx) {
    let (ax, bx, dx) = (c.reg(AX), c.reg(BX), c.reg(DX));
    let al = c.add(Width::B, ax & 0xff, bx & 0xff);
    let ax = c.m.cpu.shift(1, Width::W, (ax & 0xff00 | al) as u32, 5) as u16; // ror ax, 5
    let ah = c.m.cpu.shift(5, Width::B, (ax >> 8) as u32, 3) as u16; // shr ah, 3
    let ax = ah << 8 | ax & 0xff;
    c.set_reg(AX, ax);
    c.set_reg8(r8::CL, 3);
    c.set_reg(BX, ah << 8 | bx >> 8);
    c.set_reg(DX, (ax & 0xff) << 8 | dx >> 8);
}

/// `loc_00cea`: [`unpack_unsigned`] of DL (signed: of -DL, DH negated after)
/// with AH = 0.
pub fn unpack_signed(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0cea)?;
    let mut c = Ctx::new(m);
    let dl = c.reg8(r8::DL);
    let neg = dl & 0x80 != 0;
    c.run(start, if neg { 6 } else { 14 })?;
    c.set_reg(AX, 0);
    c.set_reg8(r8::AL, dl);
    if !neg {
        unpack(&mut c);
        return c.ret();
    }
    let al = pure::neg(Width::B, dl as u16);
    c.set_reg8(r8::AL, al as u8);
    c.call(entry::UNPACK_UNSIGNED, 0x0d0a)?;
    c.run(0x0d0a, 2)?;
    let dh = c.reg8(r8::DH);
    let dh = pure::neg(Width::B, dh as u16);
    c.set_reg8(r8::DH, dh as u8);
    c.ret()
}

/// `loc_0514e`: AL = the direction of (DX, BX) in 256ths of a turn,
/// from 20h·the smaller over the larger (signed), DX kept; CF clear (set,
/// AX untouched, for (0, 0)).
pub fn direction_256(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::CF;
    entered(start, 0x514e)?;
    let mut c = Ctx::new(m);
    let (bx, dx) = (c.reg(BX), c.reg(DX));
    let (nb, nd) = (bx & 0x8000 != 0, dx & 0x8000 != 0);
    let ax = if nb { bx.wrapping_neg() } else { bx };
    let cx = if nd { dx.wrapping_neg() } else { dx };
    let mut n = 3 + nb as u32 + 4 + nd as u32 + 2;
    // |DX|, |BX| (AX, CX; DI the DX kept).
    let regs = |c: &mut Ctx| {
        c.set_reg(AX, ax);
        c.set_reg(DI, dx);
        c.set_reg(CX, cx);
    };
    if cx >= ax {
        n += 2;
        if cx < 1 {
            // (0, 0): CF set, nothing else.
            c.run(start, n + 1)?;
            regs(&mut c);
            c.set_flag(CF, true);
            return c.ret();
        }
        // Nearer the x axis: 20h · BX / DX, a quarter on.
        n += 7 + 3;
        c.run(start, n)?;
        regs(&mut c);
        c.set_reg(AX, 0x20);
        c.set_reg(CX, dx);
        c.m.cpu.mul_div(&mut c.m.hw, W, 5, bx as u32); // imul bx
        c.m.cpu.mul_div(&mut c.m.hw, W, 7, dx as u32); // idiv cx
        c.set_reg(DX, dx);
        let al = c.reg8(r8::AL).wrapping_add(if nd { 0xc0 } else { 0x40 });
        c.set_reg8(r8::AL, al);
        c.set_flag(CF, false);
        return c.ret();
    }
    // Nearer the y axis: -(20h · DX / BX), half a turn on for BX positive.
    n += 2 + 6 + (!nb) as u32 + 3;
    c.run(start, n)?;
    regs(&mut c);
    c.set_reg(AX, 0x20);
    c.m.cpu.mul_div(&mut c.m.hw, W, 5, dx as u32); // imul dx
    c.m.cpu.mul_div(&mut c.m.hw, W, 7, bx as u32); // idiv bx
    c.set_reg(DX, dx);
    let mut al = c.reg8(r8::AL);
    if !nb {
        al = al.wrapping_sub(0x80);
    }
    c.set_reg8(r8::AL, al.wrapping_neg());
    c.set_flag(CF, false);
    c.ret()
}

/// [`direction_256`] called: the direction of (DX, BX) in 256ths of a turn (AL).
pub(super) fn direction_of(c: &mut Ctx, ret: u16) -> Result<u8, Bail> {
    c.call(entry::DIRECTION_256, ret)?;
    Ok(c.reg(AX) as u8)
}

/// `loc_05133`: the direction from (DI, CX) to (DX, BX) in 256ths: the
/// deltas (halved when the y one is outside -80h..7Fh), y scaled by 256,
/// then [`direction_256`].
pub fn direction_between(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5133)?;
    let mut c = Ctx::new(m);
    let (bx, cx, dx, di) = (c.reg(BX), c.reg(CX), c.reg(DX), c.reg(DI));
    let by = cx.wrapping_sub(bx);
    let half = (by as i16) < -0x80 || (by as i16) >= 0x80;
    let n = 6 + if (by as i16) < -0x80 { 0 } else { 2 } + if half { 2 } else { 0 } + 2;
    c.run(start, n)?;
    let b = pure::sub(W, bx, cx);
    let mut b = pure::neg(W, b);
    let d = pure::sub(W, dx, di);
    let mut d = pure::neg(W, d);
    if half {
        b = c.m.cpu.shift(7, W, b as u32, 1) as u16;
        d = c.m.cpu.shift(7, W, d as u32, 1) as u16;
    }
    c.set_reg(DX, d);
    c.set_reg(BX, (b & 0xff) << 8);
    direction_256(c.m, 0x514e)
}

/// The shared tail of the four diagonal variants (E1A8h): given AX (along)
/// and SI (across), both at least 6 (signed): AX = |along - across|, SI
/// across; else AX = SI = FFFFh (out of range). Flags as the original's
/// last instruction leaves them. `prefix` counts the variant's own
/// instructions before E1A8h.
fn diagonal(c: &mut Ctx, entry: u16, prefix: u32, along: u16, across: u16) -> Result<(), Bail> {
    let too_close = (along as i16) < 6;
    let too_wide = !too_close && (across as i16) < 6;
    let d = along.wrapping_sub(across);
    let d_negative = d & 0x8000 != 0;
    let n = prefix
        + 2
        + if too_close {
            3
        } else if too_wide {
            2 + 3
        } else {
            2 + 2 + d_negative as u32 + 1
        };
    c.run(entry, n)?;
    c.cmp(W, along, 6);
    if !too_close {
        c.cmp(W, across, 6);
    }
    if too_close || too_wide {
        c.set_reg(AX, 0xffff);
        c.set_reg(SI, 0xffff);
        return c.ret();
    }
    let d = c.sub(W, along, across);
    let d = if d_negative { c.neg(W, d) } else { d };
    c.set_reg(AX, d);
    c.set_reg(SI, across);
    c.ret()
}

/// `loc_0e1a2`: how near a UI element lies up and right of the cursor (along = AX - DX, across = BX - SI); the up-right entry of the keyboard-move table at DFA7h.
pub fn nearness_up_right(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe1a2)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    diagonal(&mut c, start, 3, ax.wrapping_sub(dx), bx.wrapping_sub(si))
}

/// `loc_0e1b9`: how near a UI element lies up and left of the cursor (along = DX - AX, across = BX - SI); the up-left entry of the keyboard-move table at DFA7h.
pub fn nearness_up_left(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe1b9)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    diagonal(&mut c, start, 5, dx.wrapping_sub(ax), bx.wrapping_sub(si))
}

/// `loc_0e1c3`: how near a UI element lies down and left of the cursor (along = DX - AX, across = SI - BX); the down-left entry of the keyboard-move table at DFA7h.
pub fn nearness_down_left(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe1c3)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    diagonal(&mut c, start, 4, dx.wrapping_sub(ax), si.wrapping_sub(bx))
}

/// `loc_0e1cb`: how near a UI element lies down and right of the cursor (along = AX - DX, across = SI - BX); the down-right entry of the keyboard-move table at DFA7h.
pub fn nearness_down_right(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xe1cb)?;
    let mut c = Ctx::new(m);
    let (ax, bx, dx, si) = (c.reg(AX), c.reg(BX), c.reg(DX), c.reg(SI));
    diagonal(&mut c, start, 3, ax.wrapping_sub(dx), si.wrapping_sub(bx))
}
