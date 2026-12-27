//! The game screen's UI: the talking head's animation, the
//! communication device, the sky, the sun and moon, location names, and
//! smaller game-logic steps they trigger.

use super::game::{UiElement, ui_flag};
use super::characters::{CharacterAt, character_flag, character_id as who};
use super::waits;
use super::sprites;
use super::screens;
use super::screen;
use super::resources;
use super::panels;
use super::gfx;
use super::frame;
use super::files;
use super::draw;
use super::video;
use super::time;
use super::records;
use super::cursor;
use super::voice;
use super::story;
use super::entry;
use super::pure;
use super::{B, Ctx, W, entered, globals as g, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CX, DI, DS, DX, ES, SI, SP, SS},
    rec::Bail,
};

mod code {
    pub const SET_SCREEN_AS_ACTIVE_FRAMEBUFFER: u16 = 0xc08e;
    pub const DRAW_SPRITE: u16 = 0xc2fd;
    pub const GET_SUBRESOURCE_POINTER: u16 = 0xc1f4;
    pub const HEAD_STEP: u16 = 0x17be;
    pub const COMM_DRAW_FLICKER: u16 = 0x27c9;
    pub const COMM_DRAW_GLOW_INDEX: u16 = 0x27b6;
    pub const ADJUST_SUB_RESOURCE_POINTERS: u16 = 0x0098;
    pub const SKY_PALETTE_FOR_GAME_TIME: u16 = 0x395c;
    pub const OPEN_SKY_OR_SKYDN_PALETTE: u16 = 0x3971;
    pub const SUB_398C: u16 = 0x398c;
    pub const SET_SKY_PALETTE: u16 = 0x388d;
    pub const SUB_3E80: u16 = 0x3e80;
    pub const SAVE_REGS: u16 = 0xe270;
    pub const RESTORE_REGS: u16 = 0xe283;
    pub const SUB_AD43: u16 = 0xad43;
    pub const GET_LOCATION_TYPE_STRING_OFFSET: u16 = 0x6231;
    pub const SUB_7085: u16 = 0x7085;
}

/// `adjust_sub_resource_pointers` (0098): turns the offset table at the
/// start of the resource at ES:DI (its first word: the table's size) into
/// pointers, by adding DI. Exit: DI past the table, CX = 0, AX the last;
/// BX = the resource; flags from the last `add`.
pub fn adjust_sub_resource_pointers(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0098)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let di = c.reg(DI);
    let size = c.word_in(ES, di);
    let n = pure::shr1(W, size, 1);
    c.set_reg(CX, n);
    c.set_reg(BX, di);
    loop {
        let left = c.reg(CX).wrapping_sub(1);
        c.run(0x009f, if left == 0 { 5 } else { 4 })?;
        let at = c.reg(DI);
        let offset = c.word_in(ES, at);
        let base = c.reg(BX);
        let p = pure::add(W, offset, base);
        c.set_reg(AX, p);
        c.stos(W);
        c.set_reg(CX, left);
        if left == 0 {
            return c.ret();
        }
    }
}

/// `intro_script_load_word` (093F): AX = the intro script's next word (in
/// the code segment), the script moved past it.
pub fn intro_script_load_word(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x093f)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let at = c.word(g::SCENE_SEQUENCE_OFFSET);
    c.set_reg(SI, at);
    c.lods(W, pc::cpu::CS);
    let si = c.reg(SI);
    c.set_word(g::SCENE_SEQUENCE_OFFSET, si);
    c.ret()
}

/// [`intro_script_load_word`] called: the intro script's next word (AX).
pub(super) fn next_script_word(c: &mut Ctx, ret: u16) -> Result<u16, Bail> {
    c.call(entry::INTRO_SCRIPT_LOAD_WORD, ret)?;
    Ok(c.reg(AX))
}

/// `ui_head_animate_up` (17E6): steps the talking head's animation up to
/// 0Ah, one step every 8 ticks, unless [11C9h] is set. Flags from the last
/// `cmp`.
pub fn ui_head_animate_up(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x17e6)?;
    let mut c = Ctx::new(m);
    loop {
        let blocked = c.travel().screen_kind;
        if blocked != 0 {
            c.run(0x17e6, 3)?;
            c.set_flag(CF, false);
            return c.ret();
        }
        let step = c.situation().head_animation_step;
        if step == 0x0a {
            c.run(0x17e6, 5)?;
            c.set_flag(CF, step < 0x0a);
            return c.ret();
        }
        c.run(0x17e6, 6)?;
        let step = pure::inc(B, step as u16) as u8;
        c.update_situation(|t| t.head_animation_step = step);
        c.call(code::HEAD_STEP, 0x17fb)?;
        c.run(0x17fb, 2)?;
        waits::wait_ticks(&mut c, 8, 0x1801)?;
        c.run(0x1801, 1)?;
    }
}

/// `set_map_click_handler`: the map's click handler to 2572h. AX = it.
pub fn set_map_click_handler(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xd95b)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    set_click_handler(&mut c)
}

fn set_click_handler(c: &mut Ctx) -> Result<(), Bail> {
    c.set_reg(AX, 0x2572);
    c.set_word(g::MAP_CLICK_HANDLER, 0x2572);
    c.ret()
}

/// `sub_19fc` (the people panel's close handler, BX at 1941h): no mouse rectangle;
/// the rectangle at 143Ch back from the second framebuffer; transition 12h
/// (`sub_c0d5`); the map's click handler.
pub fn close_people_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x19fc)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::CLEAR_SOME_MOUSE_RECT, 0x19ff)?;
    c.run(0x19ff, 3)?;
    c.set_reg(SI, 0x143c);
    c.push(0x143c);
    c.call(entry::COPY_RECT_FB2_TO_FB1_AT_SI, 0x1a06)?;
    c.run(0x1a06, 3)?;
    let si = c.pop();
    c.set_reg(SI, si);
    panels::transition_front_buffer(&mut c, 0x12, 0x1a0c)?;
    c.run(0x1a0c, 4)?; // jmp D95Bh; mov ax; mov; ret
    set_click_handler(&mut c)
}

/// `draw_moon_and_sun` (1A9B): sprite AX of the loaded sheet at the
/// position at SI (two words; none if x is 0) on the screen buffer,
/// clipped to the rectangle at 1EFEh (driver function 6). Exit: SI past
/// the position; AX kept; flags from `or dx, dx` when nothing is drawn.
pub fn draw_moon_and_sun(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1a9b)?;
    let mut c = Ctx::new(m);
    let si = c.reg(SI);
    let x = c.word_in(DS, si);
    c.run(start, if x == 0 { 9 } else { 10 })?;
    let ax = c.reg(AX);
    c.push(ax);
    let x = c.lods(W, DS);
    c.set_reg(DX, x);
    let y = c.lods(W, DS);
    c.set_reg(BX, y);
    let ax = c.pop();
    c.set_reg(AX, ax);
    if x == 0 {
        return c.ret();
    }
    let si = c.reg(SI);
    c.push(si);
    c.call(code::GET_SUBRESOURCE_POINTER, 0x1aab)?;
    c.run(0x1aab, 10)?;
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.sreg(ES);
    c.push(es);
    let screen = c.screen_buffers().screen;
    c.set_sreg(ES, screen);
    let sheet = c.pop();
    c.set_sreg(DS, sheet);
    let size = c.lods(W, DS);
    c.set_reg(DI, size);
    let lines = c.lods(W, DS);
    c.set_reg(CX, lines);
    c.set_reg8(r8::CH, 0);
    c.set_reg(BP, g::SKY_CLIP_RECT);
    c.interp(0x1abd, 0x1ac2)?;
    c.run(0x1ac2, 3)?;
    let ds = c.pop();
    c.set_sreg(DS, ds);
    let si = c.pop();
    c.set_reg(SI, si);
    c.ret()
}

/// `talking_head_zoom_tick`: after `sub_d41b`, when BP is 1F7Eh: once per timer tick,
/// and once [4772h] ticks have passed since [476Eh], the talking head's
/// next zoom (`schedule_head_zoom`, `sub_c868`).
pub fn talking_head_zoom_tick(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1ae7)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let ui_list = cursor::current_ui_list(&mut c, 0x1aea)?;
    if ui_list != 0x1f7e {
        c.run(0x1aea, 3)?;
        return c.ret();
    }
    // The ticks, read right after a stretch of their `mov` alone (see
    // `ticks.rs`).
    c.run(0x1aea, 2)?;
    c.run(0x1af0, 1)?;
    let now = c.timer();
    c.set_reg(AX, now);
    let seen = c.word(g::HEAD_ZOOM_SEEN);
    if now == seen {
        c.run(0x1af3, 3)?;
        return c.ret();
    }
    let since = c.word(g::HEAD_ZOOM_START);
    let every = c.word(g::TIME_BETWEEN_FACE_ZOOMS);
    let due = now.wrapping_sub(since) >= every;
    c.run(0x1af3, 7)?; // the same count either way: ret, or call
    c.set_word(g::HEAD_ZOOM_SEEN, now);
    let passed = pure::sub(W, now, since);
    c.set_reg(AX, passed);
    if !due {
        return c.ret();
    }
    c.call(entry::SCHEDULE_HEAD_ZOOM, 0x1b09)?;
    c.run(0x1b09, 1)?;
    c.call(entry::SCENE_SOUND_SEQUENCE, 0x1b0c)?;
    c.run(0x1b0c, 1)?;
    c.ret()
}

/// `note_shipment_event_if_due`: `sub_29ee` with 30Bh when bit 10h of [BFh] is set, bit 8 of
/// [10h] clear, [0Bh] not 8 and [`g::ENDGAME_STAGE`] 0. Flags from the check that ended
/// it.
pub fn note_shipment_event_if_due(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x1dda, "shipment event", |w, r| { let _ = &r; super::native_step::shipment_event(w) }, note_shipment_event_if_due_frame)
}

fn note_shipment_event_if_due_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1dda)?;
    let mut c = Ctx::new(m);
    let (a, b, d, e) = (c.economy().shipment_flags, c.progress().party, c.progress().room, c.economy().endgame_stage);
    let checks = [a & 0x10 == 0, b & 8 != 0, d == 8, e != 0];
    let failed = checks.iter().position(|&f| f);
    c.run(start, match failed {
        Some(i) => 2 * i as u32 + 3,
        None => 10,
    })?;
    if failed.is_some() {
        return c.ret();
    }
    story::add_event(&mut c, 0x030b, 0x1dfd)?;
    c.run(0x1dfd, 1)?;
    c.ret()
}

/// `sub_1dfe` (jumps to 1D10): every 2nd call (bit 15 of [0] rotated out), each
/// Harkonnen troop (bit 80h of byte 10h) grows its size (byte 1Ah) by 1, up to C8h.
/// Flags from the last check.
pub fn grow_harkonnen_troops(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x1dfe, "harkonnen growth", |w, r| { let _ = &r; super::native_step::grow_harkonnen_troops(w) }, grow_harkonnen_troops_frame)
}

fn grow_harkonnen_troops_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1dfe)?;
    let mut c = Ctx::new(m);
    let bits = c.word(g::RANDOM_BITS);
    let due = bits & 0x8000 != 0;
    c.run(start, 4)?; // jmp; rol; jae; then mov si, or ret
    let bits = c.m.cpu.shift(0, W, bits as u32, 1) as u16; // rol
    c.set_word(g::RANDOM_BITS, bits);
    if !due {
        return c.ret();
    }
    let mut t = g::TROOPS;
    c.set_reg(SI, t);
    loop {
        let flags = c.byte(t + 0x10);
        let grows = flags & 0x80 != 0;
        let v = c.byte(t + 0x1a);
        let room = v.wrapping_sub(1) < 0xc7;
        c.run(0x1d19, 2 + if grows { 4 + room as u32 } else { 0 } + 3)?;
        if grows {
            c.set_reg8(r8::AL, v);
            let al = pure::dec(B, v as u16);
            c.set_reg8(r8::AL, al as u8);
            if room {
                let v = pure::inc(B, v as u16) as u8;
                c.set_byte(t + 0x1a, v);
            }
        }
        t = pure::add(W, t, 0x1b);
        c.set_reg(SI, t);
        if t >= 0x0fa0 {
            break;
        }
    }
    c.run(0x1d34, 1)?;
    c.ret()
}

/// From 275F: draws the communication device's glow AL (sprite 0Bh + AL
/// & 7, at (64h, 56h)) to the screen, then back to the front buffer.
fn glow(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x275f, 1)?;
    c.call(code::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x2762)?;
    c.run(0x2762, 5)?;
    let ax = c.reg(AX);
    let ax = c.and(W, ax, 7);
    let sprite = c.add(B, ax, 0x0b);
    draw::draw_sprite_clobbering(c, sprite, 0x64, 0x56, 0x2770)?;
    c.run(0x2770, 1)?; // jmp C07Ch
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `comm_draw_glow` (275F).
pub fn comm_draw_glow(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x275f)?;
    glow(&mut Ctx::new(m))
}

/// `comm_draw_panels` (274E): the communication device's panels (icons
/// of resource 15h listed at 14C8h), then glow 1.
pub fn comm_draw_panels(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x274e)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x2751)?;
    c.run(0x2751, 2)?;
    resources::open_resource(&mut c, 0x15, 0x2757)?;
    c.run(0x2757, 2)?;
    sprites::draw_icons(&mut c, 0x14c8, 0x275d)?;
    c.run(0x275d, 1)?;
    c.set_reg8(r8::AL, 1);
    glow(&mut c)
}

/// `comm_fade_in_glow` (2795): glow steps 0 to 0Ch ([D816h]), each for 9
/// ticks (interruptible wait, drawing step `comm_draw_glow_index`).
#[allow(dead_code)]
pub fn comm_fade_in_glow(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2795)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    resources::open_resource(&mut c, 0x15, 0x279b)?;
    c.run(0x279b, 4)?;
    c.set_word(g::COMM_STEP, 0);
    loop {
        frame::draw_then_wait(&mut c, code::COMM_DRAW_GLOW_INDEX, 9, 0x27aa)?;
        let step = c.word(g::COMM_STEP).wrapping_add(1);
        let more = step < 0x0d;
        c.run(0x27aa, if more { 3 + 3 } else { 4 })?;
        let step = pure::inc(W, step.wrapping_sub(1));
        c.set_word(g::COMM_STEP, step);
        if !more {
            return c.ret();
        }
    }
}

/// `comm_animate_incoming_call` (281C): CX flicker steps of the
/// communication device ([D816h] counting), 9 ticks each.
#[allow(dead_code)]
pub fn comm_animate_incoming_call(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x281c)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    resources::open_resource(&mut c, 0x15, 0x2822)?;
    c.run(0x2822, 3)?;
    c.set_word(g::COMM_STEP, 0);
    loop {
        let cx = c.reg(CX);
        c.push(cx);
        c.call(code::COMM_DRAW_FLICKER, 0x282c)?;
        c.run(0x282c, 2)?;
        files::wait_ticks_with_tasks(&mut c, 9, 0x2832)?;
        let sp = c.reg(SP);
        let left = c.word_in(SS, sp).wrapping_sub(1);
        c.run(0x2832, if left == 0 { 4 } else { 3 + 2 })?;
        let step = c.word(g::COMM_STEP);
        let step = pure::inc(W, step);
        c.set_word(g::COMM_STEP, step);
        c.pop();
        c.set_reg(CX, left);
        if left == 0 {
            return c.ret();
        }
    }
}

/// `open_SAL_resource` (2D74): loads the SAL (the place's scene layout)
/// for the location at [114Eh], unless it is loaded: by its kind
/// (`calc_SAL_index`), kinds 0 and 1 only with bit 1 of [4732h] clear,
/// 4 as 3, none above 4.
pub fn open_sal_resource(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2d74)?;
    let mut c = Ctx::new(m);
    let si = c.word(g::PLACE);
    if si < 0x100 {
        c.run(start, 4)?;
        c.set_reg(SI, si);
        return c.ret();
    }
    c.run(start, 5)?;
    c.set_reg(SI, si);
    let ax = c.reg(AX);
    let zero = pure::xor(W, ax, ax);
    let (mut sal, _) = records::sal_index(&mut c, zero, 0x2d83)?;
    c.check(0x2d83, 20)?;
    let mut n = 2;
    if sal < 2 {
        let bits = c.byte(g::SAL_FLAGS);
        n += 2;
        if bits & 1 != 0 {
            c.count(n + 1);
            return c.ret();
        }
    }
    n += 2;
    if sal > 4 {
        c.count(n + 1);
        return c.ret();
    }
    n += 1; // jne
    if sal == 4 {
        sal = pure::dec(W, sal);
        c.set_reg(AX, sal);
        n += 1;
    }
    let loaded = c.byte(g::LOADED_SAL_INDEX);
    n += 2;
    if loaded as u16 == sal & 0xff {
        c.count(n + 1);
        return c.ret();
    }
    c.count(n + 7);
    c.set_byte(g::LOADED_SAL_INDEX, sal as u8);
    let resource = pure::add(W, sal, 0xa1);
    c.set_reg(AX, resource);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(DI, g::SAL_BUFFER);
    files::open_resource_into(&mut c, resource, 0x2dad)?;
    c.run(0x2dad, 1)?;
    c.call(code::ADJUST_SUB_RESOURCE_POINTERS, 0x2db0)?;
    c.run(0x2db0, 1)?;
    c.ret()
}

/// From 39B9: the sky's palette rows (driver function 37): 1C5h colours
/// from row DBh, or for the night sky F0h from 180h; then, outside the
/// palace's map view, 30h from 2D0h. DX moves on by the first count.
fn sky_palette_rows(c: &mut Ctx) -> Result<(), Bail> {
    sky_rows_at(c, 0x39b9)
}

/// [`sky_palette_rows`] at `base` (39B9h, or 398Ch for its twin through
/// the driver's function at 38BDh).
fn sky_rows_at(c: &mut Ctx, base: u16) -> Result<(), Bail> {
    let at = |off: u16| base + (off - 0x39b9);
    let variant = c.byte(g::SKY_VARIANT);
    let night = variant == 0;
    c.run(base, if night { 7 } else { 5 })?;
    let (mut cx, mut bx) = (0x1c5, 0xdb);
    c.set_reg(CX, cx);
    c.set_reg(BX, bx);
    c.cmp(B, variant as u16, 0);
    if night {
        (cx, bx) = (0xf0, 0x180);
        c.set_reg(CX, cx);
        c.set_reg(BX, bx);
    }
    c.push(cx);
    c.interp(at(0x39cd), at(0x39d1))?;
    let cinematic = c.byte(g::CINEMATIC);
    c.run(at(0x39d1), if cinematic != 0 { 5 } else { 6 })?;
    let cx = c.pop();
    c.set_reg(CX, cx);
    let dx = c.reg(DX);
    let dx = c.add(W, dx, cx);
    c.set_reg(DX, dx);
    c.cmp(B, cinematic as u16, 0);
    if cinematic != 0 {
        return c.ret();
    }
    c.set_reg(CX, 0x30);
    c.set_reg(BX, 0x2d0);
    c.interp(at(0x39e1), at(0x39e5))?;
    c.run(at(0x39e5), 1)?;
    c.ret()
}

/// `loc_0398c`: [`sky_palette_rows`]' twin (the driver's function at
/// 38BDh).
pub fn send_sky_palette_rows_default_driver(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x398c)?;
    sky_rows_at(&mut Ctx::new(m), 0x398c)
}

/// `loc_038a2`: frame tasks to 30h, the sky palette (`open_sky_or_skydn_
/// palette_al_sub_bl`) and its rows.
pub fn sky_palette_with_tasks(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x38a2)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_byte(g::FRAME_TASKS_ACTIVE, 0x30);
    c.call(entry::OPEN_SKY_OR_SKYDN_PALETTE_AL_SUB_BL, 0x38aa)?;
    c.run(0x38aa, 1)?;
    sky_palette_rows(&mut c)
}

/// `loc_039b9`: [`sky_palette_rows`] through the driver's palette function at [394Dh].
pub fn send_sky_palette_rows(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x39b9)?;
    sky_palette_rows(&mut Ctx::new(m))
}

/// `set_sky_palette` (388D): the sky's palette for the game time. With
/// frame tasks running, only when it changed (then frame tasks to 30h and
/// the rows set); without, the palette and `sub_398c`.
pub fn set_sky_palette(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x388d)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_byte(g::SKY_PALETTE_SET, 1);
    c.call(code::SKY_PALETTE_FOR_GAME_TIME, 0x3895)?;
    let tasks = c.byte(g::FRAME_TASKS_ACTIVE);
    if tasks == 0 {
        c.run(0x3895, 3)?;
        c.call(code::OPEN_SKY_OR_SKYDN_PALETTE, 0x38b0)?;
        c.run(0x38b0, 1)?;
        c.call(code::SUB_398C, 0x38b3)?;
        c.run(0x38b3, 1)?;
        return c.ret();
    }
    let current = c.byte(g::PALETTE_SUB);
    let id = c.reg8(r8::BL);
    if current == id {
        c.run(0x3895, 5)?;
        c.set_flag(CF, current < id);
        return c.ret();
    }
    c.run(0x3895, 6)?;
    c.set_byte(g::FRAME_TASKS_ACTIVE, 0x30);
    c.call(code::OPEN_SKY_OR_SKYDN_PALETTE, 0x38aa)?;
    c.run(0x38aa, 1)?; // jmp 39B9h
    sky_palette_rows(&mut c)
}

/// `draw_sky` (38B4): the sky's palette, then its 4 rows of 8 tiles
/// (sprites 0..3 of resource 28h, 28h wide, rows 14h apart).
pub fn draw_sky(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x38b4)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::SET_SKY_PALETTE, 0x38b7)?;
    c.run(0x38b7, 2)?;
    resources::open_resource(&mut c, 0x28, 0x38bd)?;
    c.run(0x38bd, 4)?;
    for (r, v) in [(AX, 0), (BP, 0x14), (BX, 0)] {
        c.set_reg(r, v);
    }
    c.set_reg(CX, 4);
    c.run(0x38c7, 5)?;
    loop {
        // A row: CX and BP kept on the stack.
        let dx = c.reg(DX);
        let zero = pure::xor(W, dx, dx);
        c.set_reg(DX, zero);
        let (cx, bp) = (c.reg(CX), c.reg(BP));
        c.push(cx);
        c.push(bp);
        loop {
            let ax = c.reg(AX);
            c.push(ax);
            c.call(code::DRAW_SPRITE, 0x38cf)?;
            let x = c.reg(DX).wrapping_add(0x28);
            let more = x < 0x140;
            let sp = c.reg(SP);
            let left = c.word_in(SS, sp.wrapping_add(4)).wrapping_sub(1);
            c.run(0x38cf, if more { 4 + 2 } else { 4 + 5 + if left == 0 { 1 } else { 5 } })?;
            let ax = c.pop();
            c.set_reg(AX, ax);
            let dx = c.reg(DX);
            let dx = pure::add(W, dx, 0x28);
            c.set_reg(DX, dx);
            if !more {
                break;
            }
        }
        let bp = c.pop();
        c.set_reg(BP, bp);
        let cx = c.pop();
        let ax = c.reg(AX);
        let ax = pure::inc(W, ax);
        c.set_reg(AX, ax);
        let bx = c.reg(BX);
        let bx = pure::add(W, bx, bp);
        c.set_reg(BX, bx);
        let left = cx.wrapping_sub(1);
        c.set_reg(CX, left);
        if left == 0 {
            return c.ret();
        }
    }
}

/// `draw_gradient_section` (3E13): `sub_3e80` for the section from (DX,
/// BX) to (DI, CX), with the start noted at [47E8h] and the extent
/// (DI - DX, CX - BX) in DX, BX. Registers kept.
pub fn draw_gradient_section(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x3e13)?;
    let mut c = Ctx::new(m);
    c.run(start, 11)?;
    let (bx, cx, dx, di) = (c.reg(BX), c.reg(CX), c.reg(DX), c.reg(DI));
    for v in [bx, cx, dx, di] {
        c.push(v);
    }
    c.set_word(g::GRADIENT_X, dx);
    c.set_word(g::GRADIENT_Y, bx);
    let b = pure::sub(W, bx, cx);
    let d = pure::sub(W, dx, di);
    let b = pure::neg(W, b);
    let d = pure::neg(W, d);
    c.set_reg(BX, b);
    c.set_reg(DX, d);
    c.call(code::SUB_3E80, 0x3e2a)?;
    c.run(0x3e2a, 5)?;
    for r in [DI, DX, CX, BX] {
        let v = c.pop();
        c.set_reg(r, v);
    }
    c.ret()
}

/// `travel_no_target_if_al_odd`: `sub_4e8d`; if it returned bit 0 of AL, [11C8h] = 1 and
/// `sub_5119` with AL = 4.
pub fn travel_no_target_if_al_odd(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4ad7)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(0x4e8d, 0x4ada)?;
    let al = c.reg8(r8::AL);
    let set = al & 1 != 0;
    c.run(0x4ada, if set { 6 } else { 4 })?;
    c.set_reg8(r8::AH, 4);
    let al = pure::shr1(B, al as u16, 1) as u8;
    c.set_reg8(r8::AL, al);
    if !set {
        return c.ret();
    }
    c.update_travel(|t| t.no_target = 1);
    c.set_reg8(r8::AL, 4);
    c.call(entry::TURN_HEADING_BY_AL, 0x4aea)?;
    c.run(0x4aea, 1)?;
    c.ret()
}

/// From AE04: with sound on, music not off in the settings, and the
/// driver ready (sign of [DBCDh] clear, or bit 40h set), `sub_ad43`
/// (registers kept).
fn music_step(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0xae04, 1)?;
    if voice::sound_is_off(c, 0xae07)? {
        c.run(0xae07, 2)?;
        return c.ret();
    }
    let settings = c.byte(g::MUSIC_SETTINGS);
    if settings & 1 != 0 {
        c.run(0xae07, 4)?;
        c.test(B, settings as u16, 1);
        return c.ret();
    }
    let state = c.sound_state().present;
    let ready = state & 0x80 == 0 || state & 0x40 != 0;
    c.run(0xae07, if state & 0x80 == 0 { 6 } else { 8 })?;
    c.test(B, settings as u16, 1);
    c.cmp(B, state as u16, 0);
    if state & 0x80 != 0 {
        c.test(B, state as u16, 0x40);
    }
    if !ready {
        return c.ret();
    }
    c.call(code::SAVE_REGS, 0xae21)?;
    c.run(0xae21, 1)?;
    c.call(code::SUB_AD43, 0xae24)?;
    c.run(0xae24, 1)?;
    c.call(code::RESTORE_REGS, 0xae27)?;
    c.run(0xae27, 1)?;
    c.ret()
}

/// `loc_0ae04`: [`music_step`]: `sub_ad43` when sound and music are on and the
/// driver is ready (registers kept).
pub fn music_step_if_enabled(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xae04)?;
    music_step(&mut Ctx::new(m))
}

/// `ui_transition_to_map_interface` (5A3D): the map's resources, the
/// palette, the map drawn by 5A56h with transition 2, then the music step.
pub fn ui_transition_to_map_interface(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5a3d)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.update_situation(|t| t.map_interface = 0xff);
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x5a45)?;
    c.interp(0x5a45, 0x5a49)?;
    c.run(0x5a49, 4)?;
    c.set_reg(DX, 0);
    screen::transition_drawn(&mut c, entry::ENTER_MAP_VIEW, 2, 0x5a53)?;
    c.run(0x5a53, 1)?; // jmp AE04h
    music_step(&mut c)
}

/// `draw_string_location_type` (629D): the kind of the location at DI
/// (string 44h + its kind index) at (DX, BX) in colour CX.
pub fn draw_string_location_type(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x629d)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::GET_LOCATION_TYPE_STRING_OFFSET, 0x62a0)?;
    c.run(0x62a0, 2)?;
    let ax = c.reg(AX);
    let string = pure::add(W, ax, 0x44);
    c.set_reg(AX, string);
    super::text::font_draw_string_with_color_at_pos(c.m, 0xd194)
}

/// `draw_location_name` (62A6): the name of the location at DI (string
/// [DI], then ' ' or '-' when [DI+1] is 3 or more, then string 0Ch +
/// [DI+1]) at (DX, BX) in colour CX.
pub fn draw_location_name(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x62a6)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let di = c.reg(DI);
    let kind = c.byte(di) as u16;
    c.set_reg(AX, kind);
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x62b0)?;
    let di = c.reg(DI);
    let second = c.byte(di.wrapping_add(1));
    let dash = second >= 3;
    c.run(0x62b0, if dash { 5 } else { 4 })?;
    c.cmp(B, second as u16, 3); // the character writer sees these flags
    c.set_reg8(r8::AL, if dash { b'-' } else { b' ' });
    let draw = c.word(g::FONT_DRAW);
    c.call(draw, 0x62be)?;
    c.run(0x62be, 4)?;
    let di = c.reg(DI);
    let second = c.byte(di.wrapping_add(1)) as u16;
    c.set_reg(AX, second + 0x0c);
    super::gfx::font_draw_phrase_or_command_string(c.m, 0xd19b)
}

/// `decrease_troop_motivation` (6F93): the troop at SI loses AL motivation
/// (not below 0); below 5 it is set to 4, `sub_7085` runs and the troop
/// gets bit 20h of +12h. AX kept.
pub fn decrease_troop_motivation(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x6f93, "lower motivation", |w, r| { let _ = &r; super::native_troops::lower_motivation(w, r.si, r.ax as u8); Some(()) }, decrease_troop_motivation_frame)
}

fn decrease_troop_motivation_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6f93)?;
    let mut c = Ctx::new(m);
    let si = c.reg(SI);
    let at = si.wrapping_add(0x15);
    let old = c.byte(at);
    let al = c.reg8(r8::AL);
    let under = al > old;
    let v = if under { 0 } else { old - al };
    let low = v < 5;
    c.run(start, 2 + under as u32 + 2 + if low { 3 } else { 1 })?;
    let r = pure::sub(B, old as u16, al as u16) as u8;
    c.set_byte(at, r);
    if under {
        c.set_byte(at, 0);
    }
    if !low {
        return c.ret();
    }
    c.set_byte(at, 4);
    let ax = c.reg(AX);
    c.push(ax);
    c.call(code::SUB_7085, 0x6faa)?;
    c.run(0x6faa, 3)?;
    let si = c.reg(SI);
    let f = c.word(si.wrapping_add(0x12));
    let f = pure::or(W, f, 0x20);
    c.set_word(si.wrapping_add(0x12), f);
    let ax = c.pop();
    c.set_reg(AX, ax);
    c.ret()
}

/// [`decrease_troop_motivation`] called: the troop at SI loses AL motivation.
pub(super) fn lower_motivation(c: &mut Ctx, points: u8, ret: u16) -> Result<(), Bail> {
    c.set_reg8(r8::AL, points);
    c.call(entry::DECREASE_TROOP_MOTIVATION, ret)
}

/// `loc_0a49c`: the counter at SI on the back buffer (the front buffer
/// pointer [0DBDAh] kept): resource 55h opened, then sprite 3 + the tens
/// of its byte at the place in the words after it (`loc_0a45c`), drawn
/// by `loc_0c22f`; the byte becomes 1. SI past it.
pub fn draw_counter(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa49c)?;
    let mut c = Ctx::new(m);
    draw_counter_at(&mut c)
}

/// [`draw_counter`] called: the counter at SI on the back buffer.
pub(super) fn draw_counter_of(c: &mut Ctx, counter: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(SI, counter);
    c.call(entry::DRAW_COUNTER, ret)
}

fn draw_counter_at(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0xa49c, 2)?;
    let fb = c.screen_buffers().active;
    c.push(fb);
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0xa4a3)?;
    c.run(0xa4a3, 2)?;
    resources::open_resource(c, 0x55, 0xa4a9)?;
    c.run(0xa4a9, 10)?;
    c.lods(B, DS);
    c.aam(10);
    let ah = c.reg8(r8::AH);
    c.xor(B, 0, 0);
    let al = c.add(B, ah as u16, 3);
    c.set_reg(AX, al);
    let si = c.reg(SI);
    c.set_byte(si, 1);
    let si = c.inc(W, si);
    c.set_reg(SI, si);
    let dx = c.word(si);
    let bx = c.word(si.wrapping_add(2));
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    c.call(entry::SETTINGS_UI_ADD_GLOBAL_OFFSET, 0xa4be)?;
    c.run(0xa4be, 1)?;
    c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0xa4c1)?;
    c.run(0xa4c1, 2)?;
    let fb = c.pop();
    c.update_screen_buffers(|t| t.active = fb);
    c.ret()
}

/// `loc_0a47d`: the counters by the bits of [0DBC8h]: 8 the one at
/// 28A6h, 800h those at 28AEh and 28B6h ([`draw_counter`]).
pub fn draw_counters(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa47d)?;
    let mut c = Ctx::new(m);
    let f = c.sound_state().settings;
    c.run(start, if f & 8 != 0 { 4 } else { 2 })?;
    if f & 8 != 0 {
        draw_counter_of(&mut c, 0x28a6, 0xa48b)?;
    }
    let f = c.sound_state().settings;
    if f & 0x800 == 0 {
        c.run(0xa48b, 3)?;
        return c.ret();
    }
    c.run(0xa48b, 4)?;
    draw_counter_of(&mut c, 0x28ae, 0xa499)?;
    c.run(0xa499, 1)?;
    c.set_reg(SI, 0x28b6);
    draw_counter_at(&mut c)
}

/// `loc_00fb2`: `sky_palette_for_time`, the sky palette (`loc_03971`), then the sky
/// rows: [`send_sky_palette_rows`] while [46D7h] runs, else [`send_sky_palette_rows_default_driver`].
pub fn sky_refresh(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0fb2)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SKY_PALETTE_FOR_TIME, 0x0fb5)?;
    c.run(0x0fb5, 1)?;
    c.call(entry::OPEN_SKY_OR_SKYDN_PALETTE_AL_SUB_BL, 0x0fb8)?;
    let k = c.byte(g::FRAME_TASKS_ACTIVE);
    c.run(0x0fb8, 3)?;
    if k != 0 {
        send_sky_palette_rows(c.m, 0x39b9)
    } else {
        send_sky_palette_rows_default_driver(c.m, 0x398c)
    }
}

/// `loc_038f1`: the sky palette and rows redrawn (`loc_03971`,
/// [`send_sky_palette_rows`]); unless [46D7h] already ran (it becomes 40h), the frame
/// task 3916h every 10h ticks.
pub fn start_sky_task(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x38f1)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::OPEN_SKY_OR_SKYDN_PALETTE_AL_SUB_BL, 0x38f4)?;
    c.run(0x38f4, 1)?;
    c.call(entry::SEND_SKY_PALETTE_ROWS, 0x38f7)?;
    let old = c.byte(g::FRAME_TASKS_ACTIVE);
    c.run(0x38f7, if old != 0 { 5 } else { 7 })?;
    c.set_byte(g::FRAME_TASKS_ACTIVE, 0x40);
    c.set_reg8(r8::AL, old);
    if old != 0 {
        return c.ret();
    }
    c.set_reg(SI, 0x3916);
    c.set_reg(BP, 0x10);
    super::tasks::add_frame_task(c.m, 0xda25)
}

/// `loc_038e1`: with [46DFh] set, when the sky palette for the time
/// (`get_sky_palette_id_from_game_time_in_bl`) differs from [46D6h],
/// [`start_sky_task`].
pub fn sky_if_changed(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x38e1)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::SKY_PALETTE_SET);
    if k == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    c.run(start, 3)?;
    let palette = time::sky_palette(&mut c, 0x38eb)?;
    let cur = c.byte(g::PALETTE_SUB);
    c.run(0x38eb, if cur == palette { 3 } else { 2 })?;
    if cur == palette {
        return c.ret();
    }
    start_sky_task(c.m, 0x38f1)
}

/// `sub_a541`: [28E8h] = [28E7h], `clear_some_mouse_rect`, `set_map_click_handler`,
/// then the rect 2886h drawn ([`draw_head_if_needed_and_update_screen_rect_at_si`]).
pub fn close_settings_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa541)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let v = c.byte(g::TALK_MODE);
    c.set_reg8(r8::AL, v);
    c.set_byte(g::TALK_MODE_SAVED, v);
    c.call(entry::CLEAR_SOME_MOUSE_RECT, 0xa54a)?;
    c.run(0xa54a, 1)?;
    c.call(entry::SET_MAP_CLICK_HANDLER, 0xa54d)?;
    c.run(0xa54d, 2)?;
    c.set_reg(SI, 0x2886);
    super::draw::draw_head_if_needed_and_update_screen_rect_at_si(c.m, 0xc4f0)
}

/// `loc_017be`: the head panel 1E6Eh redrawn: front buffer active; the
/// rect to the screen (`loc_0c446`), or with [0CE66h] the picture
/// 0CD9Eh by the driver (far [391Dh], BP 1E76h, ES the front buffer);
/// `loc_01797`, then [`draw_head_if_needed_and_update_screen_rect_at_si`].
pub fn redraw_head_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x17be)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x17c1)?;
    let k = c.byte(g::HEAD_PANEL_FROM_PICTURE);
    c.run(0x17c1, 4 + if k == 0 { 1 } else { 3 })?;
    c.set_reg(SI, 0x1e6e);
    c.push(0x1e6e);
    if k == 0 {
        c.call(entry::COPY_RECT_FB2_TO_FB1_AT_SI, 0x17cf)?;
        c.run(0x17cf, 2)?;
    } else {
        c.set_reg(BP, 0x1e76);
        c.set_reg(SI, 0xcd9e);
        let es = c.screen_buffers().front;
        c.set_sreg(ES, es);
        c.interp(0x17db, 0x17df)?;
        c.run(0x17df, 1)?;
    }
    c.call(entry::UI_DRAW_HEAD_AND_SHOULDERS, 0x17e2)?;
    c.run(0x17e2, 2)?;
    let s = c.pop();
    c.set_reg(SI, s);
    super::draw::draw_head_if_needed_and_update_screen_rect_at_si(c.m, 0xc4f0)
}

/// `loc_03916` (a frame task): while [46DFh] is set, the sky faded one
/// step ([46D7h] counting down) by the driver (far [3951h]; the top rows
/// and, by day, the band 30h at 2D0h); at 0, or without [46DFh], the
/// task removes itself.
pub fn sky_fade_task(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x3916)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::SKY_PALETTE_SET);
    if k == 0 {
        c.run(start, 5)?;
        c.set_byte(g::FRAME_TASKS_ACTIVE, 0);
        c.set_reg(SI, 0x3916);
        return super::tasks::remove_frame_task(c.m, 0xda5f);
    }
    let alt = c.byte(g::SKY_VARIANT);
    c.run(start, 2 + 4 + if alt == 0 { 2 } else { 0 } + 2)?;
    let (cx, bx) = if alt == 0 { (0xf0, 0x180) } else { (0x1c5, 0xdb) };
    c.set_reg(CX, cx);
    c.set_reg(BX, bx);
    let al = c.byte(g::FRAME_TASKS_ACTIVE);
    c.set_reg8(r8::AL, al);
    let ax = c.reg(AX);
    c.push(ax);
    c.interp(0x3934, 0x3938)?;
    let cinematic = c.byte(g::CINEMATIC);
    c.run(0x3938, 3 + if cinematic == 0 { 2 } else { 0 })?;
    let a = c.pop();
    c.set_reg(AX, a);
    if cinematic == 0 {
        c.set_reg(CX, 0x30);
        c.set_reg(BX, 0x2d0);
        c.interp(0x3946, 0x394a)?;
    }
    let v = c.byte(g::FRAME_TASKS_ACTIVE);
    let r = v.wrapping_sub(1);
    c.run(0x394a, if r != 0 { 3 } else { 5 })?;
    c.set_byte(g::FRAME_TASKS_ACTIVE, r);
    if r != 0 {
        return c.ret();
    }
    c.set_byte(g::FRAME_TASKS_ACTIVE, 0);
    c.set_reg(SI, 0x3916);
    super::tasks::remove_frame_task(c.m, 0xda5f)
}

/// `loc_043e3`: the view brought to the screen: normally the rect 14ACh
/// (`loc_0c446`, then [`draw_head_if_needed_and_update_screen_rect_at_si`]);
/// with [473Eh] at a place [6] 80h, the sky palette, the game area and
/// `update_game_area_on_screen`, then the palette ([`update_screen_palette`]); else
/// (or with [0DBEAh]) `loc_04abe` and the palette.
pub fn show_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x43e3)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::GAME_FRAME);
    if k == 0 {
        let e = c.video_state().fetched;
        if e == 0 {
            c.run(start, 7)?;
            c.set_reg(SI, 0x14ac);
            c.push(0x14ac);
            c.call(entry::COPY_RECT_FB2_TO_FB1_AT_SI, 0x43f8)?;
            c.run(0x43f8, 2)?;
            let s = c.pop();
            c.set_reg(SI, s);
            return super::draw::draw_head_if_needed_and_update_screen_rect_at_si(c.m, 0xc4f0);
        }
        c.run(start, 5)?;
    } else {
        let p = c.player().y as u8;
        if p == 0x80 {
            c.run(start, 5)?;
            c.call(entry::SET_SKY_PALETTE, 0x4406)?;
            c.run(0x4406, 1)?;
            c.call(entry::COPY_GAME_AREA_TO_SCREEN_FB2_TO_FB1, 0x4409)?;
            c.run(0x4409, 1)?;
            c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, 0x440c)?;
            c.run(0x440c, 1)?;
            return super::gfx::update_screen_palette(c.m, 0xc0f4);
        }
        c.run(start, 5)?;
    }
    c.call(entry::REDRAW_FLIGHT_ROOM, 0x4412)?;
    c.run(0x4412, 1)?;
    super::gfx::update_screen_palette(c.m, 0xc0f4)
}

/// `loc_01843`: with a head shown ([0E8h]), its blink: frame 9
/// ([`redraw_head_panel`]), a pause of 8, frame 8.
pub fn head_blink(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1843)?;
    let mut c = Ctx::new(m);
    let k = c.situation().head_animation_step;
    if k == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    c.run(start, 4)?;
    c.update_situation(|t| t.head_animation_step = 9);
    c.call(entry::REDRAW_HEAD_PANEL, 0x1852)?;
    c.run(0x1852, 2)?;
    waits::wait_ticks(&mut c, 8, 0x1858)?;
    c.run(0x1858, 2)?;
    c.update_situation(|t| t.head_animation_step = 8);
    redraw_head_panel(c.m, 0x17be)
}

/// `chankiss`: `loc_01392`, `loc_037b2`, the driver's copy (far
/// [3949h]: the front buffer [0DBDAh] to [0DBDEh], from (0, 32h), mode 3),
/// the game area to the screen, resource 27h opened with SI 2298h,
/// `loc_0c21b`, the palette, then [`update_game_area_on_screen`].
pub fn chankiss(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1442)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SELECT_SCENE_UI_LIST, 0x1445)?;
    c.run(0x1445, 1)?;
    c.call(entry::DRAW_ROOM, 0x1448)?;
    c.run(0x1448, 6)?;
    let es = c.screen_buffers().second;
    c.set_sreg(ES, es);
    let ds = c.sreg(DS);
    c.push(ds);
    let nds = c.screen_buffers().active;
    c.set_sreg(DS, nds);
    c.set_reg(DX, 0);
    c.set_reg(BX, 0x32);
    c.set_reg(BP, 3);
    c.interp(0x1459, 0x145e)?;
    c.run(0x145e, 2)?;
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.call(entry::COPY_GAME_AREA_TO_SCREEN_FB2_TO_FB1, 0x1462)?;
    c.run(0x1462, 3)?;
    c.set_reg(SI, 0x2298);
    scene_icons(&mut c)
}

/// 1465h: the icons of the list SI from resource 27h, the palette, and the
/// game area to the screen ([`chankiss`], and a script waiting for the
/// night). Its first two instructions are in the caller's `run`.
pub(super) fn scene_icons(c: &mut Ctx) -> Result<(), Bail> {
    resources::open_resource(c, 0x27, 0x146b)?;
    c.run(0x146b, 1)?;
    c.call(entry::DRAW_ICONS_LIST_AT_SI, 0x146e)?;
    c.run(0x146e, 1)?;
    c.call(entry::UPDATE_SCREEN_PALETTE, 0x1471)?;
    c.run(0x1471, 1)?;
    super::draw::update_game_area_on_screen(c.m, 0xc4dd)
}

/// `loc_03af9`: the speaker's portrait brought in: outside a dialogue
/// ([2Bh]) just the game area to the screen; else once ([47A4h] gets bit
/// 80h) for the speaker [47C4h] (0Fh + [476Ch] for 0Fh) with a place in
/// 47F8h (x, y; clamped to F0h, 71h): `loc_037b5`, the driver's copy
/// (far [3949h], mode 6) from the front buffer to [0DBDEh], then the
/// game area to the screen ([`copy_game_area_to_screen_fb2_to_fb1`]).
pub fn bring_portrait(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x3af9)?;
    let mut c = Ctx::new(m);
    if c.progress().harkonnen_place != 0 {
        c.run(start, 3)?;
        return super::screen::copy_game_area_to_screen_fb2_to_fb1(c.m, 0xc43e);
    }
    let state = c.conversation().line_state;
    if state & 0x80 != 0 {
        c.run(start, 5)?;
        return c.ret();
    }
    // The speaker's place (0Fh: the phrase's own, 0Fh + [476Ch]).
    let talker = c.conversation().talker;
    let own = talker & 0xff == 0x0f;
    let talker = if own { talker & 0xff00 | 0x0fu8.wrapping_add(c.byte(g::CHARACTER_15_SLOT)) as u16 } else { talker };
    let slot = talker.wrapping_shl(2);
    let x = c.word(slot.wrapping_add(0x47f8));
    let none = x & 0x8000 != 0;
    c.run(start, 4 + 3 + own as u32 + 6 + if none { 1 } else { 4 })?;
    c.set_reg(AX, talker);
    c.set_reg(DI, slot);
    c.set_reg(DX, x);
    if none {
        return c.ret();
    }
    let y = c.word(slot.wrapping_add(0x47fa));
    c.push(y);
    c.push(x);
    c.update_conversation(|t| t.line_state = state | 0x80);
    c.call(0x37b5, 0x3b30)?;
    // Clamped to (F0h, 71h), copied by the driver (far [3949h], mode 6).
    let sp = c.reg(SP);
    let [x, y] = [0u16, 2].map(|k| c.word_in(SS, sp.wrapping_add(k)));
    c.run(0x3b30, 4 + (x >= 0xf0) as u32 + 2 + (y >= 0x71) as u32 + 4)?;
    c.pop();
    c.pop();
    c.set_reg(DX, x.min(0xf0));
    c.set_reg(BX, y.min(0x71));
    let es = c.screen_buffers().second;
    c.set_sreg(ES, es);
    let ds = c.sreg(DS);
    c.push(ds);
    let nds = c.screen_buffers().active;
    c.set_sreg(DS, nds);
    c.set_reg(BP, 6);
    c.interp(0x3b4f, 0x3b54)?;
    c.run(0x3b54, 2)?;
    let ds = c.pop();
    c.set_sreg(DS, ds);
    super::screen::copy_game_area_to_screen_fb2_to_fb1(c.m, 0xc43e)
}

/// `ui_draw_head_and_shoulders`: on the screen (resource [2784h] kept):
/// `loc_0c137`, sprite 0Fh at (7Eh, 94h) and the head 10h + [0E8h] at
/// (96h, 89h) (`draw_sprite_clobbering_bx_dx`); the resource reopened.
pub fn ui_draw_head_and_shoulders(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1797)?;
    let mut c = Ctx::new(m);
    head_and_shoulders_at(&mut c)
}

fn head_and_shoulders_at(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x1797, 2)?;
    let r = c.word(g::RESOURCE_ID);
    c.push(r);
    c.call(entry::LOAD_ICONES_SPRITES, 0x179e)?;
    c.run(0x179e, 4)?;
    draw::draw_sprite_clobbering(c, 0x0f, 0x7e, 0x94, 0x17aa)?;
    c.run(0x17aa, 5)?;
    let h = c.situation().head_animation_step;
    let al = c.add(B, 0x10, h as u16);
    draw::draw_sprite_clobbering(c, al, 0x96, 0x89, 0x17ba)?;
    c.run(0x17ba, 2)?;
    let a = c.pop();
    c.set_reg(AX, a);
    super::resources::open_resource_by_index(c.m, 0xc13e)
}

/// `loc_00086`: on the front buffer, `loc_0c0ad`, the panel 1AE4h
/// (`loc_0c097`, BP D1EFh), then [`ui_draw_head_and_shoulders`].
pub fn draw_head_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0086)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x0089)?;
    c.run(0x0089, 1)?;
    c.call(entry::GFX_CLEAR_ACTIVE_FRAMEBUFFER, 0x008c)?;
    c.run(0x008c, 3)?;
    c.set_reg(SI, 0x1ae4);
    gfx::draw_on_front_buffer(&mut c, entry::DRAW_ALL_UI_ELEMENTS, 0x0095)?;
    c.run(0x0095, 1)?;
    head_and_shoulders_at(&mut c)
}

/// `loc_0439f`: the scene 24h on the front buffer: outside [473Eh] its
/// frame (`loc_0c49a`, `loc_0c412`, the driver's palette far [3935h],
/// `loc_05b69`, the rect 14A4h filled F5h by far [38DDh]) and
/// [`update_game_area_on_screen`]; else (`loc_038b4` out of a dialogue) only the rect 14B4h
/// (`loc_0c21b`).
pub fn scene_24(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x439f)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x43a2)?;
    let k = c.byte(g::GAME_FRAME);
    if k == 0 {
        c.run(0x43a2, 4)?;
        resources::open_resource(&mut c, 0x24, 0x43af)?;
        c.run(0x43af, 1)?;
        c.call(entry::GFX_COPY_FRAMEBUFFER_TO_SCREEN, 0x43b2)?;
        c.run(0x43b2, 1)?;
        c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x43b5)?;
        c.interp(0x43b5, 0x43b9)?;
        c.run(0x43b9, 1)?;
        c.call(entry::FRAME_VIEW, 0x43bc)?;
        c.run(0x43bc, 3)?;
        c.set_reg(SI, 0x14a4);
        c.set_reg8(r8::AL, 0xf5);
        let es = c.screen_buffers().active;
        c.set_sreg(ES, es);
        c.interp(0x43c5, 0x43c9)?;
        c.run(0x43c9, 1)?;
        return super::draw::update_game_area_on_screen(c.m, 0xc4dd);
    }
    let d = c.progress().harkonnen_place;
    c.run(0x43a2, 4 + if d == 0 { 1 } else { 2 })?;
    if d == 0 {
        c.call(entry::DRAW_SKY, 0x43d6)?;
        c.run(0x43d6, 2)?;
    }
    resources::open_resource(&mut c, 0x24, 0x43dc)?;
    c.run(0x43dc, 2)?;
    sprites::draw_icons(&mut c, 0x14b4, 0x43e2)?;
    c.run(0x43e2, 1)?;
    c.ret()
}

/// `loc_01948`: the people panel: counts in a table of 24h bytes on the
/// stack: each of the 10h records from FD8h at the current place ([7]
/// against byte 3) and known (`loc_0127c` with byte 0Eh) counts at its
/// slot (byte 0 - 1, +0Ch with bit 40h of byte 0Fh), the place [4] up to
/// 0Ch at 17h + it; then for the 0Bh slots of the list 1426h (offsets
/// from (([120Dh], [120Fh])) both counts drawn (`loc_019df`) and the
/// third as sprite 1.
pub fn people_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1948)?;
    let mut c = Ctx::new(m);
    c.run(start, 7 + 0x24 + 4)?; // the `rep` iterations too
    let sp = c.reg(SP);
    let sp = pure::sub(W, sp, 0x24);
    c.set_reg(SP, sp);
    c.set_reg(DI, sp);
    let ss = c.sreg(SS);
    c.push(ss);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(CX, 0x24);
    c.set_reg(AX, 0);
    c.rep_counted(0xaa);
    let tab = sp;
    c.set_reg(SI, 0xfd8);
    c.set_reg(DI, tab);
    c.set_reg(CX, 0x10);
    let place = (c.player().y >> 8) as u8;
    c.set_reg8(r8::DH, place);
    for i in 0..0x10u16 {
        let si = 0xfd8 + 0x10 * i;
        c.set_reg(SI, si);
        let b3 = CharacterAt(si).location_index(&mut c);
        'one: {
            if b3 != place {
                c.run(0x1962, 2)?;
                break 'one;
            }
            c.run(0x1962, 4)?;
            let al = CharacterAt(si).number(&mut c);
            c.set_reg8(r8::AL, al);
            if story::four_in_phases_15_to_1f(&mut c, 0x196d)? {
                c.run(0x196d, 1)?;
                break 'one;
            }
            let si = c.reg(SI);
            let w = c.word(si);
            let f = CharacterAt(si).flags(&mut c);
            let in_party = f & character_flag::IN_PARTY != 0;
            c.run(0x196d, 6 + in_party as u32 + 1)?;
            let bl = pure::dec(B, w & 0xff);
            let mut bx = bl;
            if in_party {
                bx = pure::add(W, bx, 0x0c);
            }
            c.set_reg(BX, bx);
            let di = c.reg(DI);
            let v = c.byte(bx.wrapping_add(di));
            let v = pure::inc(B, v as u16);
            c.set_byte(bx.wrapping_add(di), v as u8);
        }
        let si = c.reg(SI);
        let more = i != 0x0f;
        c.run(0x1980, 2)?;
        let s = pure::add(W, si, 0x10);
        c.set_reg(SI, s);
        c.set_reg(CX, 0x0f - i);
        let _ = more;
    }
    let p4 = c.player().x as u8;
    let low = p4 <= 0x0c;
    c.run(0x1985, 4 + if low { 2 } else { 0 } + 3)?;
    let w4 = c.player().x;
    let mut bx = w4 & 0xff;
    let di = c.reg(DI);
    if low {
        bx = pure::add(B, bx, 0x17);
        let v = c.byte(bx.wrapping_add(di));
        let v = pure::inc(B, v as u16);
        c.set_byte(bx.wrapping_add(di), v as u8);
    }
    c.set_reg(BX, bx);
    c.set_reg(CX, 0x0b);
    let di = pure::inc(W, di);
    c.set_reg(DI, di);
    c.set_reg(SI, 0x1426);
    for i in 0..0x0bu16 {
        c.run(0x199c, 14)?;
        let (x0, y0) = (c.word(g::PALACE_PLAN_X), c.word(g::PALACE_PLAN_Y));
        let ox = c.lods(B, DS);
        let dx = pure::add(W, x0, ox);
        let oy = c.lods(B, DS);
        let bx = pure::add(W, y0, oy);
        c.set_reg(AX, oy);
        let (cx, si, di) = (c.reg(CX), c.reg(SI), c.reg(DI));
        c.push(cx);
        c.push(si);
        c.push(di);
        let bx = pure::add(W, bx, 2);
        c.set_reg(BX, bx);
        let dx = pure::add(W, dx, 3);
        c.set_reg(DX, dx);
        let n = c.byte(di);
        panels::draw_mark_row(&mut c, n, 0x19ba)?;
        c.run(0x19ba, 3)?;
        let bx = c.reg(BX);
        let bx = pure::add(W, bx, 7);
        c.set_reg(BX, bx);
        let di = c.reg(DI);
        let n = c.byte(di.wrapping_add(0x0c));
        panels::draw_mark_row(&mut c, n, 0x19c3)?;
        let di = c.reg(DI);
        let third = c.byte(di.wrapping_add(0x18));
        c.run(0x19c3, 4 + if third != 0 { 2 } else { 0 })?;
        let bx = c.reg(BX);
        let bx = pure::sub(W, bx, 4);
        c.set_reg(BX, bx);
        let dx = c.reg(DX);
        let dx = pure::add(W, dx, 9);
        c.set_reg(DX, dx);
        if third != 0 {
            c.set_reg(AX, 1);
            c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x19d5)?;
        }
        let last = i == 0x0a;
        c.run(0x19d5, 5 + if last { 2 } else { 0 })?;
        let d = c.pop();
        let s = c.pop();
        c.set_reg(SI, s);
        let x = c.pop();
        let d = pure::inc(W, d);
        c.set_reg(DI, d);
        c.set_reg(CX, x.wrapping_sub(1));
    }
    let sp = c.reg(SP);
    let sp = pure::add(W, sp, 0x24);
    c.set_reg(SP, sp);
    c.ret()
}

/// `loc_00083`: `loc_0cfa0`, then [`draw_head_panel`].
pub fn draw_head_panel_after_language_check(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0083)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::CHECK_AMR_OR_ENG_LANGUAGE, 0x0086)?;
    draw_head_panel(c.m, 0x0086)
}

/// `sub_4821`: scene 2Ah drawn (game area, palette, front buffer,
/// `loc_03a95`; for [4731h] 0Dh `loc_0ac30`); past 0Eh the place (DX, BX)
/// moved by the zoom ([4731h] - 0Eh steps of 5 along x, by CL's sign;
/// y up by its square / 2); `loc_03aa9`, `loc_03a95`; with [46FFh] the
/// overlay `loc_03a73` with [4731h] 0 meanwhile; `update_game_area_on_screen`, and
/// `sky_fade_task` while [46D7h] runs. CX kept.
pub fn scene_2a(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4821)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let cx0 = c.reg(CX);
    c.push(cx0);
    c.call(entry::COPY_GAME_AREA_TO_SCREEN_FB2_TO_FB1, 0x4825)?;
    c.run(0x4825, 2)?;
    resources::open_resource(&mut c, 0x2a, 0x482b)?;
    for (at, to) in [(0x482bu16, 0xc0f4u16), (0x482e, 0xc07c), (0x4831, 0x3a95)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    let z = c.byte(g::ORNI_SPEED);
    c.run(0x4834, 3 + if z == 0x0d { 2 } else { 0 })?;
    c.set_reg8(r8::AL, z);
    if z == 0x0d {
        let ax = c.reg(AX);
        c.push(ax);
        c.call(entry::CALL_PCM_AUDIO_VTABLE_FUNC_5, 0x483f)?;
        c.run(0x483f, 1)?;
        let a = c.pop();
        c.set_reg(AX, a);
    }
    let al = c.reg8(r8::AL);
    let steps = al.wrapping_sub(0x0e);
    let move_ = al > 0x0e;
    if move_ {
        let cl = (c.word_in(SS, c.reg(SP)) & 0xff) as u8;
        let neg = cl & 0x80 != 0;
        c.run(0x4840, 2 + 5 + neg as u32 + 1 + 3 * steps as u32 + 3 + 1)?;
        let a = pure::sub(B, al as u16, 0x0e);
        c.set_reg8(r8::AL, a as u8);
        let x = c.pop();
        c.push(x);
        let mut cx = 5u16;
        if neg {
            cx = pure::neg(W, 5);
        }
        c.set_reg(CX, cx);
        let mut dx = c.reg(DX);
        let mut ah = a;
        for _ in 0..steps {
            dx = pure::sub(W, dx, cx);
            ah = pure::dec(B, ah);
        }
        c.set_reg(DX, dx);
        c.set_reg(AX, ah << 8 | a);
        c.mul8(a as u8);
        let p = c.reg(AX);
        let p = c.m.cpu.shift(7, W, p as u32, 1) as u16;
        c.set_reg(AX, p);
        let bx = c.reg(BX);
        let bx = pure::sub(W, bx, p);
        c.set_reg(BX, bx);
    } else {
        c.run(0x4840, 3)?;
        let a = pure::sub(B, al as u16, 0x0e);
        c.set_reg8(r8::AL, a as u8);
    }
    c.call(entry::DRAW_ORNI, 0x4860)?;
    c.run(0x4860, 1)?;
    c.call(entry::GET_ORNI_POSITION, 0x4863)?;
    let ov = c.byte(g::LOCATION_SPARE_EQUIPMENT_1);
    c.run(0x4863, 3 + if ov != 0 { 4 } else { 1 })?;
    c.set_reg(CX, ov as u16);
    if ov != 0 {
        let z = c.byte(g::ORNI_SPEED);
        c.set_reg8(r8::AL, z);
        let ax = c.reg(AX);
        c.push(ax);
        c.set_byte(g::ORNI_SPEED, 0);
        c.call(entry::DRAW_ORNIS, 0x4877)?;
        c.run(0x4877, 3)?;
        let a = c.pop();
        c.set_reg(AX, a);
        c.set_byte(g::ORNI_SPEED, a as u8);
    }
    c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, 0x487e)?;
    let k = c.byte(g::FRAME_TASKS_ACTIVE);
    c.run(0x487e, 2 + if k != 0 { 1 } else { 2 })?;
    if k != 0 {
        c.call(entry::SKY_FADE_TASK, 0x4888)?;
        c.run(0x4888, 2)?;
    }
    let x = c.pop();
    c.set_reg(CX, x);
    c.ret()
}

/// `sub_af26`: `loc_0d7ad`, the buttons 1E1Ah, `loc_0af00`, [2406h] 0,
/// `loc_0d33a` (BP 2032h, BX D917h, CX 0), then [`panel_with_head`].
pub fn open_dialogue_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xaf26)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::FRIEZE_SIDES_OPEN_BOOK, 0xaf29)?;
    c.run(0xaf29, 2)?;
    screens::set_buttons_from(&mut c, 0x1e1a, 0xaf2f)?;
    c.run(0xaf2f, 1)?;
    c.call(entry::MARK_DIALOGUE_BUTTONS, 0xaf32)?;
    c.run(0xaf32, 5)?;
    c.set_word(g::BOOK_PAGE_KINDS, 0);
    c.set_reg(BP, 0x2032);
    c.set_reg(BX, 0xd917);
    c.set_reg(CX, 0);
    c.call(entry::INSTALL_UI_LIST, 0xaf43)?;
    panel_with_head_at(&mut c, 0xaf43)
}

/// `sub_af43`: bit 2 of [0C6h] set, `loc_0c432`, `loc_0c2f2` with AL
/// 32h, [1C30h] 0, then the head and shoulders.
pub fn panel_with_head(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xaf43)?;
    let mut c = Ctx::new(m);
    panel_with_head_at(&mut c, start)
}

fn panel_with_head_at(c: &mut Ctx, at: u16) -> Result<(), Bail> {
    c.run(at, 2)?;
    let v = c.economy().book;
    let v = c.or(B, v as u16, 2);
    c.update_economy(|t| t.book = v as u8);
    c.call(entry::CLEAR_GAME_AREA, 0xaf4b)?;
    c.run(0xaf4b, 2)?;
    gfx::draw_resource_sprite_0(c, 0x32, 0xaf50)?;
    c.run(0xaf50, 2)?;
    c.set_byte(g::BOOK_VIDEO_BUTTON_FLAGS, 0);
    ui_draw_head_and_shoulders(c.m, 0x1797)
}

/// `loc_03d2f`: the character AL (AH: its sprite flags) drawn at (DX,
/// BX) from resource 26h (the place kept at 47F8h + 4 * AL; from 0Fh up
/// the extras as 0Fh with [476Ch] = AL - 0Fh): its sentence picked
/// (`pick_sentence`); in phases 15h..1Fh with flag 4 (`loc_0127c`, CF)
/// 11h, 35h lower; 0Ch with bit 10h of [10A7h] as 12h; sprites 2 * AL
/// and the next one; the resource opened before back.
pub fn draw_character(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x3d2f)?;
    let mut c = Ctx::new(m);
    c.run(start, 10)?;
    let r = c.word(g::RESOURCE_ID);
    c.push(r);
    let ax = c.reg(AX);
    c.push(ax);
    let a = ax & 0xff;
    c.set_reg(AX, a);
    let di = pure::shl1(W, a, 2);
    c.set_reg(DI, di);
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    c.set_word(di.wrapping_add(0x47f8), dx);
    c.set_word(di.wrapping_add(0x47fa), bx);
    resources::open_resource(&mut c, 0x26, 0x3d4a)?;
    let ax = c.word_in(SS, c.reg(SP));
    let al = ax as u8;
    c.run(0x3d4a, 5 + if al >= 0x0f { 3 } else { 0 })?;
    let ax = c.pop();
    c.set_reg(AX, ax);
    c.set_reg8(r8::CH, (ax >> 8) as u8);
    if al >= 0x0f {
        let e = pure::sub(B, al as u16, 0x0f);
        c.set_byte(g::CHARACTER_15_SLOT, e as u8);
        c.set_reg8(r8::AL, 0x0f);
    }
    c.call(entry::PICK_SENTENCE, 0x3d5b)?;
    c.run(0x3d5b, 1)?;
    let four_in_phases_15_to_1f = story::four_in_phases_15_to_1f(&mut c, 0x3d5e)?;
    let mut al = if four_in_phases_15_to_1f { 0x11 } else { c.reg8(r8::AL) };
    let f = c.character(who::HARKONNEN as usize).flags;
    let swap = al == who::HARKONNEN as u8 && f & 0x10 != 0;
    let n = 1 + if four_in_phases_15_to_1f { 2 } else { 0 } + 2 + if al == who::HARKONNEN as u8 { 2 + swap as u32 } else { 0 } + 4;
    c.run(0x3d5e, n)?;
    if four_in_phases_15_to_1f {
        c.set_reg8(r8::AL, 0x11);
        let bx = c.reg(BX);
        let bx = pure::add(W, bx, 0x35);
        c.set_reg(BX, bx);
    }
    if al == 0x0c {
        if swap {
            al = 0x12;
        }
    }
    let ch = c.reg8(r8::CH);
    let a = pure::shl1(B, al as u16, 1);
    let ax = (ch as u16) << 8 | a;
    c.set_reg(AX, ax);
    c.push(ax);
    c.call(entry::DRAW_SPRITE, 0x3d7a)?;
    c.run(0x3d7a, 3)?;
    let a = c.pop();
    let a = pure::inc(W, a);
    c.set_reg(AX, a);
    c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x3d7f)?;
    c.run(0x3d7f, 2)?;
    let r = c.pop();
    c.set_reg(AX, r);
    super::resources::open_resource_by_index(c.m, 0xc13e)
}

/// `loc_0d48a`: the button CL's label (AX the phrase with flags, from
/// `font_select_small_font`) on the screen ([0DBDAh] kept; the back
/// buffer when [0DCE6h] is positive): at (5Dh, the button's +2 + 1) of
/// the button 1B48h + 0Eh * CL, in F3h on F5h, or with bit 14 clear
/// highlighted (+8 bit 7) in FAh, swapped when bit 15 is set; then a
/// space, the string, and the box (5Dh..E3h, 7 high) drawn by the
/// driver (far [38DDh]) in the background colour.
pub fn button_label(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xd48a)?;
    let mut c = Ctx::new(m);
    c.run(0xd48a, 2)?;
    let fb = c.screen_buffers().active;
    c.push(fb);
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0xd491)?;
    let k = c.byte(g::TRANSITION_ACTIVE);
    let back = (k as i8) > 0;
    c.run(0xd491, 2 + back as u32)?;
    if back {
        c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0xd49b)?;
    }
    c.run(0xd49b, 1)?;
    c.call(entry::FONT_SELECT_SMALL_FONT, 0xd49e)?;
    c.run(0xd49e, 9)?;
    let ax = c.reg(AX);
    c.set_reg(SI, ax);
    c.set_reg8(r8::AL, 0x0e);
    let cl = c.reg8(r8::CL);
    c.mul8(cl);
    let p = c.reg(AX);
    c.set_reg(DI, p);
    let di = p.wrapping_add(0x1b48);
    c.set_reg(DI, di);
    let bx = UiElement(di).y0(&mut c).wrapping_add(1);
    video::set_draw_position(&mut c, 0x5d, bx, 0xd4b4)?;
    let text = ax & 0x3fff;
    let ah = (ax >> 8) as u8;
    let lit = ah & 0x40 == 0;
    let swap = lit && ah & 0x80 != 0;
    c.run(0xd4b4, 5 + if text == 0 { 0 } else { 3 + if lit { 4 + swap as u32 } else { 0 } + 2 })?;
    c.set_byte(g::TEXT_BACK_COLOUR, 0xf3);
    let f = UiElement(di).flags(&mut c) & !ui_flag::LIVE;
    UiElement(di).set_flags(&mut c, f);
    c.set_reg(AX, ax);
    c.set_reg(SI, text);
    if text != 0 {
        // The colours: F5h; a live one highlighted (+8 bit 7) in FAh,
        // swapped with the background for bit 15.
        c.set_reg8(r8::AL, 0xf5);
        if lit {
            UiElement(di).set_flags(&mut c, f | ui_flag::LIVE);
            c.set_reg8(r8::AL, 0xfa);
            if swap {
                let old = c.byte(g::TEXT_BACK_COLOUR);
                c.set_byte(g::TEXT_BACK_COLOUR, 0xfa);
                c.set_reg8(r8::AL, old);
            }
        }
        let al = c.reg8(r8::AL);
        c.set_byte(g::TEXT_COLOUR, al);
        c.call(entry::GET_PHRASE_OR_COMMAND_STRING_SI, 0xd4e0)?;
        c.run(0xd4e0, 2)?;
        c.set_reg8(r8::AL, 0x20);
        let to = c.word(g::FONT_DRAW);
        c.call(to, 0xd4e6)?;
        c.run(0xd4e6, 1)?;
        c.call(entry::FONT_DRAW_STRING, 0xd4e9)?;
    }
    c.run(0xd4e9, 1)?;
    let (pen_x, _) = video::draw_position(&mut c, 0xd4ec)?;
    c.run(0xd4ec, 8)?;
    c.set_reg(SI, 0xdce9);
    let (dx, bx) = (pen_x, c.reg(BX));
    c.set_word(g::LABEL_RECT, dx);
    c.set_word(g::LABEL_RECT_TOP, bx);
    c.set_word(g::LABEL_RECT_RIGHT, 0xe3);
    let b = c.add(W, bx, 7); // through the driver's far call (reads none); not shown unread after
    c.set_reg(BX, b);
    c.set_word(g::LABEL_RECT_BOTTOM, b);
    let bg = c.byte(g::TEXT_BACK_COLOUR);
    c.set_reg8(r8::AL, bg);
    let es = c.screen_buffers().active;
    c.set_sreg(pc::cpu::ES, es);
    c.interp(0xd506, 0xd50a)?;
    c.run(0xd50a, 2)?;
    let v = c.pop();
    c.update_screen_buffers(|t| t.active = v);
    c.ret()
}
