//! HNM video files: reading and closing.

use super::entry;
use super::pure;
use super::{B, Ctx, W, entered, globals as g, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CX, DI, DS, DX, ES, SI, ZF},
    rec::Bail,
};

mod code {
    pub const HNM_PREFETCH: u16 = 0xcb1a;
    pub const HNM_DECODE_TYPED_CHUNK: u16 = 0xccf4;
}

/// Where the ring buffer of video data ends.
const RING_END: u16 = g::HNM_CE74;
/// The chunk tag of a frame without video (mm).
const NO_VIDEO_TAG: u16 = 0x6d6d;

/// `hnm_close_resource` (CA01): closes the video file, unless it is
/// DUNE.DAT's handle (videos inside it), and resets the frame counters.
/// Exit: CX = 0; flags from `xor cx, cx`.
pub fn hnm_close_resource(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xca01)?;
    let mut c = Ctx::new(m);
    let handle = c.word(g::HNM_FILE_HANDLE);
    c.run(start, if handle == 0 { 6 } else { 5 })?; // xor; xchg; or; je; xor cx; ret
    c.set_word(g::HNM_FILE_HANDLE, 0);
    c.set_reg(BX, handle);
    if handle != 0 {
        c.call(entry::HNM_RESET_FRAME_COUNTER, 0xca0e)?; // hnm_reset_frame_counter
        let dat = c.word(g::DUNE_DAT_HANDLE);
        c.run(0xca0e, if handle == dat { 4 } else { 3 })?; // cmp; je; xor cx; ret
        if handle != dat {
            c.set_reg8(r8::AH, 0x3e);
            c.interp(0xca16, 0xca18)?; // DOS close
            c.run(0xca18, 2)?;
        }
    }
    let cx = c.reg(CX);
    let zero = c.xor(W, cx, cx);
    c.set_reg(CX, zero);
    c.ret()
}

/// `hnm_read_bytes` (CDBF): reads CX bytes of the video at its file
/// position into the read buffer (DOS seek and read, again until a read
/// gives them all), then moves the position, the bytes left and both read
/// pointers on. CF set if no video file is open.
pub fn hnm_read_bytes(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xcdbf)?;
    let mut c = Ctx::new(m);
    let handle = c.word(g::HNM_FILE_HANDLE);
    c.run(start, if handle < 1 { 4 } else { 3 })?;
    c.set_reg(BX, handle);
    c.cmp(W, handle, 1); // the flags of the exit and of the seek's INT
    if handle < 1 {
        return c.ret();
    }
    let read = loop {
        c.run(0xcdc8, 4)?;
        let cx = c.reg(CX);
        c.push(cx);
        let offset = c.video_state().file_offset;
        let (low, high) = (offset as u16, (offset >> 16) as u16);
        c.set_reg(CX, high);
        c.set_reg(DX, low);
        c.set_reg(AX, 0x4200);
        c.interp(0xcdd4, 0xcdd6)?; // DOS seek
        c.run(0xcdd6, 4)?;
        let cx = c.pop();
        c.set_reg(CX, cx);
        let ds = c.sreg(DS);
        c.push(ds);
        let (buf, seg) = (c.video_state().fill[0], c.video_state().fill[1]);
        c.set_reg(DX, buf);
        c.set_sreg(DS, seg);
        c.set_reg8(r8::AH, 0x3f);
        c.interp(0xcdde, 0xcde0)?; // DOS read
        let (got, wanted) = (c.reg(AX), c.reg(CX));
        if got >= wanted {
            break got;
        }
        c.run(0xcde0, 3)?; // pop ds; cmp; jb
        let ds = c.pop();
        c.set_sreg(DS, ds);
        c.cmp(W, got, wanted); // the flags of the next seek's INT
    };
    c.run(0xcde0, 9)?;
    let ds = c.pop();
    c.set_sreg(DS, ds);
    // The bytes left (32 bits) go down, the file offset up, and the two
    // read pointers (the exit's flags but CF are the last `add`'s).
    c.update_video_state(|t| {
        t.file_left = t.file_left.wrapping_sub(read as u32);
        t.file_offset = t.file_offset.wrapping_add(read as u32);
    });
    let v = c.video_state().fill[0].wrapping_add(read);
    c.update_video_state(|t| t.fill[0] = v);
    // `buffered` is the timer's handler's too: right after its `add`.
    let v = c.video_state().buffered;
    let v = c.add(W, v, read);
    c.update_video_state(|t| t.buffered = v);
    c.run(0xcdff, 2)?;
    c.ret_cf(false)
}

/// [`hnm_read_bytes`] called: whether a video file was open to read from.
pub(super) fn video_bytes_read(c: &mut Ctx, count: u16, ret: u16) -> Result<bool, Bail> {
    c.set_reg(CX, count);
    Ok(!c.call_cf(0xcdbf, ret)?)
}

/// `loc_0ca59`: the frame's tick from now.
pub fn hnm_reset_frame_tick(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xca59)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let t = c.timer();
    c.set_reg(AX, t);
    c.run(0xca5c, 2)?;
    c.update_video_state(|v| v.frame_tick = t);
    c.ret()
}

/// `loc_0ca8f`: prefetches the video's data, the video flags' bit 7 noted
/// at [`g::HNM_FLAG_MSB`] for the while.
pub fn hnm_prefetch_flagged(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xca8f)?;
    let mut c = Ctx::new(m);
    // The timer's handler reads the byte (whether it renders a frame): it
    // is written right after a stretch of its `mov` alone (see `ticks.rs`).
    c.run(start, 2)?;
    let flags = c.video_state().flags;
    let msb = pure::and(B, flags as u16, 0x80) as u8;
    c.set_reg8(r8::AL, msb);
    c.run(0xca94, 1)?;
    c.set_byte(g::HNM_FLAG_MSB, msb);
    c.run(0xca97, 1)?;
    c.call(code::HNM_PREFETCH, 0xca9a)?;
    c.run(0xca9a, 1)?;
    c.set_byte(g::HNM_FLAG_MSB, 0);
    c.run(0xca9f, 1)?;
    c.ret()
}

/// `loc_0ca9a`: clears [`g::HNM_FLAG_MSB`].
pub fn hnm_clear_flag_msb(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xca9a)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.set_byte(g::HNM_FLAG_MSB, 0);
    c.run(0xca9f, 1)?;
    c.ret()
}

/// `loc_0caa0`: decodes the next frame's video chunk when it is all in the
/// buffer (nothing left to fetch, and its size within what was read, or a
/// frame without video), into the front buffer (the back buffer with
/// flag 40h). CF set (AX unchanged) when it is not; ZF set when nothing
/// was left to fetch and nothing read, or when it was decoded (AX 0). Its
/// callers read those two.
pub fn hnm_decode_frame_if_read(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xcaa0)?;
    let mut c = Ctx::new(m);
    let pending = c.video_state().pending_frame[1];
    if pending > 0 {
        c.run(start, 3)?;
        c.set_flag(ZF, false);
        return c.ret_cf(false);
    }
    let read = c.video_state().buffered;
    if read == 0 {
        c.run(start, 6)?;
        c.set_reg(CX, read);
        c.set_flag(ZF, true);
        return c.ret_cf(true);
    }
    let (si, seg) = (c.video_state().next_chunk[0], c.video_state().next_chunk[1]);
    let size = c.word_at(seg, si);
    let tag = c.word_at(seg, si.wrapping_add(2));
    let no_video = tag == NO_VIDEO_TAG;
    if !no_video && read < size {
        c.run(start, 2 + 3 + 4 + 3)?;
    } else {
        let back = c.video_state().flags & 0x40 != 0;
        c.run(start, 2 + 3 + 4 + if no_video { 0 } else { 2 } + 3 + back as u32 + 1)?;
    }
    c.set_reg(CX, read);
    c.set_reg(SI, si);
    c.set_sreg(ES, seg);
    c.lods(W, ES);
    if !no_video && read < size {
        c.set_flag(ZF, false);
        return c.ret_cf(true);
    }
    let front = c.screen_buffers().front;
    c.set_reg(BP, front);
    let flags = c.video_state().flags;
    if flags & 0x40 != 0 {
        let back = c.word(g::BACKBUFFER);
        c.set_reg(BP, back);
    }
    c.call(code::HNM_DECODE_TYPED_CHUNK, 0xcad1)?;
    c.run(0xcad1, 2)?;
    c.set_reg(AX, 0);
    c.set_flag(ZF, true);
    c.ret_cf(false)
}

/// [`hnm_decode_frame_if_read`] called: whether the next frame's video chunk was all read (and so decoded).
pub(super) fn frame_decoded(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    Ok(!c.call_cf(0xcaa0, ret)?)
}

/// `loc_0cc0c`: SI (a chunk's start) on by AX, its size; past the ring's
/// end (or wrapping) the read pointer goes back to 0 and what it was is
/// noted as the ring's used end (`wrapped_at`). Then the next part's size
/// (`part_size`) = AX - 2 and one more
/// frame counted.
pub fn hnm_advance_chunk(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xcc0c)?;
    let mut c = Ctx::new(m);
    let (si, ax) = (c.reg(SI), c.reg(AX));
    let (end, carry) = si.overflowing_add(ax);
    let limit = c.word(RING_END);
    let wrap = carry || end > limit;
    c.run(start, if carry { 2 } else { 4 } + if wrap { 3 } else { 0 } + 4)?;
    let end = pure::add(W, si, ax);
    c.set_reg(SI, end);
    if wrap {
        let old = c.video_state().fill[0];
        c.update_video_state(|t| t.fill[0] = 0);
        c.set_reg(CX, old);
        c.update_video_state(|t| t.wrapped_at = old);
    }
    let size = pure::sub(W, ax, 2);
    c.set_reg(AX, size);
    c.update_video_state(|t| t.part_size = size);
    let n = c.video_state().fetched;
    let n = pure::inc(W, n);
    c.update_video_state(|t| t.fetched = n);
    c.ret()
}

/// `loc_0cc2b`: whether CX more bytes fit in the ring buffer: CF set when
/// they do not (the flags of the comparison that decided).
pub fn hnm_ring_has_room(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xcc2b)?;
    let mut c = Ctx::new(m);
    // The timer's handler takes chunks out of the ring (`next_chunk`,
    // `buffered`) while the game reads ahead: each is read right after a
    // stretch that ends with its instruction (see `ticks.rs`).
    c.run(start, 2)?;
    let (w, r, cx) = (c.video_state().fill[0], c.video_state().next_chunk[0], c.reg(CX));
    c.set_reg(AX, w);
    c.set_reg(BX, r);
    if w < r {
        let need = w.wrapping_add(cx).wrapping_add(0x12);
        c.run(0xcc32, 6 + (r < need) as u32)?; // cmp, jnb, add, add, cmp, jb, [ret]
        c.set_reg(AX, need);
        if r < need {
            c.set_flag(ZF, r == need);
            return c.ret_cf(r < need);
        }
        c.run(0xcc3f, 1)?;
    } else {
        c.run(0xcc32, 2 + 1)?;
    }
    let read = c.video_state().buffered;
    c.set_reg(AX, read);
    let (_, carry) = read.wrapping_add(0x0a).overflowing_add(cx);
    c.run(0xcc42, 3 + if carry { 1 } else { 2 })?;
    let a = c.add(W, read.wrapping_add(0x0a), cx); // a carry ends it
    c.set_reg(AX, a);
    if !carry {
        let v = c.video_state().wrapped_at;
        c.set_flag(ZF, v == a);
        c.set_flag(CF, v < a);
    }
    c.ret()
}

/// [`hnm_ring_has_room`] called: whether CX more bytes fit in the ring buffer.
pub(super) fn ring_has_room(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    Ok(!c.call_cf(0xcc2b, ret)?)
}

/// `loc_0cc4e`: past the chunk at the ring's read pointer: its size off
/// what was read, the pointer on by it (back to 0 past the ring's end);
/// the frame number on by one (to 1, and the last frame to FFFFh, after
/// the last).
pub fn hnm_consume_chunk(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xcc4e)?;
    let mut c = Ctx::new(m);
    let (si, seg) = (c.video_state().next_chunk[0], c.video_state().next_chunk[1]);
    let size = c.word_at(seg, si);
    let p = si.wrapping_add(2);
    let (end, carry) = p.overflowing_add(size);
    let limit = c.word(RING_END);
    let wrap = carry || end > limit;
    let frame = c.video_state().frame.wrapping_add(1);
    let last = c.video_state().last_frame;
    let over = frame > last;
    c.run(start, 5 + if carry { 0 } else { 2 } + if wrap { 3 } else { 0 } + 5 + if over { 2 } else { 0 } + 2)?;
    c.set_sreg(ES, seg);
    c.set_reg(SI, si);
    let size = c.lods(W, ES);
    let read = c.video_state().buffered;
    let read = pure::sub(W, read, size);
    c.update_video_state(|t| t.buffered = read);
    let end = pure::add(W, p, size);
    c.set_reg(SI, end);
    let mut ax = size;
    if wrap {
        let v = pure::sub(W, size, 2);
        c.update_video_state(|t| t.next_chunk[0] = v);
        ax = pure::xor(W, v, v);
    }
    let v = c.video_state().next_chunk[0];
    let v = pure::add(W, v, ax);
    c.update_video_state(|t| t.next_chunk[0] = v);
    let f = c.video_state().frame;
    let mut f = pure::inc(W, f);
    if over {
        f = 1;
        c.update_video_state(|t| t.last_frame = 0xffff);
    }
    c.set_reg(AX, f);
    c.update_video_state(|t| t.frame = f);
    c.ret()
}

/// `loc_0ce4b`: notes the video BX and frame AX.
pub fn hnm_note_video_and_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xce4b)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let (bx, ax) = (c.reg(BX), c.reg(AX));
    c.update_video_state(|t| t.video_open = bx);
    c.update_video_state(|t| t.stop_frame = ax);
    c.ret()
}

/// `IRULx_draw_or_clear_subtitle`: the subtitle entry SI ([3622h]) of the
/// table 35A8h (4 bytes each): an odd half-entry draws its sprite
/// ((SI - 35A8h) / 4) at (0, BEh); else the subtitle strip ED80h of the
/// buffer [0DBD8h] cleared (B40h words). Bails with DF set.
pub fn irulx_draw_or_clear_subtitle(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xcf4b)?;
    let mut c = Ctx::new(m);
    let si = c.reg(SI);
    let d = si.wrapping_sub(0x35a8);
    let draw = d & 2 != 0;
    if !draw && c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    // (Not drawing: the `rep stosw` iterations counted too.)
    c.run(start, 6 + if draw { 3 } else { 5 + 0xb40 })?;
    c.set_reg(AX, si);
    c.set_word(g::SUBTITLE_NEXT, si);
    let a = pure::sub(W, si, 0x35a8);
    let a = pure::shr1(W, a, 2);
    c.set_reg(AX, a);
    if draw {
        c.set_reg(BX, 0xbe);
        c.set_reg(DX, 0);
        return super::draw::draw_sprite_clobbering_bx_dx(c.m, 0xc22f);
    }
    c.set_reg(DI, 0xed80);
    let es = c.screen_buffers().screen;
    c.set_sreg(pc::cpu::ES, es);
    c.set_reg(AX, 0);
    c.set_reg(CX, 0xb40);
    c.rep_counted(0xab);
    c.run(0xcf6f, 1)?;
    c.ret()
}
