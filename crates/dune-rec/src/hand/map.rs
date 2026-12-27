//! The map screen: its view rect ([`VIEW`]), the cursor's place on it,
//! the mouse rect, marks and rects copied around.

use super::game::{Particle, Troop, particle_flag};
use super::draw;
use super::ecology;
use super::harkonnen;
use super::text;
use super::tasks;
use super::screens;
use super::screen;
use super::saves;
use super::resources;
use super::globe;
use super::gfx;
use super::files;
use super::math;
use super::video;
use super::story;
use super::troops;
use super::records;
use super::cursor;
use super::entry;
use super::globals as g;
use super::pure;
use super::game::{Location, location_flag};
use super::{B, Ctx, W, entered, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CS, CX, DI, DS, DX, ES, SI, SP, SS, ZF},
    rec::Bail,
};

mod code {
    pub const SAVE_REGS: u16 = 0xe270;
    pub const RESTORE_REGS: u16 = 0xe283;
    pub const GET_MAP_POSITION: u16 = 0x407e;
    pub const PARTICLES_UPDATE_DIRTY_RECT: u16 = 0xc6ad;
}

/// The map's view rect: left, top, right, bottom.
const VIEW: u16 = 0x46e3;
const SPRITE_LIST_MAP: u16 = 0x194a;

/// `loc_0557b`: DX, BX = the point at [`g::PLACE_BOX`].
pub fn place_box_origin(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x557b)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let (x, y) = (c.word(g::PLACE_BOX), c.word(g::PLACE_BOX + 2));
    c.set_reg(DX, x);
    c.set_reg(BX, y);
    c.ret()
}

/// [`place_box_origin`] called: the point of the place box (DX, BX).
pub(super) fn place_box_point(c: &mut Ctx, ret: u16) -> Result<(u16, u16), Bail> {
    c.call(entry::PLACE_BOX_ORIGIN, ret)?;
    Ok((c.reg(DX), c.reg(BX)))
}

/// `loc_058e4`: `loc_057e5` with a 100h-byte buffer on the stack (BP),
/// then the driver's function at 395Dh with BH = [4722h].
pub fn recolour_map_regions(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x58e4)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let sp = c.reg(SP).wrapping_sub(0x100);
    c.set_reg(SP, sp);
    c.set_reg(BP, sp);
    c.call(entry::REGION_COLOURS, 0x58ed)?;
    c.run(0x58ed, 1)?;
    let bh = c.byte(g::PLACE_VIEW_STRENGTH);
    c.set_reg8(r8::BH, bh);
    c.interp(0x58f1, 0x58f5)?;
    c.run(0x58f5, 2)?;
    let sp = c.reg(SP).wrapping_add(0x100);
    c.set_reg(SP, sp);
    c.ret()
}

/// `loc_05982`: the driver's function at 3961h on the screen buffer, at
/// the point at 11C1h, SI = 0AAh, CX = 6Ch (registers kept).
pub fn toggle_drag_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5982)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::SAVE_REGS, 0x5985)?;
    c.run(0x5985, 5)?;
    let (x, y) = (c.travel().kept[0], c.travel().kept[1]);
    c.set_reg(DX, x);
    c.set_reg(BX, y);
    c.set_reg(SI, 0xaa);
    c.set_reg(CX, 0x6c);
    let screen = c.screen_buffers().screen;
    c.set_sreg(ES, screen);
    c.interp(0x5997, 0x599b)?;
    c.run(0x599b, 1)?;
    c.call(code::RESTORE_REGS, 0x599e)?;
    c.run(0x599e, 1)?;
    c.ret()
}

/// `loc_05ad9`: the mouse rect = the view.
pub fn mouse_rect_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5ad9)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(SI, VIEW);
    super::input::set_some_mouse_rect(c.m, 0xdaaa)
}

/// `loc_05ad3`: the click handler 1A9Eh, and the mouse rect = the view.
pub fn map_click_handler_and_rect(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5ad3)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    screens::set_click(&mut c, 0x1a9e, 0x5ad9)?;
    c.run(0x5ad9, 2)?;
    c.set_reg(SI, VIEW);
    super::input::set_some_mouse_rect(c.m, 0xdaaa)
}

/// `loc_05b10`: `loc_08850`, then with bit 40h of [46EBh] the mouse rect
/// = the rect at [`g::PLACE_BOX`].
pub fn redraw_and_reclip_mouse(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b10)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::REDRAW_AND_HANDLE, 0x5b13)?;
    let kinds = c.map_view().mode;
    let on = kinds & 0x40 != 0;
    c.run(0x5b13, if on { 5 } else { 3 })?;
    if !on {
        return c.ret();
    }
    c.set_reg(SI, g::PLACE_BOX);
    super::input::set_some_mouse_rect(c.m, 0xdaaa)
}

/// From 5B60 (`at`, `prefix` instructions before, done by `ops`): the mark
/// at (DX, BX).
fn set_mark(c: &mut Ctx, at: u16, prefix: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    c.run(at, prefix + 3)?;
    ops(c);
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    c.set_word(g::MAP_MARK_Y, bx);
    c.set_word(g::MAP_MARK, dx);
    c.ret()
}

/// `loc_05b60`: the mark at (DX, BX).
pub fn set_mark_dx_bx(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b60)?;
    set_mark(&mut Ctx::new(m), start, 0, |_| {})
}

/// `loc_05b55`: the mark at the point of the record at DI (+2, +4).
pub fn set_mark_at_record(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b55)?;
    set_mark(&mut Ctx::new(m), start, 3, |c| {
        let di = c.reg(DI);
        let (x, y) = (c.word(di.wrapping_add(2)), c.word(di.wrapping_add(4)));
        c.set_reg(DX, x);
        c.set_reg(BX, y);
    })
}

/// `loc_05b5d`: the mark at the map position (`get_map_position`).
pub fn set_mark_at_map_position(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b5d)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::GET_MAP_POSITION, 0x5b60)?;
    set_mark(&mut c, 0x5b60, 0, |_| {})
}

/// From 5B96: the view rect copied to DI (4 words). The stretch from `at`
/// has `prefix` instructions before, done by `ops`.
fn copy_view(c: &mut Ctx, at: u16, prefix: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    c.run(at, prefix + 8)?;
    ops(c);
    c.set_reg(SI, VIEW);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    for _ in 0..4 {
        c.movs(W);
    }
    c.ret()
}

/// `loc_05b96`: the view rect to DI.
pub fn copy_view_to_di(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b96)?;
    copy_view(&mut Ctx::new(m), start, 0, |_| {})
}

/// `loc_05b93`: the view rect to the clip rect (D834h).
pub fn copy_view_to_clip_rect(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b93)?;
    copy_view(&mut Ctx::new(m), start, 1, |c| c.set_reg(DI, 0xd834))
}

/// `loc_05b8d`: the view rect to D83Ch and to the clip rect.
pub fn copy_view_to_both_rects(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b8d)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(DI, 0xd83c);
    c.call(entry::COPY_VIEW_TO_DI, 0x5b93)?;
    copy_view(&mut c, 0x5b93, 1, |c| c.set_reg(DI, 0xd834))
}

/// `loc_05beb`: with the map's sprite list in use, the list dropped and
/// the dirty rect redrawn (registers kept).
pub fn drop_map_sprite_list(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5beb)?;
    let mut c = Ctx::new(m);
    let list = c.word(g::SPRITE_LIST);
    let ours = list == SPRITE_LIST_MAP;
    c.run(start, 3)?;
    if !ours {
        return c.ret();
    }
    c.call(code::SAVE_REGS, 0x5bf6)?;
    c.run(0x5bf6, 3)?;
    let old = c.word(g::SPRITE_LIST);
    c.set_word(g::SPRITE_LIST, 0);
    saves::redraw_rect(&mut c, old, 0x5bff)?;
    c.run(0x5bff, 1)?;
    c.call(code::RESTORE_REGS, 0x5c02)?;
    c.run(0x5c02, 1)?;
    c.ret()
}

/// `loc_05d1d`: CF set when (DX, BX) is in the view (right, bottom out).
pub fn in_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5d1d)?;
    let mut c = Ctx::new(m);
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    let v = c.map_view().rect;
    let n = if dx < v[0] {
        4
    } else if dx >= v[2] {
        6
    } else if bx < v[1] {
        9
    } else {
        10
    };
    c.run(start, n)?;
    // Its callers read CF alone.
    let inside = dx >= v[0] && dx < v[2] && bx >= v[1] && bx < v[3];
    c.ret_cf(inside)
}

/// [`in_view`] called: whether (DX, BX) is in the view.
pub(super) fn point_in_view(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0x5d1d, ret)
}

/// `loc_062d6`: `loc_0b647`, then CF set when (DX, BX) is outside the
/// view (right, bottom out).
pub fn map_point_outside_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x62d6)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::MAP_TO_SCREEN, 0x62d9)?;
    outside_view_tail(&mut c)
}

/// [`map_point_outside_view`] called: whether (DX, BX) is outside the view.
pub(super) fn outside_view(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0x62d6, ret)
}

/// From 62D9: CF set when (DX, BX) is outside the view (right, bottom
/// out); returns.
fn outside_view_tail(c: &mut Ctx) -> Result<(), Bail> {
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    let v = c.map_view().rect;
    let n = if dx < v[0] {
        3
    } else if dx >= v[2] {
        6
    } else if bx < v[1] {
        8
    } else {
        10
    };
    c.run(0x62d9, n)?;
    c.cmp(W, dx, v[0]);
    if dx >= v[0] {
        c.cmp(W, dx, v[2]);
        let cf = c.flag(CF);
        c.set_flag(CF, !cf);
        if dx < v[2] {
            c.cmp(W, bx, v[1]);
            if bx >= v[1] {
                c.cmp(W, bx, v[3]);
                let cf = c.flag(CF);
                c.set_flag(CF, !cf);
            }
        }
    }
    c.ret()
}

/// `loc_05d36`: CF set when the location at DI is of kind 28h or more
/// with bit 8 of byte 0Ah, or of a kind below 28h.
pub fn location_kind_check(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5d36)?;
    let mut c = Ctx::new(m);
    let di = c.reg(DI);
    let kind = Location(di).kind(&mut c);
    let f = Location(di).flags(&mut c);
    let n = if kind < 0x28 { 3 } else if f & location_flag::RAIDED == 0 { 5 } else { 6 };
    c.run(start, n)?;
    // Its callers read CF alone.
    c.ret_cf(kind < 0x28 || f & location_flag::RAIDED != 0)
}

/// [`location_kind_check`] called: whether the location loops skip the location at DI: of a kind below 28h, or with bit 8 of byte 0Ah.
pub(super) fn location_skipped(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0x5d36, ret)
}

/// `loc_05ed0`: BP = the 6-byte entry at A5C0h.. (SS) whose word is DI
/// (ZF set), or the 0 one at the end (ZF clear).
pub fn find_marker(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5ed0)?;
    let mut c = Ctx::new(m);
    let wanted = c.reg(DI);
    let mut entry = 0xa5bau16;
    let mut cost = 1;
    let (word, found) = loop {
        entry = entry.wrapping_add(6);
        let w = c.word_in(SS, entry);
        cost += 4;
        if w == wanted {
            cost += 1;
            break (w, true);
        }
        cost += 2;
        if w == 0 {
            cost += 2;
            break (w, false);
        }
    };
    c.run(start, cost)?;
    c.set_reg(AX, word);
    c.set_reg(BP, entry);
    // Its callers read ZF alone: the match's `cmp`, or `or bp, bp` at the
    // end (BP is never 0).
    c.ret_zf(found)
}

/// [`find_marker`] called: whether a marker's word is DI (BP = its entry).
pub(super) fn marker_found(c: &mut Ctx, location: u16, ret: u16) -> Result<bool, Bail> {
    c.set_reg(DI, location);
    c.call_zf(0x5ed0, ret)
}

/// `loc_06144`: [0FDh] = `loc_060f8`'s AL with bit 0 (registers kept).
pub fn note_battle_balance(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6144)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::SAVE_REGS, 0x6147)?;
    c.run(0x6147, 2)?;
    let es = c.sreg(ES);
    c.push(es);
    c.call(entry::LOCATION_BALANCE, 0x614b)?;
    c.run(0x614b, 4)?;
    let al = c.reg8(r8::AL);
    let al = pure::or(B, al as u16, 1) as u8;
    c.set_reg8(r8::AL, al);
    c.update_situation(|t| t.battle_balance = al);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.call(code::RESTORE_REGS, 0x6154)?;
    c.run(0x6154, 1)?;
    c.ret()
}

/// `loc_0633b`: `loc_0634d` from 12h above the mark down, a row at a time,
/// while it clears CF.
pub fn scan_up_from_mark(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x633b)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let (x, y) = (c.word(g::MAP_MARK), c.word(g::MAP_MARK_Y));
    c.set_reg(DX, x);
    c.set_reg(BX, y.wrapping_sub(0x12));
    c.call(entry::SCAN_ROW_BOTH_WAYS, 0x6349)?;
    loop {
        let cf = c.flag(CF);
        c.run(0x6349, 3)?;
        let bx = c.reg(BX).wrapping_add(1);
        c.set_reg(BX, bx);
        if cf {
            return c.ret();
        }
        c.call(entry::SCAN_ROW_BOTH_WAYS, 0x6349)?;
    }
}

/// `loc_06515`: `loc_05d50`, then the move of the record at DI set up
/// ([4736h] = 44h, CX = its byte 0Bh, its words 0Ch, 0Eh (as a signed
/// byte) to D81Ch, D818h; the step routine patched to 653Ah) and
/// `loc_064b2`.
pub fn start_move(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x6515, "water spread", |w, r| { let _ = &r; super::native_jobs::start_move_check(w, r.di) }, start_move_frame)
}

fn start_move_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6515)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::COUNT_SHOWN_LOCATION, 0x6518)?;
    c.run(0x6518, 10)?;
    c.set_byte(g::MOVE_TRAIL_PATTERN, 0x44);
    let di = c.reg(DI);
    let cl = c.byte(di.wrapping_add(0x0b));
    c.set_reg(CX, cl as u16);
    c.set_word_in(CS, 0x64ed, 0x653a);
    let a = c.word(di.wrapping_add(0x0c));
    c.set_word(g::SPAN_CENTRE_X, a);
    let b = c.word(di.wrapping_add(0x0e));
    let b = b as u8 as i8 as u16;
    c.set_reg(AX, b);
    c.set_word(g::SPAN_ROW, b);
    c.call(entry::CIRCLE_WALK, 0x6539)?;
    c.run(0x6539, 1)?;
    c.ret()
}

/// `loc_080c8`: [4738h] and the words at 4718h..471Ch cleared.
pub fn clear_picked_locations(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x80c8)?;
    let mut c = Ctx::new(m);
    c.run(start, 6)?;
    c.set_byte(g::PICKED_COUNT, 0);
    c.set_reg(AX, 0);
    for at in [0x4718, 0x471a, 0x471c] {
        c.set_word(at, 0);
    }
    c.ret()
}

/// `loc_081d7`: an entry at DI: DX at +4, then `loc_0b647`'s point (DX, BX)
/// at +0, +2; DI on to the next, marked 8000h.
pub fn add_point_entry(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x81d7)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let (di, dx) = (c.reg(DI), c.reg(DX));
    c.set_word(di.wrapping_add(4), dx);
    c.push(di);
    c.call(entry::MAP_TO_SCREEN, 0x81de)?;
    c.run(0x81de, 6)?;
    let di = c.pop();
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    c.set_word(di, dx);
    c.set_word(di.wrapping_add(2), bx);
    let di = pure::add(W, di, 6);
    c.set_reg(DI, di);
    c.set_word(di, 0x8000);
    c.ret()
}

/// [`add_point_entry`] called: an entry at DI for the map point (DX, BX) and its screen point.
pub(super) fn add_point(c: &mut Ctx, along: u16, row: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(DX, along);
    c.set_reg(BX, row);
    c.call(entry::ADD_POINT_ENTRY, ret)
}

/// `loc_082a0`: ZF set when the current UI elements are one of the two
/// map lists (212Eh, 2136h) and bit 40h of [46EBh] is set (AL then its
/// complement).
pub fn map_list_without_40(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x82a0)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let ui_list = cursor::current_ui_list(&mut c, 0x82a3)?;
    let first = ui_list == 0x212e;
    let ours = first || ui_list == 0x2136;
    c.run(0x82a3, if first { 2 } else { 3 } + 1 + if ours { 3 } else { 0 } + 1)?;
    let k = c.map_view().mode;
    if ours {
        c.set_reg8(r8::AL, !k);
    }
    // Its callers read ZF alone.
    c.ret_zf(ours && k & 0x40 != 0)
}

/// [`map_list_without_40`] called: whether the current UI elements are one of the two map lists, with bit 40h of [46EBh].
pub(super) fn map_list_with_40(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_zf(0x82a0, ret)
}

/// `loc_0848f`: `loc_08347` while the troop at SI is at the location at
/// [11D3h] and without bit 40h; DI = that location, ZF from `or di, di`.
pub fn drop_reached_waypoints(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x848f)?;
    let mut c = Ctx::new(m);
    let (mut at, mut jmp) = (start, 0);
    loop {
        let si = c.reg(SI);
        let di = c.word(g::FOLLOWED_TROOP_PLACE);
        let here = Troop(si).location(&mut c) == di;
        let f = Troop(si).state(&mut c);
        let go = here && f & 0x40 == 0;
        c.run(at, jmp + if !here { 5 } else if !go { 7 } else { 6 })?;
        c.set_reg(DI, di);
        if !go {
            // Its callers read ZF alone.
            return c.ret_zf(di == 0);
        }
        c.call(entry::SHIFT_FOLLOWED_TROOP_NOTE, 0x84a1)?;
        (at, jmp) = (0x84a1, 1);
    }
}

/// [`drop_reached_waypoints`] called: whether a followed place is left once the reached waypoints are dropped (DI = it).
pub(super) fn followed_place(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    Ok(!c.call_zf(0x848f, ret)?)
}

/// `loc_08770`: with [1954h] set, `loc_0878c` with [46F3h] cleared, then
/// [`g::TEXT_BOX_FLAGS`] cleared (registers kept).
pub fn refresh_map_panel_buttons(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8770)?;
    let mut c = Ctx::new(m);
    let v = c.byte(g::SHOWN_TROOP);
    c.run(start, 3)?;
    if v == 0 {
        return c.ret();
    }
    c.call(code::SAVE_REGS, 0x877a)?;
    c.run(0x877a, 2)?;
    c.update_map_selection(|t| t.map_screen = 0);
    c.call(entry::MAP_PANEL_BUTTONS, 0x8782)?;
    c.run(0x8782, 2)?;
    c.set_word(g::TEXT_BOX_FLAGS, 0);
    c.call(code::RESTORE_REGS, 0x878b)?;
    c.run(0x878b, 1)?;
    c.ret()
}

/// `loc_08850`: `loc_07b36`, then the handler at [46EDh].
pub fn redraw_and_handle(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8850)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::REDRAW_MAP_AND_PANEL, 0x8853)?;
    c.run(0x8853, 1)?;
    let h = c.map_view().redraw;
    c.call(h, 0x8857)?;
    c.run(0x8857, 1)?;
    c.ret()
}

/// `loc_08ac3`: [47E0h] = AL, bit 10h of [47DEh] cleared.
pub fn set_sentence_voice_part(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8ac3)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let al = c.reg8(r8::AL);
    c.update_sentence(|t| t.voice_part = al);
    let v = c.sentence().entry_flags;
    let low = pure::and(B, v & 0xff, 0xef);
    c.update_sentence(|t| t.entry_flags = v & 0xff00 | low);
    c.ret()
}

/// `loc_08fd1`: the record at 1BE2h drawn by the driver (function at
/// 38DDh) in colour [18F2h], after setting it (+8 = 80h, +0Ch = 7BEDh,
/// +2 two up); its word 2 two down after (SI kept).
pub fn draw_text_box_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8fd1)?;
    let mut c = Ctx::new(m);
    c.run(start, 7)?;
    let si = c.reg(SI);
    c.push(si);
    let r = g::TEXT_BOX;
    c.set_reg(SI, r);
    c.set_word(r + 8, 0x80);
    c.set_word(r + 0x0c, 0x7bed);
    let y = c.word(r + 2);
    let y = pure::sub(W, y, 2);
    c.set_word(r + 2, y);
    let al = c.byte(g::PLACE_PANEL_FILL);
    c.set_reg8(r8::AL, al);
    let fb = c.screen_buffers().active;
    c.set_sreg(ES, fb);
    c.interp(0x8fea, 0x8fee)?;
    c.run(0x8fee, 3)?;
    let y = c.word(r + 2).wrapping_add(2);
    c.set_word(r + 2, y);
    let si = c.pop();
    c.set_reg(SI, si);
    c.ret()
}

/// `loc_09025`: the driver's function at 38C9h on the active framebuffer:
/// 140h wide from (0, 92h - [4793h]), [4793h] high (CH = FFh), the image
/// at [`g::TEXT_SHEET`]; the top noted at [4782h].
pub fn draw_text_sheet(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9025)?;
    let mut c = Ctx::new(m);
    c.run(start, 9)?;
    let h = c.text_box().pen[1];
    c.set_reg(CX, h);
    let top = 0x92u16.wrapping_sub(h);
    c.set_reg(BX, top);
    c.set_reg(DX, 0);
    c.set_reg8(r8::CH, 0xff);
    c.set_reg(DI, 0x140);
    let si = c.word(g::TEXT_SHEET);
    c.set_reg(SI, si);
    let fb = c.screen_buffers().active;
    c.set_sreg(ES, fb);
    c.update_phrase(|t| t.sheet_top = top);
    c.interp(0x9041, 0x9045)?;
    c.run(0x9045, 1)?;
    c.ret()
}

/// From 49A0 (the stretch from `at`, `prefix` instructions before, done by
/// `ops`): the zoomed map drawn into the back buffer (the clip rect the
/// view, `map_draw_zoomed_globe` in hotspot mode, `loc_05b69`, the icons,
/// `loc_05dce`), the place's mark (sprite 2Eh, `loc_062c9`) when there is
/// one in view; then the front buffer active again.
fn draw_zoomed_map(c: &mut Ctx, at: u16, prefix: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    c.run(at, prefix + 1)?;
    ops(c);
    c.call(entry::SET_BACKBUFFER_AS_FRAME_BUFFER, 0x49a3)?;
    c.run(0x49a3, 1)?;
    c.call(entry::COPY_VIEW_TO_CLIP_RECT, 0x49a6)?;
    c.run(0x49a6, 2)?;
    c.update_map_view(|t| t.mode = 1);
    c.call(entry::DRAW_ZOOMED_GLOBE, 0x49ae)?;
    c.run(0x49ae, 1)?;
    c.call(entry::FRAME_VIEW, 0x49b1)?;
    c.run(0x49b1, 1)?;
    c.call(entry::LOAD_ICONES_SPRITES, 0x49b4)?;
    c.run(0x49b4, 1)?;
    c.call(entry::LIST_SHOWN_LOCATIONS, 0x49b7)?;
    let si = c.travel().target;
    c.run(0x49b7, 3 + (si != 0) as u32 + if si == 0 { 2 } else { 0 })?;
    c.set_reg(SI, si);
    c.or(W, si, si);
    if si != 0 {
        let out = record_off_view(c, 0x49c2)?;
        c.run(0x49c2, if out { 3 } else { 5 })?;
        if !out {
            let bx = c.reg(BX);
            let bx = c.dec(W, bx);
            c.set_reg(BX, bx);
            let dx = c.reg(DX);
            let dx = c.dec(W, dx);
            c.set_reg(DX, dx);
            c.set_reg(AX, 0x2e);
            c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x49cc)?;
            c.run(0x49cc, 2)?;
        }
    }
    c.update_map_view(|t| t.mode = 0);
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `loc_049a0` (the map's redraw handler): see [`draw_zoomed_map`].
pub fn zoomed_map_redraw_handler(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x49a0)?;
    draw_zoomed_map(&mut Ctx::new(m), start, 0, |_| {})
}

/// `loc_04988`: the zoomed map opened: [46FCh] cleared, the mark at the
/// map position, the view rect from 148Ah, the redraw handler 49A0h, and
/// [`draw_zoomed_map`].
pub fn open_zoomed_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4988)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.update_map_selection(|t| t.subject = 0);
    c.call(entry::SET_MARK_AT_MAP_POSITION, 0x4991)?;
    c.run(0x4991, 3)?;
    video::copy_rect_to(&mut c, 0x148a, VIEW, 0x499a)?;
    draw_zoomed_map(&mut c, 0x499a, 1, |c| c.set_word(g::MAP_VIEW_REDRAW, 0x49a0))
}

/// `loc_05198`: the step (DX, BX) for the direction AL (0..FFh, 40h a
/// quarter): 20h along the axis of the quarter it is in, signed, the rest
/// across (from AL).
pub fn direction_step(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5198)?;
    let mut c = Ctx::new(m);
    let ax = c.reg(AX);
    let bl = (ax as u8).wrapping_add(0x20);
    let bh = bl & 0x7f;
    let neg = bl & 0x80 != 0;
    let along = bh >= 0x40;
    c.run(start, 6 + if along { 4 } else { 3 } + if neg { 3 } else { 0 } + 3)?;
    let b = pure::add(B, ax & 0xff, 0x20);
    let h = pure::and(B, b, 0x7f);
    c.set_reg(BX, h << 8 | b);
    let mut al = ax as u8;
    if along {
        let mut dx = 0x20u16;
        al = pure::sub(B, al as u16, 0x40) as u8;
        if neg {
            dx = pure::neg(W, dx);
            al = pure::sub(B, al as u16, 0x80) as u8;
            al = pure::neg(B, al as u16) as u8;
        }
        c.set_reg(DX, dx);
        let v = al as i8 as u16;
        c.set_reg(AX, v);
        c.set_reg(BX, v);
    } else {
        let mut bx = 0xffe0u16;
        if neg {
            al = pure::sub(B, al as u16, 0x80) as u8;
            al = pure::neg(B, al as u16) as u8;
            bx = pure::neg(W, bx);
        }
        c.set_reg(BX, bx);
        let v = al as i8 as u16;
        c.set_reg(AX, v);
        c.set_reg(DX, v);
    }
    c.ret()
}

/// [`direction_step`] called: the step for the direction AL (DX, BX).
pub(super) fn step_for_direction(c: &mut Ctx, ret: u16) -> Result<(u16, u16), Bail> {
    c.call(entry::DIRECTION_STEP, ret)?;
    Ok((c.reg(DX), c.reg(BX)))
}

/// `loc_05323`: for the place at [BP] (SS): `loc_05133` with its words 2,
/// 4; [BP+2] = the octant of the result ((AL + 10h) >> 5). BX, DX kept.
pub fn place_octant(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5323)?;
    let mut c = Ctx::new(m);
    c.run(start, 7)?;
    let (bx, dx) = (c.reg(BX), c.reg(DX));
    c.push(bx);
    c.push(dx);
    let bp = c.reg(BP);
    let di = c.word_in(SS, bp);
    let (cx, d) = (c.word(di.wrapping_add(4)), c.word(di.wrapping_add(2)));
    c.set_reg(CX, cx);
    c.set_reg(DI, d);
    c.push(bp);
    c.call(entry::DIRECTION_BETWEEN, 0x5332)?;
    c.run(0x5332, 10)?;
    let bp = c.pop();
    c.set_reg(BP, bp);
    let al = c.reg8(r8::AL);
    let mut v = pure::add(B, al as u16, 0x10);
    for _ in 0..3 {
        v = pure::rol1(B, v);
    }
    let ax = c.reg(AX) & 0xff00 | v;
    let ax = pure::and(W, ax, 7);
    c.set_reg(AX, ax);
    c.m.cpu.write8(&mut c.m.hw, SS, bp.wrapping_add(2), ax as u8);
    let dx = c.pop();
    c.set_reg(DX, dx);
    let bx = c.pop();
    c.set_reg(BX, bx);
    c.ret()
}

/// [`place_octant`] called: the octant of the place at [BP] (SS) into [BP+2].
pub(super) fn octant_of_place(c: &mut Ctx, place: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(BP, place);
    c.call(entry::PLACE_OCTANT, ret)
}

/// `loc_05344`: DI = the location nearest to (DX, BX) (not of bit 80h of
/// byte 0Ah; the distance as the code measures it in BP). SI kept.
pub fn nearest_location(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5344)?;
    let mut c = Ctx::new(m);
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    // The path, purely.
    let mut n = 3;
    let mut si = 0x100u16;
    let mut bp = 0xffffu16;
    loop {
        n += 2;
        if c.word(si) == 0xffff {
            n += 2;
            break;
        }
        n += 2;
        if Location(si).flags(&mut c) & location_flag::UNDISCOVERED == 0 {
            let dxd = Location(si).x(&mut c).wrapping_sub(dx);
            n += 3 + (dxd & 0x8000 != 0) as u32;
            let dyd = Location(si).y(&mut c).wrapping_sub(bx);
            n += 3 + (dyd & 0x8000 != 0) as u32;
            let cxa = if dxd & 0x8000 != 0 { dxd.wrapping_neg() } else { dxd };
            let ax = if dyd & 0x8000 != 0 { dyd.wrapping_neg() } else { dyd };
            let mut cx = cxa >> 8;
            n += 4;
            if (cx as u8) < ax as u8 {
                cx = ax;
                n += 1;
            }
            n += 2;
            if cx < bp {
                bp = cx;
                n += 2;
            }
        }
        n += 2;
        si = si.wrapping_add(0x1c);
    }
    c.run(start, n)?;
    let s0 = c.reg(SI);
    c.push(s0);
    c.set_reg(BP, 0xffff);
    let mut si = 0x100u16;
    loop {
        c.set_reg(SI, si);
        let w = c.word(si);
        if w == 0xffff {
            break;
        }
        let f = Location(si).flags(&mut c);
        if f & location_flag::UNDISCOVERED == 0 {
            let x = Location(si).x(&mut c);
            let mut cx = pure::sub(W, x, dx);
            if cx & 0x8000 != 0 {
                cx = pure::neg(W, cx);
            }
            let y = Location(si).y(&mut c);
            let mut ax = pure::sub(W, y, bx);
            if ax & 0x8000 != 0 {
                ax = pure::neg(W, ax);
            }
            c.set_reg(AX, ax);
            cx >>= 8;
            if (cx as u8) < ax as u8 {
                cx = ax;
            }
            c.set_reg(CX, cx);
            let bp = c.reg(BP);
            if cx < bp {
                c.set_reg(BP, cx);
                c.set_reg(DI, si);
            }
        }
        si = pure::add(W, si, 0x1c);
    }
    let _ = bp;
    let s0 = c.pop();
    c.set_reg(SI, s0);
    c.ret()
}

/// `loc_051cb`: the heading byte [11C7h] for a move by (DX, BX): far
/// (|BX| over 4Dh) against its half, turned to the side (bit 7 kept, 40h);
/// for a move to a place (neither [11CBh] nor [11C8h]), `loc_05124`'s AL
/// unless CF.
pub fn heading_for_move(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x51cb)?;
    let mut c = Ctx::new(m);
    let (a, b) = (c.travel().keep_heading, c.travel().no_target);
    let bx = c.reg(BX);
    if a == 0 && b == 0 {
        c.run(start, 4 + 4)?;
        let di = c.travel().target;
        c.set_reg(DI, di);
        let dx = c.reg(DX);
        c.push(bx);
        c.push(dx);
        let already_there = story::already_there(&mut c, 0x51fe)?;
        c.run(0x51fe, if already_there { 4 } else { 5 })?;
        let dx = c.pop();
        c.set_reg(DX, dx);
        let bx = c.pop();
        c.set_reg(BX, bx);
        if !already_there {
            let al = c.reg8(r8::AL);
            c.update_travel(|t| t.heading = al);
        }
        return c.ret();
    }
    let pre = if a != 0 { 2 } else { 4 };
    let near = (bx as i16) >= -0x4d && (bx as i16) <= 0x4d;
    if near {
        c.run(start, pre + 4 + 1)?;
    } else {
        let h = c.travel().heading;
        let same = (h.wrapping_sub(0x40) ^ (bx >> 8) as u8) & 0x80 != 0;
        c.run(start, pre + if (bx as i16) < -0x4d { 2 } else { 4 } + if same { 6 } else { 10 })?;
    }
    if near {
        return c.ret();
    }
    let al = c.travel().heading;
    let ah = pure::sub(B, al as u16, 0x40);
    let ah = pure::xor(B, ah, bx >> 8);
    c.set_reg(AX, ah << 8 | al as u16);
    if ah & 0x80 != 0 {
        return c.ret();
    }
    let v = pure::and(B, al as u16, 0x80);
    let v = pure::or(B, v, 0x40);
    c.set_reg(AX, ah << 8 | v);
    c.update_travel(|t| t.heading = v as u8);
    c.ret()
}

/// `loc_0578b`: for AL (not negative), the driver's function at 3961h at
/// [`g::PLACE_BOX`] + (5Eh + 4 AL, 62h), 5 x 7. AX kept.
pub fn toggle_box_cell_highlight(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x578b)?;
    let mut c = Ctx::new(m);
    let al = c.reg8(r8::AL);
    if al & 0x80 != 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    c.run(start, 4)?;
    let ax = c.reg(AX);
    c.push(ax);
    c.call(entry::PLACE_BOX_ORIGIN, 0x5793)?;
    c.run(0x5793, 8)?;
    let x = c.reg(DX).wrapping_add(0x5e);
    let y = c.reg(BX).wrapping_add(0x62);
    c.set_reg(BX, y);
    let offset = (c.reg8(r8::AL) as u16) << 2;
    c.set_reg(AX, offset);
    let x = pure::add(W, x, offset);
    c.set_reg(DX, x);
    c.set_reg(SI, 5);
    c.set_reg(CX, 7);
    c.interp(0x57a7, 0x57ab)?;
    c.run(0x57ab, 2)?;
    let ax = c.pop();
    c.set_reg(AX, ax);
    c.ret()
}

/// `loc_058fa`: leaving bit 40h of [46EBh]: the sprite list (DBE0h, or
/// DBE2h unless the first is 4710h's) dropped and its rect redrawn, the
/// mouse rect the view. Registers kept.
pub fn drop_point_list(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x58fa)?;
    let mut c = Ctx::new(m);
    let k = c.map_view().mode;
    c.run(start, 3)?;
    if k & 0x40 == 0 {
        return c.ret();
    }
    c.call(code::SAVE_REGS, 0x5904)?;
    let first = c.word(g::SPRITE_LIST) == g::PLACE_BOX;
    c.run(0x5904, 4 + (!first) as u32 + 3)?;
    let k = c.map_view().mode;
    let k = pure::and(B, k as u16, 0xbf);
    c.update_map_view(|t| t.mode = k as u8);
    let di = if first { g::SPRITE_LIST } else { g::SPRITE_LIST + 2 };
    c.set_reg(DI, di);
    let old = c.word(di);
    c.set_word(di, 0);
    saves::redraw_rect(&mut c, old, 0x591c)?;
    c.run(0x591c, 1)?;
    c.call(entry::MOUSE_RECT_VIEW, 0x591f)?;
    c.run(0x591f, 1)?;
    c.call(code::RESTORE_REGS, 0x5922)?;
    c.run(0x5922, 1)?;
    c.ret()
}

/// From 5B6E (the stretch from `at`, `prefix` instructions before, done by
/// `ops`): a 4-wide frame around the rect at SI, colours AL, AL - 2, ...
fn frame_rect(c: &mut Ctx, at: u16, prefix: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    c.run(at, prefix + 5 + 5)?;
    ops(c);
    let si = c.reg(SI);
    let r = [c.word(si), c.word(si.wrapping_add(2)), c.word(si.wrapping_add(4)), c.word(si.wrapping_add(6))];
    c.set_reg(DX, r[0]);
    c.set_reg(BX, r[1]);
    c.set_reg(DI, r[2]);
    c.set_reg(CX, r[3]);
    c.set_reg(BP, 4);
    let mut first = true;
    loop {
        if !first {
            c.run(0x5b7c, 5)?;
        }
        first = false;
        let ax = c.reg(AX);
        c.push(ax);
        let bp = c.reg(BP);
        c.push(bp);
        let dx = c.reg(DX);
        let dx = c.dec(W, dx);
        c.set_reg(DX, dx);
        let bx = c.reg(BX);
        let bx = c.dec(W, bx);
        c.set_reg(BX, bx);
        c.call(entry::DRAW_RECT_OUTLINE, 0x5b83)?;
        let sp = c.reg(SP);
        let left = c.word_in(SS, sp).wrapping_sub(1);
        c.run(0x5b83, 7 + if left == 0 { 1 } else { 0 })?;
        let bp = c.pop();
        let ax = c.pop();
        c.set_reg(AX, ax);
        let di = c.reg(DI);
        let di = c.inc(W, di);
        c.set_reg(DI, di);
        let cx = c.reg(CX);
        let cx = c.inc(W, cx);
        c.set_reg(CX, cx);
        let al = c.sub(B, ax & 0xff, 2);
        c.set_reg(AX, ax & 0xff00 | al);
        let bp = c.dec(W, bp);
        c.set_reg(BP, bp);
        if bp == 0 {
            return c.ret();
        }
    }
}

/// `loc_05b6e`: see [`frame_rect`].
pub fn frame_rect_si(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b6e)?;
    frame_rect(&mut Ctx::new(m), start, 0, |_| {})
}

/// `loc_05b69`: the view's frame, from colour FCh.
pub fn frame_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b69)?;
    frame_rect(&mut Ctx::new(m), start, 2, |c| {
        c.set_reg(SI, VIEW);
        c.set_reg8(r8::AL, 0xfc);
    })
}

/// `loc_05bb0`: the map's caption: on the screen, the sprite list 194Ah,
/// `loc_07b1b`, phrase E2h with the number [28h] drawn (tall font, colour
/// F0h) at the list's place + (0Ah, 8); then the front buffer active.
pub fn draw_map_caption(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5bb0)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x5bb3)?;
    c.run(0x5bb3, 3)?;
    c.set_reg(SI, SPRITE_LIST_MAP);
    c.set_word(g::SPRITE_LIST, SPRITE_LIST_MAP);
    c.call(entry::FILL_AND_OUTLINE, 0x5bbd)?;
    c.run(0x5bbd, 1)?;
    c.call(entry::FONT_SELECT_TALL_FONT, 0x5bc0)?;
    c.run(0x5bc0, 2)?;
    text::string_ptr(&mut c, 0xe2, 0x5bc6)?;
    c.run(0x5bc6, 1)?;
    c.call(entry::FIND_LAST_NUMERIC_DIGIT, 0x5bc9)?;
    c.run(0x5bc9, 3)?;
    let n = c.progress().joined;
    c.set_reg8(r8::AL, n);
    c.set_reg(AX, n as u16);
    c.call(entry::STRING_REPLACE_NUMBER_ENDING_AT_ES_SI, 0x5bd1)?;
    c.run(0x5bd1, 7)?;
    let (x, y) = (c.word(SPRITE_LIST_MAP), c.word(SPRITE_LIST_MAP + 2));
    let x = pure::add(W, x, 0x0a);
    c.set_reg(DX, x);
    let y = pure::add(W, y, 8);
    c.set_reg(BX, y);
    c.set_reg(CX, 0xf0);
    c.set_reg(AX, 0xe2);
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x5be8)?;
    c.run(0x5be8, 1)?;
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `loc_05d50`: one more at [46ECh] for the location at DI shown in the
/// hotspot mode (not of bit 80h of byte 0Ah, `loc_062c9` in view). SI, DI
/// kept.
pub fn count_shown_location(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5d50)?;
    let mut c = Ctx::new(m);
    let di = c.reg(DI);
    let f = Location(di).flags(&mut c);
    let k = c.map_view().mode;
    let si = c.reg(SI);
    let n = if f & location_flag::UNDISCOVERED != 0 { 7 } else if k == 0 { 9 } else { 8 };
    c.run(start, n)?;
    c.push(si);
    c.push(di);
    if f & location_flag::UNDISCOVERED == 0 {
        if k != 0 {
            c.set_reg(SI, di);
            let out = record_off_view(&mut c, 0x5d64)?;
            c.run(0x5d64, if out { 4 } else { 5 })?;
            if !out {
                let v = c.map_view().changes;
                let v = pure::inc(B, v as u16);
                c.update_map_view(|t| t.changes = v as u8);
            }
        }
    }
    let di = c.pop();
    c.set_reg(DI, di);
    let si = c.pop();
    c.set_reg(SI, si);
    c.ret()
}

/// `loc_05e42`: AX = the map icon of the location at SI: 3Ah (7Ah zoomed)
/// plus how many of 20h, 21h, 28h, 30h its kind reaches. CL = the kind.
pub fn location_icon(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5e42)?;
    let mut c = Ctx::new(m);
    let zoom = c.map_view().mode & 0x80 != 0;
    let si = c.reg(SI);
    let kind = Location(si).kind(&mut c);
    let reached = [0x20u8, 0x21, 0x28, 0x30].iter().take_while(|&&t| kind >= t).count() as u32;
    c.run(start, 3 + zoom as u32 + 1 + 3 * reached + if reached < 4 { 3 } else { 1 })?;
    let mut ax = if zoom { 0x7a } else { 0x3a };
    c.set_reg8(r8::CL, kind);
    for (i, _) in [0x20u16, 0x21, 0x28, 0x30].into_iter().enumerate() {
        if i as u32 >= reached {
            break;
        }
        ax = pure::inc(W, ax);
    }
    c.set_reg(AX, ax);
    c.ret()
}

/// [`location_icon`] called: the map icon of the location at SI (AX) and its kind (CL).
pub(super) fn location_icon_of(c: &mut Ctx, ret: u16) -> Result<(u16, u8), Bail> {
    c.call(entry::LOCATION_ICON, ret)?;
    Ok((c.reg(AX), c.reg(CX) as u8))
}

/// `loc_05f91`: the map's marks dropped ([46F8h], [46F7h]), the front
/// buffer active, the sprite list gone with its rect (1668h) redrawn,
/// then driver function 30 unless redrawing.
pub fn drop_map_marks(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5f91)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    c.update_map_selection(|t| t.caption = 0);
    c.update_map_selection(|t| t.caption_kind = 0);
    c.set_reg(SI, 0x1668);
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x5fa2)?;
    c.run(0x5fa2, 2)?;
    c.set_word(g::SPRITE_LIST, 0);
    c.call(code::PARTICLES_UPDATE_DIRTY_RECT, 0x5fab)?;
    c.run(0x5fab, 2)?;
    c.set_reg8(r8::AL, 8);
    super::troops::gfx_call_30_unless_redrawing(c.m, 0x7b2b)
}

/// `loc_062c9`: in the hotspot mode, CF set when the screen place of the
/// record at SI (its map point, `loc_0b647`) is outside the view; CF set
/// out of it ([46EBh] = 0).
pub fn record_outside_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x62c9)?;
    let mut c = Ctx::new(m);
    let k = c.map_view().mode;
    if k < 1 {
        c.run(start, 3)?;
        c.set_flag(CF, true); // its callers read CF alone
        return c.ret();
    }
    c.run(start, 5)?;
    let si = c.reg(SI);
    let (x, y) = (c.word(si.wrapping_add(2)), c.word(si.wrapping_add(4)));
    globe::screen_point(&mut c, x, y, 0x62d9)?;
    outside_view_tail(&mut c)
}

/// [`record_outside_view`] called: whether the screen place of the record at SI is outside the view.
pub(super) fn record_off_view(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0x62c9, ret)
}

/// `loc_0627e`: CF set when the location at DI is a place to show (bit 2
/// of byte 0Ah, or a kind past `location_kind_check` with troops counted
/// by `loc_05098`). Registers kept.
pub fn location_to_show(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x627e)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(code::SAVE_REGS, 0x6281)?;
    let di = c.reg(DI);
    let f = Location(di).flags(&mut c);
    let show = if f & location_flag::HARKONNEN != 0 {
        c.run(0x6281, 3)?;
        c.test(B, f as u16, 2);
        true
    } else {
        c.run(0x6281, 3)?;
        let location_skipped = location_skipped(&mut c, 0x628a)?;
        c.run(0x628a, 2)?;
        if location_skipped {
            false
        } else {
            let (_, unstarted) = troops::troop_sides(&mut c, 0x628f)?;
            c.run(0x628f, 3)?;
            c.or(W, unstarted, unstarted);
            unstarted != 0
        }
    };
    c.call(code::RESTORE_REGS, if show { 0x6296 } else { 0x629b })?;
    c.run(if show { 0x6296 } else { 0x629b }, 2)?;
    c.ret_cf(show)
}

/// [`location_to_show`] called: whether the location at DI is a place to show.
pub(super) fn location_shown(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0x627e, ret)
}

/// `loc_06252`: AX = how the location at DI shows on the map: 1 a place to
/// show (`loc_0627e`), 2 one of a kind past `location_kind_check`; for
/// the others with bit 10h of byte 0Ah, by its type string (0 none or
/// type 3, 1 type 2, else 2).
pub fn location_map_kind(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6252)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    if location_shown(&mut c, 0x6255)? {
        c.run(0x6255, 3)?;
        c.set_reg(AX, 1);
        return c.ret();
    }
    c.run(0x6255, 2)?;
    let location_skipped = location_skipped(&mut c, 0x625a)?;
    let di = c.reg(DI);
    let f = Location(di).flags(&mut c);
    if !location_skipped {
        c.run(0x625a, 3)?;
        c.set_reg(AX, 2);
        return c.ret();
    }
    if f & location_flag::VISITED == 0 {
        c.run(0x625a, 5)?;
        c.set_reg(AX, 2);
        return c.ret();
    }
    c.run(0x625a, 5)?;
    c.set_reg(AX, 2);
    let type_string = records::location_type_string(&mut c, 0x6269)?;
    let al = type_string as u8;
    let n = if type_string == 0 { 3 } else if al == 3 { 6 } else if al != 2 { 8 } else { 9 };
    c.run(0x6269, n)?;
    if type_string == 0 {
        return c.ret();
    }
    if al == 3 {
        c.set_reg(AX, 0);
        return c.ret();
    }
    c.set_reg(AX, type_string & 0xff00 | 2);
    if al == 2 {
        c.set_reg(AX, 1);
    }
    c.ret()
}

/// [`location_map_kind`] called: how the location at DI shows on the map (AX).
pub(super) fn map_kind_of(c: &mut Ctx, ret: u16) -> Result<u16, Bail> {
    c.call(entry::LOCATION_MAP_KIND, ret)?;
    Ok(c.reg(AX))
}

/// `loc_0634d`: for (DX, BX) in the view (`loc_062d6`), `loc_0636a` and
/// `loc_0639a` from it (the map row both ways); CF clear then, set when
/// outside. BX, DX kept.
pub fn scan_row_both_ways(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x634d)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let (bx, dx) = (c.reg(BX), c.reg(DX));
    c.push(bx);
    c.push(dx);
    let out = outside_view(&mut c, 0x6352)?;
    c.run(0x6352, if out { 4 } else { 8 })?;
    let si = c.pop();
    c.set_reg(SI, si);
    let cx = c.pop();
    c.set_reg(CX, cx);
    if out {
        return c.ret();
    }
    for r in [BX, CX, DX, SI] {
        let v = c.reg(r);
        c.push(v);
    }
    c.call(entry::MAP_ROW_RIGHT, 0x635d)?;
    c.run(0x635d, 7)?;
    for r in [SI, DX, CX, BX] {
        let v = c.pop();
        c.set_reg(r, v);
    }
    let (cx, si) = (c.reg(CX), c.reg(SI));
    c.push(cx);
    c.push(si);
    c.call(entry::MAP_ROW_LEFT, 0x6366)?;
    c.run(0x6366, 4)?;
    let dx = c.pop();
    c.set_reg(DX, dx);
    let bx = c.pop();
    c.set_reg(BX, bx);
    c.set_flag(CF, false);
    c.ret()
}

/// `loc_0642e`: DX = how many of the 6 bytes from ES:SI - 1 have bits
/// 30h = 10h (the rule: [`ecology::spreading_around`]).
pub fn count_10_bytes(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x642e)?;
    let mut c = Ctx::new(m);
    let at = c.reg(SI);
    let si = at.wrapping_sub(1);
    let step = c.string_step(W);
    let es = c.sreg(ES);
    let around = {
        let m = &*c.m;
        ecology::spreading_around(|o| m.hw.peek(m.cpu.phys(es, o)), at, step)
    };
    // 3 + 7 a word + 1 a cell counted, then the `ret`.
    c.run(start, 3 + 3 * 7 + around as u32 + 1)?;
    c.set_reg(CX, 3);
    c.set_reg(SI, si);
    let mut dx = 0u16;
    for i in 0..3u16 {
        let w = c.lods(W, ES);
        let w = pure::and(W, w, 0x3030);
        c.set_reg(AX, w);
        if w >> 8 == 0x10 {
            dx = pure::inc(W, dx);
        }
        if w & 0xff == 0x10 {
            dx = pure::inc(W, dx);
        }
        c.set_reg(CX, 2 - i);
    }
    c.set_reg(DX, dx);
    c.ret()
}

/// [`count_10_bytes`] called: how many of the 6 bytes from ES:SI - 1 have bits 30h = 10h (DX).
pub(super) fn bytes_with_10(c: &mut Ctx, ret: u16) -> Result<u16, Bail> {
    c.call(entry::COUNT_10_BYTES, ret)?;
    Ok(c.reg(DX))
}

/// `loc_080ac`: BP = 2136h; bit 40h of its byte 3 (through SS) set, CX 1,
/// when [4738h] is 1 or 2, else clear and CX 0. AL = [4738h] - 1, BX =
/// 824Dh.
pub fn map_mode_flag(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x80ac)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::PICKED_COUNT);
    let on = k.wrapping_sub(1) < 2;
    c.run(start, 7 + if on { 0 } else { 2 } + 2)?;
    c.set_reg(BP, 0x2136);
    let v = c.byte_in(SS, 0x2139);
    let v = pure::and(B, v as u16, 0xbf);
    c.m.cpu.write8(&mut c.m.hw, SS, 0x2139, v as u8);
    c.set_reg(CX, 0);
    c.set_reg8(r8::AL, k);
    let al = pure::dec(B, k as u16);
    c.set_reg8(r8::AL, al as u8);
    if !on {
        let v = pure::or(B, v, 0x40);
        c.m.cpu.write8(&mut c.m.hw, SS, 0x2139, v as u8);
        let cx = pure::inc(W, 0);
        c.set_reg(CX, cx);
    }
    c.set_reg(BX, 0x824d);
    c.ret()
}

/// `loc_082b7`: in the map's hotspot mode (bit 40h of [46EBh]): marks
/// dropped (`loc_058fa`), then, registers kept, the screen redrawn to the
/// back buffer: panel 18E9h, the troops (`loc_068eb`), `loc_07be0`.
pub fn redraw_map_marks(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x82b7)?;
    let mut c = Ctx::new(m);
    let k = c.map_view().mode;
    if k & 0x40 == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    c.run(start, 3)?;
    c.call(entry::DROP_POINT_LIST, 0x82c1)?;
    c.run(0x82c1, 1)?;
    c.call(code::SAVE_REGS, 0x82c4)?;
    c.run(0x82c4, 1)?;
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x82c7)?;
    c.run(0x82c7, 2)?;
    gfx::outline_rect(&mut c, 0x18e9, 0x82cd)?;
    c.run(0x82cd, 1)?;
    c.call(entry::SHOWN_TROOP, 0x82d0)?;
    c.run(0x82d0, 1)?;
    c.call(entry::REFRESH_SELECTED_TROOP, 0x82d3)?;
    c.run(0x82d3, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x82d6)?;
    c.run(0x82d6, 1)?;
    c.call(code::RESTORE_REGS, 0x82d9)?;
    c.run(0x82d9, 1)?;
    c.ret()
}

/// `loc_07bbe`: with [46F1h] = SI, [23h] = AL, [47BAh] = 0, to the back
/// buffer: `loc_096f1` with AX 0Fh and, unless CF, `loc_09efd`; then SI
/// back, in the hotspot mode `loc_09901`, and the front buffer active.
pub fn show_message_0f(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7bbe)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let (si, al) = (c.reg(SI), c.reg8(r8::AL));
    c.update_map_selection(|t| t.shown = si);
    c.update_progress(|t| t.talk_reason = al);
    c.update_conversation(|t| t.pending = 0);
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x7bce)?;
    c.run(0x7bce, 2)?;
    c.set_reg(AX, 0x0f);
    c.call(entry::SAY_NUMBERED, 0x7bd4)?;
    let cf = c.flag(CF);
    c.run(0x7bd4, if cf { 1 } else { 2 })?;
    if !cf {
        c.call(entry::START_TEXT_VOICE, 0x7bd9)?;
    }
    let k = c.map_view().mode;
    let si = c.map_selection().shown;
    c.run(0x7bd9, 5)?;
    if k & 0x80 != 0 {
        c.set_reg(SI, si);
        c.cmp(B, k as u16, 0);
        c.call(entry::HIDE_TEXT_BOX, 0x7c60)?;
        c.run(0x7c60, 1)?;
    } else {
        c.set_reg(SI, si);
        c.set_flag(CF, false);
    }
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `loc_057b2`: unless [4725h] is already FEh (it becomes that), to the
/// back buffer: the map frame (`loc_0557b`) and, at (BX + 62h, DX + 6),
/// sprite 65h (68h with [4722h]) by `loc_0dbb2`, `loc_0d194`; front
/// buffer active. BX, DX kept.
pub fn draw_map_header(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x57b2)?;
    let mut c = Ctx::new(m);
    map_header_from(&mut c, start, 1, 0xf5fe, None)
}

/// From 57B5 with CX (its low byte the header's state), after `pre`
/// instructions of the stretch that starts at `at` (`ax`: AX they left).
fn map_header_from(c: &mut Ctx, at: u16, pre: u32, cx: u16, ax: Option<u16>) -> Result<(), Bail> {
    let cl = cx as u8;
    let old = c.byte(g::MAP_HEADER_COLOUR);
    if old == cl {
        c.run(at, pre + 5)?;
        if let Some(a) = ax {
            c.set_reg(AX, a);
        }
        c.set_reg(CX, cx);
        c.set_reg8(r8::AL, old);
        c.cmp(B, old as u16, cl as u16);
        return c.ret();
    }
    c.run(at, pre + 7)?;
    if let Some(a) = ax {
        c.set_reg(AX, a);
    }
    c.set_reg(CX, cx);
    c.set_byte(g::MAP_HEADER_COLOUR, cl);
    c.set_reg8(r8::AL, old);
    c.cmp(B, old as u16, cl as u16);
    let (bx, dx) = (c.reg(BX), c.reg(DX));
    c.push(bx);
    c.push(dx);
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x57c4)?;
    c.run(0x57c4, 1)?;
    c.call(entry::PLACE_BOX_ORIGIN, 0x57c7)?;
    let k = c.byte(g::PLACE_VIEW_STRENGTH);
    c.run(0x57c7, 6 + (k != 0) as u32)?;
    let bx = c.reg(BX);
    let bx = c.add(W, bx, 0x62);
    c.set_reg(BX, bx);
    let dx = c.reg(DX);
    let dx = c.add(W, dx, 6);
    c.set_reg(DX, dx);
    c.set_reg(AX, if k != 0 { 0x68 } else { 0x65 });
    c.cmp(B, k as u16, 0);
    c.call(entry::CALL_RESTORE_CURSOR, 0x57dd)?;
    c.run(0x57dd, 1)?;
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x57e0)?;
    c.run(0x57e0, 3)?;
    let dx = c.pop();
    c.set_reg(DX, dx);
    let bx = c.pop();
    c.set_reg(BX, bx);
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `loc_05a1a`: the map screen opened: [28E7h] = 1, `loc_018ba`,
/// `loc_05b5d`, the transition C108h (BP 5A56h, AL 34h, DX FFFFh), unless
/// [46F3h] `loc_05bb0`; then the head animates up.
pub fn open_map_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5a1a)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_byte(g::TALK_MODE, 1);
    c.call(entry::LEAVE_PLACE, 0x5a22)?;
    c.run(0x5a22, 1)?;
    c.call(entry::SET_MARK_AT_MAP_POSITION, 0x5a25)?;
    c.run(0x5a25, 4)?;
    c.set_reg(DX, 0xffff);
    screen::transition_drawn(&mut c, entry::ENTER_MAP_VIEW, 0x34, 0x5a30)?;
    let k = c.map_selection().map_screen;
    c.run(0x5a30, 3)?;
    if k == 0 {
        c.call(entry::DRAW_MAP_CAPTION, 0x5a3a)?;
        c.run(0x5a3a, 1)?;
    }
    super::ui::ui_head_animate_up(c.m, 0x17e6)
}

/// `loc_056ed`: with BL set, at (([4712h] + 62h, AX + 82h) by
/// `loc_0c2fd`) DX + 6: the text `loc_0d04e`, ":" and the digit BL by the
/// character writer [2518h]; DX then 12h on. CX kept.
pub fn draw_map_label(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x56ed)?;
    let mut c = Ctx::new(m);
    let bx = c.reg(BX);
    if bx & 0xff == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    c.run(start, 9)?;
    let (cx, dx) = (c.reg(CX), c.reg(DX));
    c.push(cx);
    c.push(dx);
    c.push(bx);
    let x = c.word(g::PLACE_BOX_TOP).wrapping_add(0x62);
    c.set_reg(BX, x);
    let y = c.reg(AX).wrapping_add(0x82);
    c.set_reg(AX, y);
    c.call(entry::DRAW_SPRITE, 0x5701)?;
    c.run(0x5701, 2)?;
    let dx = c.reg(DX);
    // `loc_0d04e` hands these flags on to the character writer.
    let dx = c.add(W, dx, 6);
    c.set_reg(DX, dx);
    c.call(entry::FONT_SET_DRAW_POSITION, 0x5707)?;
    c.run(0x5707, 2)?;
    c.set_reg8(r8::AL, 0x3a);
    let t = c.word(g::FONT_DRAW);
    c.call(t, 0x570d)?;
    c.run(0x570d, 3)?;
    let ax = c.pop();
    let al = c.add(B, ax & 0xff, 0x30); // the character writer sees these flags
    c.set_reg(AX, ax & 0xff00 | al);
    let t = c.word(g::FONT_DRAW);
    c.call(t, 0x5714)?;
    c.run(0x5714, 4)?;
    let dx = c.pop();
    let cx = c.pop();
    c.set_reg(CX, cx);
    c.set_reg(DX, dx.wrapping_add(0x12));
    c.ret()
}

/// `loc_063c7`: sprite 78h (79h for AH 10h) by `draw_sprite_centred` at
/// (BX + DI & 3, DX + (BP + DI) / 4 & 3). Registers kept.
pub fn draw_map_dot(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x63c7)?;
    let mut c = Ctx::new(m);
    let ah = c.reg8(r8::AH);
    let eq = ah == 0x10;
    c.run(start, 17 + eq as u32)?;
    let (bx, dx, si, di, bp) = (c.reg(BX), c.reg(DX), c.reg(SI), c.reg(DI), c.reg(BP));
    let es = c.sreg(ES);
    for v in [bx, dx, si, di, bp, es] {
        c.push(v);
    }
    let mut ax = 0x78;
    if eq {
        ax = pure::inc(W, ax);
    }
    c.set_reg(AX, ax);
    let p = pure::add(W, bp, di);
    let d = pure::and(W, di, 3);
    let p = pure::shr1(W, p, 2);
    let p = pure::and(W, p, 3);
    c.set_reg(BP, p);
    c.set_reg(DI, d);
    let b = pure::add(W, bx, d);
    c.set_reg(BX, b);
    let y = pure::add(W, dx, p);
    c.set_reg(DX, y);
    c.call(entry::DRAW_SPRITE_CENTRED, 0x63e9)?;
    c.run(0x63e9, 7)?;
    let v = c.pop();
    c.set_sreg(ES, v);
    for r in [BP, DI, SI, DX, BX] {
        let v = c.pop();
        c.set_reg(r, v);
    }
    c.ret()
}

/// `loc_07dd9`: the two rects at 1936h and 1940h (through SS; [0DBE2h] =
/// 1940h) placed from the panel rect 18E9h.
pub fn place_panel_rects(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7dd9)?;
    let mut c = Ctx::new(m);
    let (x0, y0, x1, y1) = (c.word(g::PLACE_PANEL), c.word(g::PLACE_PANEL_Y0), c.word(g::PLACE_PANEL_X1), c.word(g::PLACE_PANEL_Y1));
    let mut b = y1.wrapping_add(1);
    let wrap = b >= 0x70;
    c.run(start, 20 + wrap as u32 + 4)?;
    c.set_reg(SI, 0x18e9);
    c.set_reg(DI, 0x1936);
    c.set_reg(BP, 0x1940);
    c.set_word(g::SPRITE_LIST_2, 0x1940);
    let a = x0.wrapping_add(0x30);
    c.set_word_in(SS, 0x1940, a);
    c.set_word(g::SKILLS_BOX, a.wrapping_add(0x4d));
    c.set_word(g::SKILLS_BOX_X1, x1);
    c.set_word_in(SS, 0x1944, x1);
    c.set_word(g::SKILLS_BOX_Y0, y0.wrapping_add(0x2b));
    c.set_word(g::SKILLS_BOX_Y1, y1);
    if wrap {
        b = b.wrapping_sub(0x6d);
    }
    c.set_word_in(SS, 0x1942, b);
    let ax = pure::add(W, b, 0x28);
    c.set_reg(AX, ax);
    c.set_word_in(SS, 0x1946, ax);
    c.ret()
}

/// `loc_08256`: the troops redrawn (`loc_068eb`); for the map list SI
/// 8E0h, the location DI (a sietch, below 20h, or with bit 8 of byte 0Ah)
/// added to the 3 picks at 4718h (the oldest dropped by `loc_080c8` when
/// full), with `loc_0542f`, `loc_080ac`, `loc_0d33a`; after the third a
/// pause of 32h, CF clear. CF set for one not taken (or more to pick).
pub fn pick_map_location(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8256)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let troop = troops::shown_troop_record(&mut c, 0x8259)?;
    let (list, location) = (troop.0, c.reg(DI));
    if list != 0x8e0 {
        c.run(0x8259, 4)?;
        c.set_flag(CF, false); // `clc`
        return c.ret();
    }
    let kind = Location(location).kind(&mut c);
    let flags = Location(location).flags(&mut c);
    if kind >= 0x20 && flags & location_flag::RAIDED == 0 {
        // Not one to pick.
        c.run(0x8259, 9)?;
        c.set_reg8(r8::AL, kind);
        c.set_flag(CF, true); // `stc`
        return c.ret();
    }
    // Added to the picks (the oldest dropped when there are 3).
    let full = c.byte(g::PICKED_COUNT) >= 3;
    c.run(0x8259, 7 + if kind >= 0x20 { 2 } else { 0 } + full as u32)?;
    c.set_reg8(r8::AL, kind);
    if full {
        c.call(entry::CLEAR_PICKED_LOCATIONS, 0x8276)?;
    }
    c.run(0x8276, 6)?;
    let picked = c.byte(g::PICKED_COUNT);
    c.set_byte(g::PICKED_COUNT, picked.wrapping_add(1));
    let slot = (picked as u16) << 1;
    c.set_reg(BX, slot);
    c.set_word(slot.wrapping_add(0x4718), location);
    c.call(entry::REOPEN_PLACE_VIEW, 0x8289)?;
    c.run(0x8289, 1)?;
    c.call(entry::MAP_MODE_FLAG, 0x828c)?;
    c.run(0x828c, 1)?;
    c.call(entry::INSTALL_UI_LIST, 0x828f)?;
    if c.byte(g::PICKED_COUNT) < 3 {
        c.run(0x828f, 4)?;
        c.set_flag(CF, true); // `stc`: more to pick
        return c.ret();
    }
    c.run(0x828f, 4)?;
    files::wait_ticks_with_tasks(&mut c, 0x32, 0x829e)?;
    c.run(0x829e, 2)?;
    c.set_flag(CF, false); // `clc`
    c.ret()
}

/// [`pick_map_location`] called: whether the third location was picked (else one not taken, or more to pick).
pub(super) fn picks_done(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    Ok(!c.call_cf(0x8256, ret)?)
}


/// `loc_09bb1`: `loc_09bee`; with no [4540h] the rect D834h from 1BF0h
/// (`loc_05b99`, its first word then 80h), else `loc_09c2d` (done when
/// [0D834h] is 13Fh); the rect's bottom at most 98h, then `loc_0c446`,
/// `loc_09d16`. SI kept.
pub fn dialogue_frame_rect(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9bb1)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SETUP_NON_LIP_SYNC_DATA_STRUCTURE, 0x9bb4)?;
    let si = c.reg(SI);
    let w = c.word(g::HEAD_SPRITES_DRAWN);
    c.run(0x9bb4, if w == 0 { 6 } else { 4 })?;
    if w == 0 {
        c.push(si);
        video::copy_rect_to(&mut c, 0x1bf0, 0xd834, 0x9bc5)?;
        c.run(0x9bc5, 2)?;
        let s = c.reg(SI);
        c.set_word(s, 0x80);
    } else {
        c.push(si);
        c.call(entry::DIFF_RECTS, 0x9bcf)?;
        let x = c.word(g::DIRTY_RECT);
        if x == 0x13f {
            c.run(0x9bcf, 4)?;
            let s = c.pop();
            c.set_reg(SI, s);
            return c.ret();
        }
        c.run(0x9bcf, 2)?;
    }
    let b = c.word(g::DIRTY_RECT_BOTTOM);
    c.run(0x9bd7, 4 + (b >= 0x98) as u32)?;
    c.set_reg(SI, 0xd834);
    if b >= 0x98 {
        c.set_word(g::DIRTY_RECT_BOTTOM, 0x98);
    }
    c.call(entry::COPY_RECT_FB2_TO_FB1_AT_SI, 0x9be9)?;
    c.run(0x9be9, 1)?;
    c.call(entry::DRAW_TALKING_HEAD, 0x9bec)?;
    c.run(0x9bec, 2)?;
    let s = c.pop();
    c.set_reg(SI, s);
    c.ret()
}

/// `loc_064ef`: the handler CS:[64EDh] called for (DI, SI, the span DX -
/// DI + 1), then for (DI, the span, SI) in BX. Registers kept.
pub fn span_handler_twice(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x64ef)?;
    let mut c = Ctx::new(m);
    c.run(start, 15)?;
    let regs = [AX, BX, CX, DX, SI, DI, BP];
    for r in regs {
        let v = c.reg(r);
        c.push(v);
    }
    let (dx, di, si) = (c.reg(DX), c.reg(DI), c.reg(SI));
    let cx = c.inc(W, dx.wrapping_sub(di)); // the handler sees these flags
    c.set_reg(CX, cx);
    c.set_reg(DX, di);
    c.push(si);
    c.push(cx);
    c.push(di);
    let t = c.code_word(0x64ed);
    c.call(t, 0x6505)?;
    c.run(0x6505, 4)?;
    let dx = c.pop();
    c.set_reg(DX, dx);
    let cx = c.pop();
    c.set_reg(CX, cx);
    let bx = c.pop();
    c.set_reg(BX, bx);
    let t = c.code_word(0x64ed);
    c.call(t, 0x650d)?;
    c.run(0x650d, 8)?;
    for r in regs.into_iter().rev() {
        let v = c.pop();
        c.set_reg(r, v);
    }
    c.ret()
}

/// `loc_055c0`: [`unmark_map_cells`] for the region byte 10h of each
/// location record from 100h (1Ch each, to an FFh) whose byte 0 is BL;
/// for BL 7 also for region 42h.
pub fn unmark_regions_of(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x55c0)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let bl = c.reg8(r8::BL);
    let mut si = 0x100u16;
    c.set_reg(SI, si);
    loop {
        let b = c.byte(si);
        c.run(0x55c3, if b == bl { 4 } else { 2 })?;
        if b == bl {
            let al = Location(si).region(&mut c);
            c.set_reg8(r8::AL, al);
            c.call(entry::UNMARK_MAP_CELLS, 0x55cd)?;
            si = c.reg(SI);
        }
        let s = si.wrapping_add(0x1c);
        let nb = c.byte(s);
        c.run(0x55cd, 3)?;
        let s = pure::add(W, si, 0x1c);
        c.set_reg(SI, s);
        si = s;
        if nb == 0xff {
            break;
        }
    }
    let bl = c.reg8(r8::BL);
    if bl == 7 {
        c.run(0x55d5, 3)?;
        c.set_reg8(r8::AL, 0x42);
        return unmark_cells(&mut c);
    }
    c.run(0x55d5, 4)?;
    c.set_reg8(r8::AL, 0x42);
    c.ret()
}

/// `loc_055dd`: every map cell of the region AL (bytes of the table
/// ES:DI = [0DBB0h], C5F9h of them) whose byte at DS = [0DD00h] has bits
/// 30h set loses bit 10h. DS kept.
pub fn unmark_map_cells(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x55dd)?;
    let mut c = Ctx::new(m);
    unmark_cells(&mut c)
}

fn unmark_cells(c: &mut Ctx) -> Result<(), Bail> {
    let al = c.reg8(r8::AL);
    if al == 0 {
        c.run(0x55dd, 5)?;
        let ds = c.sreg(DS);
        c.push(ds);
        c.or(B, 0, 0);
        let ds = c.pop();
        c.set_sreg(DS, ds);
        return c.ret();
    }
    c.run(0x55dd, 7)?;
    let ds = c.sreg(DS);
    c.push(ds);
    c.or(B, al as u16, al as u16);
    let (di, es, nds) = (c.word(g::SPRITE_SHEET), c.word(g::SPRITE_SHEET + 2), c.word(g::MAP_GFX_SEGMENT));
    c.set_reg(DI, di);
    c.set_sreg(ES, es);
    c.set_sreg(DS, nds);
    c.set_reg(CX, 0xc5f9);
    loop {
        c.m.cpu.string_op(&mut c.m.hw, 0xae, None, 0xf2); // repne scasb
        if !c.flag(pc::cpu::ZF) {
            c.run(0x55ef, 3)?;
            break;
        }
        let p = c.reg(DI).wrapping_sub(1);
        let b = c.byte(p);
        let hit = b & 0x30 == 0x30;
        let cx = c.reg(CX);
        let more = cx != 0;
        c.run(0x55ef, 5 + hit as u32 + 2 + if more { 1 } else { 2 })?;
        let ah = c.and(B, b as u16, 0x30);
        c.set_reg8(r8::AH, ah as u8);
        c.cmp(B, ah, 0x30);
        if hit {
            let v = c.and(B, b as u16, 0xef);
            c.set_byte(p, v as u8);
        }
        let cx1 = c.inc(W, cx);
        c.set_reg(CX, cx1.wrapping_sub(1));
        if !more {
            break;
        }
    }
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.ret()
}

/// `loc_04b5f`: the view rect from (DX, BX) and its size ([487Ah],
/// [487Ch]), each corner clamped (signed) to the bounds at 1470h:
/// [4860h], [4862h] the start, [4864h], [4866h] the end.
pub fn clamp_view_rect(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4b5f)?;
    let mut c = Ctx::new(m);
    let (dx, bx) = (c.reg(DX), c.reg(BX));
    let b = [c.word(g::GAME_AREA_RECT), c.word(g::GAME_AREA_RECT_Y0), c.word(g::GAME_AREA_RECT_X1), c.word(g::GAME_AREA_RECT_Y1)];
    let (w, h) = (c.word(g::SCROLL_WIDTH), c.word(g::SCROLL_HEIGHT));
    let clamp = |v: u16, lo: u16, hi: u16, n: &mut u32| -> u16 {
        let mut v = v;
        *n += 2;
        if (v as i16) < lo as i16 {
            v = lo;
            *n += 1;
        }
        *n += 2;
        if (v as i16) > hi as i16 {
            v = hi;
            *n += 1;
        }
        v
    };
    let mut n = 3;
    let x0 = clamp(dx, b[0], b[2], &mut n);
    n += 1;
    let x1 = clamp(dx.wrapping_add(w), b[0], b[2], &mut n);
    n += 1 + 2;
    let y0 = clamp(bx, b[1], b[3], &mut n);
    n += 1;
    let y1 = clamp(bx.wrapping_add(h), b[1], b[3], &mut n);
    n += 1 + 1;
    c.run(start, n)?;
    c.set_reg(SI, 0x1470);
    let replay = |_: &mut Ctx, v: u16, lo: u16, hi: u16| -> u16 {
        let v = if (v as i16) < lo as i16 { lo } else { v };
        if (v as i16) > hi as i16 { hi } else { v }
    };
    let ax = pure::add(W, dx, w);
    let v = replay(&mut c, dx, b[0], b[2]);
    c.set_reg(DX, v);
    c.set_word(g::SCROLL_VIEW, x0);
    let v = replay(&mut c, ax, b[0], b[2]);
    c.set_word(g::SCROLL_VIEW_RIGHT, x1);
    let ax = pure::add(W, bx, h);
    let v2 = replay(&mut c, bx, b[1], b[3]);
    c.set_reg(BX, v2);
    c.set_word(g::SCROLL_VIEW_TOP, y0);
    let v3 = replay(&mut c, ax, b[1], b[3]);
    c.set_reg(AX, v3);
    c.set_word(g::SCROLL_VIEW_BOTTOM, y1);
    let _ = v;
    c.ret()
}

/// `loc_0600e`: the location DI's caption on the back buffer ([46F8h] =
/// DI after `loc_05ee4`): its type and name (`draw_string_location_type`,
/// `draw_location_name`, tall font) by the frame at 1668h, and for a kind
/// other than 2 (`location_map_kind`) `loc_060ac`, with `loc_0605c` first
/// for kind 0 when [0Ah] has bit 20h; front buffer active.
pub fn draw_location_caption(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x600e)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x6011)?;
    c.run(0x6011, 2)?;
    let di = c.reg(DI);
    c.push(di);
    c.call(entry::MARKER_CAPTION, 0x6015)?;
    c.run(0x6015, 3)?;
    let di = c.pop();
    c.set_reg(DI, di);
    c.update_map_selection(|t| t.caption = di);
    c.call(entry::FONT_SELECT_TALL_FONT, 0x601d)?;
    c.run(0x601d, 7)?;
    let ch = c.byte(g::CAPTION_FRAME_FILL);
    c.set_reg(CX, (ch as u16) << 8 | 0x9a);
    let dx = c.word(g::CAPTION_FRAME);
    let bx = c.word(g::CAPTION_FRAME_Y0);
    let dx = pure::add(W, dx, 0x0c);
    c.set_reg(DX, dx);
    let bx = pure::add(W, bx, 4);
    c.set_reg(BX, bx);
    c.call(entry::DRAW_STRING_LOCATION_TYPE, 0x6034)?;
    c.run(0x6034, 4)?;
    c.set_reg8(r8::CL, 0x96);
    let dx = c.reg(DX);
    let dx = pure::sub(W, dx, 8);
    c.set_reg(DX, dx);
    let bx = c.reg(BX);
    let bx = pure::add(W, bx, 9);
    c.set_reg(BX, bx);
    c.call(entry::DRAW_LOCATION_NAME, 0x603f)?;
    c.run(0x603f, 1)?;
    let map_kind = map_kind_of(&mut c, 0x6042)?;
    if (map_kind as u8) == 2 {
        c.run(0x6042, 3)?;
        return super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c);
    }
    let f = c.progress().event_flags;
    let pre = f & 0x20 != 0 && (map_kind as u8) == 0;
    let n = 2 + 2 + if f & 0x20 != 0 { 2 } else { 0 } + if pre { 2 } else { 0 } + if pre { 0 } else { 1 };
    c.run(0x6042, n)?;
    if pre {
        let ax = c.reg(AX);
        c.push(ax);
        c.call(entry::CAPTION_WATER_LINE, 0x6055)?;
        c.run(0x6055, 2)?;
        let ax = c.pop();
        c.set_reg(AX, ax);
    }
    c.call(entry::LOCATION_PANEL_LINE, 0x6059)?;
    c.run(0x6059, 1)?;
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `loc_07d0c`: the equipment panel on the back buffer: the rects 1936h and
/// 1940h (`loc_07b1b`), `loc_07e1e`, the bars' x ranges 4C60h saved to 4C7Ch, the
/// bars (`loc_07e3d` from 46FEh), the label 6Fh (`loc_0d194`),
/// `fade_panel` (registers kept); front buffer active.
pub fn draw_equipment_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7d0c)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x7d0f)?;
    c.run(0x7d0f, 2)?;
    gfx::fill_and_outline_rect(&mut c, 0x1936, 0x7d15)?;
    c.run(0x7d15, 2)?;
    gfx::fill_and_outline_rect(&mut c, 0x1940, 0x7d1b)?;
    c.run(0x7d1b, 1)?;
    c.call(entry::DRAW_PLACE_EQUIPMENT_BARS, 0x7d1e)?;
    c.run(0x7d1e, 6 + 0x0e + 9)?; // the `rep` iterations too
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(SI, 0x4c60);
    c.set_reg(DI, 0x4c7c);
    c.set_reg(CX, 0x0e);
    c.rep_counted(0xa5);
    let bx = c.word(g::EQUIPMENT_BARS_BOX_Y0);
    let bx = pure::add(W, bx, 4);
    c.set_reg(BX, bx);
    let dx = c.word(g::EQUIPMENT_BARS_BOX);
    let dx = pure::add(W, dx, 0x50);
    c.set_reg(DX, dx);
    c.set_reg(SI, g::LOCATION_SPARE_EQUIPMENT);
    let bp = c.word(g::EQUIPMENT_BARS_BOX_Y1);
    c.set_reg(BP, bp);
    let cx = c.word(g::EQUIPMENT_BARS_BOX_COLOURS);
    c.set_reg(CX, cx);
    c.set_word(g::TEXT_COLOUR, cx);
    c.call(entry::EQUIPMENT_BARS, 0x7d4b)?;
    c.run(0x7d4b, 5)?;
    let cx = c.word(g::EQUIPMENT_BARS_BOX_COLOURS);
    c.set_reg(CX, cx);
    let dx = c.word(g::EQUIPMENT_BARS_BOX);
    let dx = pure::add(W, dx, 8);
    c.set_reg(DX, dx);
    c.set_reg(AX, 0x6f);
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x7d5c)?;
    c.run(0x7d5c, 1)?;
    c.call(entry::SAVE_REGS, 0x7d5f)?;
    c.run(0x7d5f, 1)?;
    c.call(entry::FADE_PANEL, 0x7d62)?;
    c.run(0x7d62, 1)?;
    c.call(entry::RESTORE_REGS, 0x7d65)?;
    c.run(0x7d65, 1)?;
    super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c)
}

/// `loc_04c45`: the sprite list AX - 2 of the table at [486Ch]: each
/// entry (sprite, x, y; to a 0) drawn by the driver's blit (far
/// [38CDh]) at (x + [486Eh], y + [4870h]) from the sprite table
/// [0DBB0h] to the screen [0DBDAh], clipped by 4860h.
pub fn draw_sprite_list(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4c45)?;
    let mut c = Ctx::new(m);
    let offset = c.reg(AX).wrapping_sub(2).wrapping_shl(1);
    let base = c.word_in(SS, 0x486c);
    let list = base.wrapping_add(c.word_in(DS, offset.wrapping_add(base)));
    c.run(start, 5)?;
    c.set_reg(AX, offset);
    c.set_reg(BP, offset);
    c.set_reg(SI, list);
    loop {
        let si = c.reg(SI);
        let al = c.byte(si);
        if al == 0 {
            c.run(0x4c54, 4)?;
            c.lods(B, DS);
            return c.ret();
        }
        c.run(0x4c54, 23)?;
        c.lods(B, DS);
        c.set_reg(AX, al as u16);
        let x = c.lods(B, DS);
        let y = c.lods(B, DS);
        let x = x.wrapping_add(c.word_in(SS, 0x486e));
        c.set_reg(DX, x);
        let y = y.wrapping_add(c.word_in(SS, 0x4870));
        c.set_reg(BX, y);
        let si = c.reg(SI);
        c.push(si);
        let es = c.word_in(SS, super::globals::FRAMEBUFFER_ACTIVE);
        c.set_sreg(ES, es);
        let table = c.word_in(SS, super::globals::SPRITE_SHEET);
        let slot = (al as u16).wrapping_sub(1) << 1;
        let header = table.wrapping_add(c.word_in(DS, slot.wrapping_add(table)));
        c.set_reg(SI, header);
        let w = c.lods(W, DS);
        c.set_reg(DI, w);
        let h = c.lods(W, DS);
        let h = h & 0xff;
        c.set_reg(AX, h);
        c.set_reg(CX, h);
        c.set_reg(BP, 0x4860);
        c.interp(0x4c89, 0x4c8e)?;
        c.run(0x4c8e, 2)?;
        let s = c.pop();
        c.set_reg(SI, s);
    }
}

/// `loc_05584`: the pending region marks [115Ah] taken (cleared): for
/// each of its 12 bits from the bottom (region 13 - CX), unless one of
/// that region's locations from 100h passes `location_kind_check`,
/// `unmark_regions_of` (BL the region). Registers and DS, ES kept.
pub fn unmark_pending_regions(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5584)?;
    let mut c = Ctx::new(m);
    let pend = c.word(g::REGIONS_TO_UNMARK);
    if pend == 0 {
        c.run(start, 5)?;
        c.set_reg(AX, 0);
        return c.ret();
    }
    c.run(start, 5)?;
    if super::world::checking() {
        super::world::regions_unmarked(c.m);
    }
    c.set_word(g::REGIONS_TO_UNMARK, 0);
    c.set_reg(AX, pend);
    c.call(entry::SAVE_REGS, 0x5591)?;
    c.run(0x5591, 3)?;
    let (ds, es) = (c.sreg(DS), c.sreg(ES));
    c.push(ds);
    c.push(es);
    c.set_reg8(r8::CL, 0x0c);
    loop {
        let ax = c.reg(AX);
        let bit = ax & 1 != 0;
        c.run(0x5595, 2)?;
        let ax = pure::shr1(W, ax, 1);
        c.set_reg(AX, ax);
        if bit {
            c.run(0x5599, 5)?;
            c.push(ax);
            let cx = c.reg(CX);
            c.push(cx);
            let bl = pure::sub(B, 0x0d, cx & 0xff);
            c.set_reg8(r8::BL, bl as u8);
            let mut di = 0x100u16;
            c.set_reg(DI, di);
            let mut found = false;
            loop {
                let b = c.byte(di);
                c.run(0x55a2, if b == bl as u8 { 3 } else { 2 })?;
                if b == bl as u8 {
                    let location_skipped = location_skipped(&mut c, 0x55a9)?;
                    c.run(0x55a9, 1)?;
                    if !location_skipped {
                        found = true;
                        break;
                    }
                    di = c.reg(DI);
                }
                let nd = di.wrapping_add(0x1c);
                let nb = c.byte(nd);
                c.run(0x55ab, 3)?;
                let d = pure::add(W, di, 0x1c);
                c.set_reg(DI, d);
                di = d;
                if nb == 0xff {
                    break;
                }
            }
            if !found {
                c.run(0x55b3, 1)?;
                c.call(entry::UNMARK_REGIONS_OF, 0x55b6)?;
            }
            c.run(0x55b6, 2)?;
            let cx = c.pop();
            c.set_reg(CX, cx);
            let ax = c.pop();
            c.set_reg(AX, ax);
        }
        let cx = c.reg(CX).wrapping_sub(1);
        c.run(0x55b8, if cx != 0 { 1 } else { 4 })?;
        c.set_reg(CX, cx);
        if cx == 0 {
            break;
        }
    }
    let es = c.pop();
    c.set_sreg(ES, es);
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.call(entry::RESTORE_REGS, 0x55bf)?;
    c.run(0x55bf, 1)?;
    c.ret()
}

/// `loc_04a5a`: `loc_0c137`, then on the back buffer (`loc_0c085`; the
/// front pointer [0DBDAh] kept) the ring of map points at CS:[149Ah]
/// (E40Ch..E85Ch, 4 bytes each): each with a mark (AH 0) inside the view
/// (`loc_062d6`) and the map frame (CCh..139h, 4..39h, after -1) gets
/// sprite 2Fh (`loc_0c22f`).
pub fn draw_map_points(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4a5a)?;
    let mut c = Ctx::new(m);
    draw_map_points_at(&mut c)
}

fn draw_map_points_at(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x4a5a, 1)?;
    c.call(entry::LOAD_ICONES_SPRITES, 0x4a5d)?;
    c.run(0x4a5d, 2)?;
    let fb = c.screen_buffers().active;
    c.push(fb);
    c.call(entry::SET_BACKBUFFER_AS_FRAME_BUFFER, 0x4a64)?;
    c.run(0x4a64, 1)?;
    let head = c.word(g::MAP_POINTS_NEXT);
    c.set_reg(SI, head);
    loop {
        let si = c.reg(SI);
        let step = c.string_step(W);
        let w1 = c.code_word(si.wrapping_add(step));
        let mark = (w1 >> 8) as u8 == 0 || (w1 >> 8) as u8 >= 0x81;
        let _ = mark;
        let neg = ((w1 >> 8) as u8).wrapping_sub(1) & 0x80 != 0;
        c.run(0x4a68, 6 + if neg { 2 } else { 0 })?;
        let dx = c.lods(W, CS);
        c.set_reg(DX, dx);
        let bx = c.lods(W, CS);
        c.set_reg(BX, bx);
        let ah = c.dec(B, bx >> 8);
        c.set_reg(AX, ah << 8 | bx & 0xff);
        if neg {
            let si = c.reg(SI);
            c.push(si);
            if outside_view(c, 0x4a78)? {
                c.run(0x4a78, 2)?;
            } else {
                let (bx, dx) = (c.reg(BX), c.reg(DX));
                let (x, y) = (dx.wrapping_sub(1), bx.wrapping_sub(1));
                let (x, y) = (x as i16, y as i16);
                let n = if x < 0xcc {
                    4
                } else if y < 4 {
                    6
                } else if x >= 0x13a {
                    8
                } else if y >= 0x3a {
                    10
                } else {
                    0
                };
                c.run(0x4a78, if n != 0 { 1 + n + 1 } else { 1 + 10 + 2 })?;
                let y = c.dec(W, bx);
                c.set_reg(BX, y);
                let x = c.dec(W, dx);
                c.set_reg(DX, x);
                c.cmp(W, x, 0xcc);
                if n == 0 || n > 4 {
                    c.cmp(W, y, 4);
                    if n == 0 || n > 6 {
                        c.cmp(W, x, 0x13a);
                        if n == 0 || n > 8 {
                            c.cmp(W, y, 0x3a);
                        }
                    }
                }
                if n == 0 {
                    c.set_reg(AX, 0x2f);
                    c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x4a98)?;
                    c.run(0x4a98, 1)?;
                }
            }
            let s = c.pop();
            c.set_reg(SI, s);
        }
        let si = c.reg(SI);
        let wrap = si >= 0xe85c;
        let si2 = if wrap { 0xe40c } else { si };
        let more = si2 != head;
        c.run(0x4a99, 2 + wrap as u32 + 2 + if more { 0 } else { 2 })?;
        c.cmp(W, si, 0xe85c);
        c.set_reg(SI, si2);
        c.cmp(W, si2, head);
        if !more {
            break;
        }
    }
    let fb = c.pop();
    c.update_screen_buffers(|t| t.active = fb);
    c.ret()
}

/// `loc_049d4`: `loc_04988`, then [`draw_map_points`].
pub fn open_zoomed_map_with_points(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x49d4)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::OPEN_ZOOMED_MAP, 0x49d7)?;
    c.run(0x49d7, 2)?;
    draw_map_points_at(&mut c)
}

/// `sub_599f`: with [4723h] set (taken, cleared): the point 4710h
/// (`place_box_origin`); at (DX, BX) = [11C1h], [11C3h] still,
/// [`toggle_drag_frame`], else [0DBE0h] 0 and [`redraw_and_reclip_mouse`].
pub fn map_point_moved(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x599f)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::CURSOR_PLAIN);
    if k == 0 {
        c.run(start, 5)?;
        c.set_reg8(r8::AL, 0);
        return c.ret();
    }
    c.run(start, 5)?;
    c.set_byte(g::CURSOR_PLAIN, 0);
    c.set_reg8(r8::AL, k);
    let (dx, bx) = place_box_point(&mut c, 0x59ac)?;
    let (x, y) = (c.travel().kept[0], c.travel().kept[1]);
    if dx == x && bx == y {
        c.run(0x59ac, 4)?;
        return toggle_drag_frame(c.m, 0x5982);
    }
    c.run(0x59ac, if dx != x { 4 } else { 6 })?;
    c.set_word(g::SPRITE_LIST, 0);
    redraw_and_reclip_mouse(c.m, 0x5b10)
}

/// `loc_060f8`: AL = the balance of the troops of the location DI
/// (`each_troop` with `loc_06155` summing into BX, DX, CX, [0D81Ch]):
/// each side's ratio ·256, their difference over the larger, /2 + 80h.
/// Bails before a division that would fault.
pub fn location_balance(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x60f8)?;
    let mut c = Ctx::new(m);
    c.run(start, 6)?;
    c.set_reg(BX, 0);
    c.set_reg(CX, 0);
    c.set_reg(DX, 0);
    c.set_word(g::SPAN_CENTRE_X, 0);
    troops::run_for_each_troop(&mut c, entry::ADD_TROOP_TO_BALANCE, 0x6108)?;
    let (bx, cx, dx) = (c.reg(BX), c.reg(CX), c.reg(DX));
    let e = c.word(g::SPAN_CENTRE_X);
    let s1 = bx.wrapping_add(dx);
    let q1 = if s1 != 0 { ((dx as u32) << 8) / s1 as u32 } else { 0 };
    let s2 = cx.wrapping_add(e);
    let q2 = if s2 != 0 { ((e as u32) << 8) / s2 as u32 } else { 0 };
    if q1 > 0xffff {
        c.m.cpu.ip = 0x6108;
        return Err(Bail);
    }
    let q1 = q1 as u16;
    if q2 > 0xffff {
        c.m.cpu.ip = 0x6108;
        return Err(Bail);
    }
    let q2 = q2 as u16;
    let si = if q1 >= q2 { q1 } else { q2 };
    let diff = q1.wrapping_sub(q2);
    if si != 0 {
        let num = (diff as i16 as i32) * 256 + if diff & 0x8000 != 0 { 255 } else { 0 };
        let q = num / si as i16 as i32;
        if si as i16 == 0 || !(-32768..=32767).contains(&q) {
            c.m.cpu.ip = 0x6108;
            return Err(Bail);
        }
    }
    let n = 3 + 3 * (s1 != 0) as u32 + 5 + 3 * (s2 != 0) as u32 + 4 + (q1 < q2) as u32 + 4 + 4 * (si != 0) as u32 + 3;
    c.run(0x6108, n)?;
    c.set_reg(AX, 0);
    let b = pure::add(W, bx, dx);
    c.set_reg(BX, b);
    if s1 != 0 {
        c.set_reg(AX, (dx & 0xff) << 8);
        c.set_reg(DX, dx >> 8);
        c.m.cpu.mul_div(&mut c.m.hw, W, 6, s1 as u32);
    }
    let ax = c.reg(AX);
    c.set_reg(BX, ax);
    c.set_reg(AX, 0);
    c.set_reg(DX, e);
    let s = pure::add(W, cx, e);
    c.set_reg(CX, s);
    if s2 != 0 {
        c.set_reg(AX, (e & 0xff) << 8);
        c.set_reg(DX, e >> 8);
        c.m.cpu.mul_div(&mut c.m.hw, W, 6, s2 as u32);
    }
    let ax = c.reg(AX);
    c.set_reg(CX, ax);
    c.set_reg(SI, q1);
    c.set_reg(SI, si);
    c.set_reg(AX, q1);
    let d = pure::sub(W, q1, q2);
    c.set_reg(AX, d);
    if si != 0 {
        let dxs = if d & 0x8000 != 0 { 0xffff } else { 0 };
        let a = d.swap_bytes();
        let (a, dl) = ((a & 0xff00) | (dxs & 0xff), a as u8);
        c.set_reg(AX, a);
        c.set_reg(DX, (dxs & 0xff00) | dl as u16);
        c.m.cpu.mul_div(&mut c.m.hw, W, 7, si as u32);
    }
    let ax = c.reg(AX);
    let ax = c.m.cpu.shift(7, W, ax as u32, 1) as u16;
    let al = pure::add(B, ax & 0xff, 0x80);
    c.set_reg(AX, ax & 0xff00 | al);
    c.ret()
}

/// `loc_0605c`: the location DI's water line of the caption: the label
/// 6Ch, "water:" (colour 90h) at ([1668h] + 4, BX + 0Ah), then for a
/// location with a wind-trap (bit 20h of byte 0Ah) its water (byte 1Bh,
/// `draw_number_al` with the phrase 75h) and `loc_0617a` (BP [166Ch]),
/// else the phrase 6Dh, "No wind-trap". BX moves down 7.
pub fn caption_water_line(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x605c)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::FONT_SELECT_SMALL_FONT, 0x605f)?;
    c.run(0x605f, 6)?;
    c.set_reg8(r8::CL, 0x90);
    let bx = c.reg(BX);
    let bx = pure::add(W, bx, 0x0a);
    c.set_reg(BX, bx);
    let x = c.word(g::CAPTION_FRAME);
    let dx = pure::add(W, x, 4);
    c.set_reg(DX, dx);
    c.set_reg(AX, 0x6c);
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x6071)?;
    let di = c.reg(DI);
    let al = Location(di).water(&mut c);
    let f = Location(di).flags(&mut c);
    c.run(0x6071, 5)?;
    c.set_reg8(r8::AL, al);
    c.set_reg(SI, 0x75);
    c.set_reg(BP, 0x6d);
    if f & location_flag::WIND_TRAP == 0 {
        c.run(0x609d, 5)?;
        c.set_reg(AX, 0x6d);
        let bx = c.reg(BX);
        let bx = pure::add(W, bx, 7);
        c.set_reg(BX, bx);
        let x = c.word(g::CAPTION_FRAME);
        let dx = pure::add(W, x, 0x0a);
        c.set_reg(DX, dx);
        return super::text::font_draw_string_with_color_at_pos(c.m, 0xd194);
    }
    c.run(0x6080, 4)?;
    let (cx, ax) = (c.reg(CX), c.reg(AX));
    c.push(cx);
    c.push(ax);
    c.push(0x75);
    c.call(entry::DRAW_NUMBER_AL, 0x6086)?;
    c.run(0x6086, 8)?;
    let a = c.pop();
    c.set_reg(AX, a);
    let x = c.pop();
    c.set_reg(CX, x);
    let bx = c.reg(BX);
    let bx = pure::add(W, bx, 7);
    c.set_reg(BX, bx);
    let x = c.word(g::CAPTION_FRAME);
    let dx = pure::add(W, x, 4);
    c.set_reg(DX, dx);
    let bp = c.word(g::CAPTION_FRAME_X1);
    c.set_reg(BP, bp);
    c.push(bx);
    c.call(entry::SPRITE_ROW, 0x609a)?;
    c.run(0x609a, 3)?;
    let b = c.pop();
    c.set_reg(BX, b);
    let x = c.pop();
    c.set_reg(CX, x);
    c.ret()
}

/// `loc_04bdf`: the scrolling scene: resource [485Eh] opened, the 8.8
/// positions [4878h]/[4876h] stepped by [4874h]/[4872h] into [4870h]/
/// [486Eh], the view clamped there (`clamp_view_rect`), then the
/// script at [486Ah] (in the segment [0DBB2h]; restarted from [4868h] at
/// an FFh) up to its 0: each entry ([`draw_sprite_list`], 1 takes the
/// next byte as AL, AH 1); [486Ah] after the 0.
pub fn draw_scroll_scene(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4bdf)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let r = c.word(g::SCROLL_SCENE_RESOURCE);
    resources::open_resource(&mut c, r, 0x4be5)?;
    c.run(0x4be5, 17)?;
    for (pos, step, out) in [(0x4878u16, 0x4874u16, 0x4870u16), (0x4876, 0x4872, 0x486e)] {
        let a = c.word(pos);
        let s = c.word(step);
        let a = pure::add(W, a & 0xff, s);
        c.set_word(pos, a);
        let v = (a >> 8) as u8 as i8 as i16 as u16;
        c.set_reg(AX, v);
        let o = c.word(out);
        let o = pure::add(W, o, v);
        c.set_word(out, o);
    }
    let dx = c.word(g::SCROLL_X);
    let bx = c.word(g::SCROLL_Y);
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    c.call(entry::CLAMP_VIEW_RECT, 0x4c16)?;
    let si = c.word(g::SCROLL_SCRIPT);
    let seg = c.word_in(SS, 0xdbb2);
    let b = c.byte_at_seg(seg, si);
    c.run(0x4c16, if b == 0xff { 5 } else { 4 })?;
    c.set_reg(SI, si);
    c.set_sreg(DS, seg);
    if b == 0xff {
        let s = c.word_in(SS, 0x4868);
        c.set_reg(SI, s);
    }
    loop {
        let p = c.reg(SI);
        let al = c.byte(p);
        if al == 0 {
            c.run(0x4c29, 8)?;
            c.lods(B, DS);
            c.set_reg8(r8::AH, 0);
            let ss = c.sreg(SS);
            c.push(ss);
            let v = c.pop();
            c.set_sreg(DS, v);
            let si = c.reg(SI);
            c.set_word(g::SCROLL_SCRIPT, si);
            return c.ret();
        }
        c.run(0x4c29, 8 + if al == 1 { 2 } else { 0 })?;
        c.lods(B, DS);
        c.set_reg8(r8::AH, 0);
        if al == 1 {
            c.set_reg8(r8::AH, 1);
            c.lods(B, DS);
        }
        let si = c.reg(SI);
        c.push(si);
        c.call(0x4c45, 0x4c3b)?;
        c.run(0x4c3b, 2)?;
        let s = c.pop();
        c.set_reg(SI, s);
    }
}

/// `loc_05adf`: the map screen left: `loc_07b36`, its state cleared
/// ([46EBh], [46F3h], [3CBEh], [0A5C0h], [0DBE0h], [0DBE2h], [1954h]),
/// [2786h] = C827h, the frame task 6B34h removed.
pub fn leave_map_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5adf)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::REDRAW_MAP_AND_PANEL, 0x5ae2)?;
    c.run(0x5ae2, 11)?;
    c.set_reg(AX, 0);
    c.update_map_view(|t| t.mode = 0);
    c.update_map_selection(|t| t.map_screen = 0);
    for p in [0x3cbeu16, 0xa5c0, 0xdbe0, 0xdbe2, 0x1954] {
        c.set_word(p, 0);
    }
    c.set_word(g::DRAW_ORDER_PICKER, 0xc827);
    c.set_reg(SI, 0x6b34);
    super::tasks::remove_frame_task(c.m, 0xda5f)
}

/// `loc_04aeb`: resource 39h opened, the front buffer active, the CS
/// script run (`run_cs_script`), `cursor_over_panel`, then [`update_game_area_on_screen`].
pub fn scene_39(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4aeb)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    resources::open_resource(&mut c, 0x39, 0x4af1)?;
    c.run(0x4af1, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x4af4)?;
    c.run(0x4af4, 1)?;
    c.call(entry::RUN_CS_SCRIPT, 0x4af7)?;
    c.run(0x4af7, 1)?;
    c.call(entry::CURSOR_OVER_PANEL, 0x4afa)?;
    c.run(0x4afa, 1)?;
    super::draw::update_game_area_on_screen(c.m, 0xc4dd)
}

/// `loc_0644e`: the circle of radius byte 0Bh of the location DI around
/// its map point, colour 20h ([`draw_location_circle`]'s drawing).
pub fn location_circle(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x644e, "location circle", |w, r| { let _ = &r; super::native_troops::circle(w, r.di, w.byte(r.di + 0x0b) as u16, 0x20) }, location_circle_frame)
}

fn location_circle_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x644e)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.set_byte(g::CIRCLE_COLOUR, 0x20);
    let di = c.reg(DI);
    let r = Location(di).radius(&mut c);
    c.set_reg(CX, r as u16);
    circle_at(&mut c, 0x6458)
}

/// `loc_06447`: the circle of radius CX around the map point of the
/// location DI in colour 30h ([4739h]): its spans (`loc_064ef` with the
/// handler 646Fh) by the midpoint walk at `loc_064b2`, from (word 2,
/// word 4) in [0D81Ch], [0D818h].
pub fn draw_location_circle(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6447)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_byte(g::CIRCLE_COLOUR, 0x30);
    circle_at(&mut c, 0x6458)
}

/// [`draw_location_circle`] called: the circle of radius CX around the location DI.
pub(super) fn draw_circle_of(c: &mut Ctx, radius: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(CX, radius);
    c.call(entry::DRAW_LOCATION_CIRCLE, ret)
}

fn circle_at(c: &mut Ctx, at: u16) -> Result<(), Bail> {
    let di = c.reg(DI);
    let (x, y) = (c.word(di.wrapping_add(2)), c.word(di.wrapping_add(4)));
    let mut r = [c.reg(AX), 0, c.reg(CX), 0, 0, 0, 0];
    let mut label = 0x64b2u16;
    let mut pre = 6;
    let mut first = true;
    loop {
        let Ok((n, end, out, fl)) = circle_sim(label, r) else {
            c.m.cpu.ip = if first { at } else { label };
            return Err(Bail);
        };
        c.run(if first { at } else { label }, pre + n)?;
        if first {
            c.set_word_in(CS, 0x64ed, 0x646f);
            c.set_word(g::SPAN_CENTRE_X, x);
            c.set_word(g::SPAN_ROW, y);
            first = false;
        }
        pre = 0;
        let [ax, bx, cx, dx, si, di, bp] = out;
        for (reg, v) in [(AX, ax), (BX, bx), (CX, cx), (DX, dx), (SI, si), (DI, di), (BP, bp)] {
            c.set_reg(reg, v);
        }
        circle_flags(c, fl);
        match end {
            Some(back) => {
                c.call(entry::SPAN_HANDLER_TWICE, back)?;
                r = [c.reg(AX), c.reg(BX), c.reg(CX), c.reg(DX), c.reg(SI), c.reg(DI), c.reg(BP)];
                label = back;
            }
            None => return c.ret(),
        }
    }
}

/// The flags a stretch of the midpoint walk ends with: its last `add` or
/// `sub` (which set CF), then the last `inc`/`dec` after it (which set the
/// other flags and keep CF). Every stretch passes a `sub ax, bp` before it
/// can end.
#[derive(Clone, Copy, Default)]
pub(super) struct CircleFlags {
    /// (`add`?, a, b) of the last `add`/`sub`.
    arith: Option<(bool, u16, u16)>,
    /// (`inc`?, a) of an `inc`/`dec` after it.
    step: Option<(bool, u16)>,
}

impl CircleFlags {
    fn arith(&mut self, add: bool, a: u16, b: u16) {
        *self = CircleFlags { arith: Some((add, a, b)), step: None };
    }
    fn step(&mut self, inc: bool, a: u16) {
        self.step = Some((inc, a));
    }
}

/// Sets the flags a stretch of the walk ended with (see [`CircleFlags`]).
fn circle_flags(c: &mut Ctx, f: CircleFlags) {
    if let Some((add, a, b)) = f.arith {
        if add {
            c.add(W, a, b);
        } else {
            c.sub(W, a, b);
        }
    }
    if let Some((inc, a)) = f.step {
        if inc {
            c.inc(W, a);
        } else {
            c.dec(W, a);
        }
    }
}

/// One stretch of the midpoint walk at `loc_064b2` from `label`: its
/// instruction count, the return address of the `loc_064ef` call that
/// ends it (or none for the `ret`), the registers (AX, BX, CX, DX, SI,
/// DI, BP) and the flags it ends with.
#[allow(clippy::type_complexity)]
pub(super) fn circle_sim(label: u16, r: [u16; 7]) -> Result<(u32, Option<u16>, [u16; 7], CircleFlags), Bail> {
    let [mut ax, mut bx, mut cx, mut dx, mut si, mut di, mut bp] = r;
    let mut n = 0u32;
    let mut fl = CircleFlags::default();
    let mut l = label;
    loop {
        if n > 1_000_000 {
            return Err(Bail);
        }
        match l {
            0x64b2 => {
                bx = 0u16.wrapping_sub(cx);
                dx = 0;
                di = 0;
                si = cx.wrapping_sub(1);
                ax = cx;
                bp = 0;
                n += 9;
                l = 0x64c6;
            }
            0x64c3 => {
                bp = bp.wrapping_add(1);
                dx = dx.wrapping_add(1);
                fl.step(false, di);
                di = di.wrapping_sub(1);
                n += 3;
                l = 0x64c6;
            }
            0x64c6 => {
                fl.arith(false, ax, bp);
                ax = ax.wrapping_sub(bp);
                n += 2;
                if ax & 0x8000 == 0 {
                    l = 0x64c3;
                } else {
                    n += 1;
                    return Ok((n, Some(0x64cd), [ax, bx, cx, dx, si, di, bp], fl));
                }
            }
            0x64cd => {
                bx = bx.wrapping_add(1);
                si = si.wrapping_sub(1);
                fl.arith(true, ax, cx);
                ax = ax.wrapping_add(cx);
                n += 4;
                if ax & 0x8000 != 0 {
                    l = 0x64d5;
                } else {
                    n += 1;
                    cx = cx.wrapping_sub(1);
                    l = if cx != 0 { 0x64c3 } else { 0x64d5 };
                }
            }
            0x64d5 => {
                bp = bp.wrapping_add(1);
                fl.step(false, cx);
                cx = cx.wrapping_sub(1);
                n += 3;
                l = 0x64de;
            }
            0x64d9 => {
                dx = dx.wrapping_add(1);
                di = di.wrapping_sub(1);
                fl.arith(false, ax, bp);
                ax = ax.wrapping_sub(bp);
                fl.step(true, bp);
                bp = bp.wrapping_add(1);
                n += 4;
                l = 0x64de;
            }
            0x64de => {
                n += 1;
                return Ok((n, Some(0x64e1), [ax, bx, cx, dx, si, di, bp], fl));
            }
            0x64e1 => {
                bx = bx.wrapping_add(1);
                si = si.wrapping_sub(1);
                fl.arith(true, ax, cx);
                let (v, carry) = ax.overflowing_add(cx);
                ax = v;
                n += 4;
                if carry {
                    l = 0x64e9;
                } else {
                    n += 1;
                    cx = cx.wrapping_sub(1);
                    l = if cx != 0 { 0x64de } else { 0x64e9 };
                }
            }
            0x64e9 => {
                fl.step(false, cx);
                cx = cx.wrapping_sub(1);
                n += 2;
                if cx & 0x8000 == 0 {
                    l = 0x64d9;
                } else {
                    n += 1;
                    return Ok((n, None, [ax, bx, cx, dx, si, di, bp], fl));
                }
            }
            _ => return Err(Bail),
        }
    }
}

/// `loc_05d44`: in a map mode of [11C9h], [4728h] gets bit 1; then
/// [`count_shown_location`].
pub fn note_shown_location(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5d44)?;
    let mut c = Ctx::new(m);
    note_shown_at(&mut c)
}

fn note_shown_at(c: &mut Ctx) -> Result<(), Bail> {
    let k = c.travel().screen_kind;
    c.run(0x5d44, if k & 3 != 0 { 3 } else { 2 })?;
    c.test(B, k as u16, 3);
    if k & 3 != 0 {
        let v = c.flight().marker;
        let v = c.or(B, v as u16, 1);
        c.update_flight(|t| t.marker = v as u8);
    }
    count_shown_location(c.m, 0x5d50)
}

/// `loc_074b6`: the location DI loses bit 2 of byte 0Ah; at the current
/// location [46D9h] = 6. Else a sietch (byte 8 below 28h) becomes
/// abandoned (byte 8 to 28h + its low 3 bits, [27h] down, the records at
/// FD8h at its place set to 3), `loc_07506` for its troops, the circle
/// of radius 5 around it, bits 9 of byte 0Ah cleared, and
/// [`note_shown_location`].
pub fn abandon_location(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x74b6, "abandon", |w, r| { let _ = &r; super::native_raids::abandon(w, r.di) }, abandon_location_frame)
}

fn abandon_location_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x74b6)?;
    let mut c = Ctx::new(m);
    let di = c.reg(DI);
    let here = c.word(g::PLACE);
    if di == here {
        c.run(start, 5)?;
        let v = Location(di).flags(&mut c);
        let v = pure::and(B, v as u16, 0xfd);
        Location(di).set_flags(&mut c, v as u8);
        c.set_byte(g::GAME_ENDING, 6);
        return c.ret();
    }
    let al = Location(di).kind(&mut c);
    c.run(start, if al >= 0x28 { 6 + 2 } else { 12 })?;
    if al >= 0x28 {
        let v = Location(di).flags(&mut c);
        let v = pure::and(B, v as u16, 0xfd);
        Location(di).set_flags(&mut c, v as u8);
        c.set_reg8(r8::AL, al);
    } else {
        let v = Location(di).flags(&mut c);
        let v = pure::and(B, v as u16, 0xfd);
        Location(di).set_flags(&mut c, v as u8);
        let a = pure::and(B, al as u16, 7);
        let a = pure::add(B, a, 0x28);
        c.set_reg8(r8::AL, a as u8);
        Location(di).set_kind(&mut c, a as u8);
        let v = c.progress().sietches_held;
        let v = pure::dec(B, v as u16);
        c.update_progress(|t| t.sietches_held = v as u8);
        let si = c.reg(SI);
        c.push(si);
        c.call(entry::LOCATION_COORDS, 0x74d6)?;
        let (bx, dx) = (c.reg(BX), c.reg(DX));
        let mut n = 3;
        for i in 0..9u16 {
            let w = c.word(0xfd8 + 0x10 * i + 2);
            n += 2 + (w == bx) as u32 + 2;
        }
        c.run(0x74d6, n + 1 + 2)?;
        let dx = dx & 0xff00 | 3;
        c.set_reg(DX, dx);
        let mut si = 0xfd8u16;
        for i in 0..9u16 {
            let w = c.word(si.wrapping_add(2));
            if w == bx {
                c.set_word(si, dx);
            }
            si = pure::add(W, si, 0x10);
            c.set_reg(CX, 8 - i);
        }
        let s = c.pop();
        c.set_reg(SI, s);
        troops::run_for_each_troop(&mut c, entry::FLAG_HARKONNEN_OR_START_TROOP, 0x74f1)?;
        c.run(0x74f1, 3)?;
        let di = c.reg(DI);
        c.push(di);
        draw_circle_of(&mut c, 5, 0x74f8)?;
        return abandon_tail(&mut c);
    }
    troops::run_for_each_troop(&mut c, entry::FLAG_HARKONNEN_OR_START_TROOP, 0x74f1)?;
    c.run(0x74f1, 3)?;
    let di = c.reg(DI);
    c.push(di);
    draw_circle_of(&mut c, 5, 0x74f8)?;
    abandon_tail(&mut c)
}

fn abandon_tail(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x74f8, 3)?;
    let di = c.pop();
    c.set_reg(DI, di);
    let v = Location(di).flags(c);
    let v = c.and(B, v as u16, 0xf6);
    Location(di).set_flags(c, v as u8);
    note_shown_at(c)
}

/// `loc_0617a`: CL (low byte of CX; none for 0) copies of the sprite AX
/// in a row from (DX, BX) to BP: spaced its width + 2, or squeezed to
/// fit (at least 2 apart, then half as many); BX then below it (its
/// height + 1, `get_subresource_ax_pointer_to_dssi`).
pub fn sprite_row(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x617a)?;
    let mut c = Ctx::new(m);
    let cx = c.reg(CX) & 0xff;
    if cx == 0 {
        c.run(start, 3)?;
        c.set_reg(CX, 0);
        return c.ret();
    }
    c.run(start, 7)?;
    c.set_reg(CX, cx);
    let (bx, di, ax, dx) = (c.reg(BX), c.reg(DI), c.reg(AX), c.reg(DX));
    for v in [bx, di, ax, dx] {
        c.push(v);
    }
    let sub_ = video::subresource(&mut c, 0x6187)?;
    let (bp0, dx1, si) = (c.reg(BP), c.reg(DX), sub_);
    let span = bp0.wrapping_sub(dx1);
    let w = (c.word_in(ES, si) & 0xfff).wrapping_add(2);
    let q = span / cx;
    let (bp, cnt, n) = if q >= w {
        (w, cx, 10)
    } else {
        let d = span.wrapping_sub(w);
        let q2 = d / cx;
        if q2 >= 2 {
            (q2, cx, 17)
        } else {
            (2, d >> 1, 20)
        }
    };
    if cnt == 0 {
        c.m.cpu.ip = 0x6187;
        return Err(Bail);
    }
    c.run(0x6187, n + 2 + 6)?;
    let di1 = pure::sub(W, bp0, dx1);
    c.set_reg(DI, di1);
    let b = c.word_in(ES, si);
    let b = pure::and(W, b, 0xfff);
    let b = pure::add(W, b, 2);
    c.set_reg(BP, b);
    c.set_reg(AX, di1);
    c.set_reg(DX, 0);
    c.m.cpu.mul_div(&mut c.m.hw, W, 6, cx as u32);
    if n > 10 {
        let d = pure::sub(W, di1, b);
        c.set_reg(DI, d);
        c.set_reg(AX, d);
        c.set_reg(DX, 0);
        c.m.cpu.mul_div(&mut c.m.hw, W, 6, cx as u32);
        let a = c.reg(AX);
        c.set_reg(BP, a);
        if n > 17 {
            c.set_reg(BP, 2);
            c.set_reg(CX, d);
            let h = pure::shr1(W, d, 1);
            c.set_reg(CX, h);
        }
    }
    let d = c.pop();
    c.set_reg(DX, d);
    let a = c.pop();
    c.set_reg(AX, a);
    let _ = (bp, ax, dx);
    let mut first = true;
    loop {
        if !first {
            c.run(0x61b7, 6)?;
        }
        first = false;
        for r in [AX, BX, CX, DX, BP] {
            let v = c.reg(r);
            c.push(v);
        }
        c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x61bf)?;
        let cx = c.word_in(SS, c.reg(SP).wrapping_add(4)).wrapping_sub(1);
        c.run(0x61bf, 7 + if cx == 0 { 3 } else { 0 })?;
        for r in [BP, DX, CX, BX, AX] {
            let v = c.pop();
            c.set_reg(r, v);
        }
        let (dx, bp) = (c.reg(DX), c.reg(BP));
        let dx = pure::add(W, dx, bp);
        c.set_reg(DX, dx);
        c.set_reg(CX, cx);
        if cx == 0 {
            break;
        }
    }
    let d = c.pop();
    c.set_reg(DI, d);
    let b = c.pop();
    c.set_reg(BX, b);
    let ax = c.reg(AX);
    let _ = ax;
    c.call(entry::GET_SUBRESOURCE_POINTER, 0x61cd)?;
    c.run(0x61cd, 3)?;
    let si = c.reg(SI);
    let h = c.byte_in(ES, si.wrapping_add(2));
    let bx = c.reg(BX);
    let bl = pure::add(B, bx & 0xff, h as u16);
    let bx = pure::inc(W, bx & 0xff00 | bl);
    c.set_reg(BX, bx);
    c.ret()
}

/// `loc_05746`: the map header by the cursor (DX, BX): outside the rect
/// 4710h its normal state ([`draw_map_header`]); near its bottom (from
/// [4716h] - 0Ah) the state F5h; else the normal state and, out of
/// [4722h], the region under the cursor (the driver's far [3965h] on
/// the screen [0DBD8h]; 50h..5Fh, else FFh) into [4724h], its two names
/// redrawn (`loc_0578b`) when it changed.
pub fn map_header_by_cursor(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5746)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(DI, 0x4710);
    if !cursor::inside_rect(&mut c, 0x574c)? {
        c.run(0x574c, 1)?;
        return draw_map_header(c.m, 0x57b2);
    }
    let bx = c.reg(BX);
    let lim = c.word(g::PLACE_BOX_BOTTOM).wrapping_sub(0x0a);
    if bx >= lim {
        return map_header_from(&mut c, 0x574c, 7, 0xfef5, Some(lim));
    }
    c.run(0x574c, 6)?;
    c.set_reg(AX, lim);
    c.call(entry::DRAW_MAP_HEADER, 0x575b)?;
    let k = c.byte(g::PLACE_VIEW_STRENGTH);
    if k != 0 {
        c.run(0x575b, 3)?;
        return c.ret();
    }
    c.run(0x575b, 3)?;
    c.cmp(B, 0, 0); // through the driver's far call (reads none); not shown unread after
    let es = c.screen_buffers().screen;
    c.set_sreg(ES, es);
    c.interp(0x5766, 0x576a)?;
    let al = c.reg8(r8::AL);
    let v = al.wrapping_sub(0x50);
    let r = if v < 0x10 { v } else { 0xff };
    let old = c.byte(g::MAP_HEADER_REGION);
    c.run(0x576a, 3 + (v >= 0x10) as u32 + 4 + if old == r { 1 } else { 1 })?;
    c.set_reg(AX, (r as u16) << 8 | old as u16);
    c.set_byte(g::MAP_HEADER_REGION, r);
    if old == r {
        return c.ret();
    }
    c.call(entry::CALL_RESTORE_CURSOR, 0x577f)?;
    c.run(0x577f, 1)?;
    c.call(entry::TOGGLE_BOX_CELL_HIGHLIGHT, 0x5782)?;
    c.run(0x5782, 2)?;
    let ax = c.reg(AX);
    c.set_reg(AX, ax & 0xff00 | ax >> 8);
    c.call(entry::TOGGLE_BOX_CELL_HIGHLIGHT, 0x5787)?;
    c.run(0x5787, 1)?;
    c.call(entry::DRAW_MOUSE, 0x578a)?;
    c.run(0x578a, 1)?;
    c.ret()
}

/// `loc_04e12`: the scene for the map place: [4733h] 0, the cell
/// (`get_map_position`, `loc_0b532`) picks the next video (`next_flight_video`);
/// [196Ah] = 0, or for a cell with bit 40h near a record
/// (`loc_0409a`, not at [6] 80h) within 4 across: the offsets
/// [1968h], [1964h], [1960h], the sprite from 196Dh by the SAL index
/// (19 and up shifted by the place's kind, at most 17h) in [196Ah], and
/// `loc_04ded` for it (SI, DI swapped meanwhile).
pub fn place_scene(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4e12)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_word(g::PLACE_TROOP_COUNT, 0);
    c.call(entry::GET_MAP_POSITION, 0x4e1b)?;
    c.run(0x4e1b, 1)?;
    c.call(entry::MAP_BYTE_AT, 0x4e1e)?;
    c.run(0x4e1e, 2)?;
    let ax = c.reg(AX);
    c.push(ax);
    c.call(entry::NEXT_FLIGHT_VIDEO, 0x4e22)?;
    let al = c.word_in(SS, c.reg(SP)) as u8;
    let near = al & 0x40 != 0;
    c.run(0x4e22, 4 + near as u32)?;
    c.set_word(g::SITE_SPRITE, 0);
    let a = c.pop();
    c.set_reg(AX, a);
    if near {
        let location_found = records::location_found(&mut c, 0x4e30)?;
        let six = c.player().y as u8;
        let (si, dx) = (c.reg(SI), c.reg(DX));
        let d = c.word(si.wrapping_add(2)).wrapping_sub(dx).wrapping_add(4);
        let go = location_found && six != 0x80 && d < 8;
        if !go {
            let n = if !location_found { 1 } else if six == 0x80 { 3 } else { 8 };
            c.run(0x4e30, n)?;
            if location_found {
                if six != 0x80 {
                    let w = c.word(si.wrapping_add(2));
                    let a = pure::sub(W, w, dx);
                    let a = pure::add(W, a, 4);
                    c.set_reg(AX, a);
                }
            }
        } else {
            c.run(0x4e30, 15)?;
            let w = c.word(si.wrapping_add(2));
            let a = pure::sub(W, w, dx);
            let a = pure::add(W, a, 4);
            c.set_word(g::SITE_OFFSET, a);
            let a = pure::inc(W, a);
            c.set_word(g::SITE_LAYER_2_OFFSET, a);
            let a = pure::sub(W, a, 2);
            c.set_word(g::SITE_LAYERS, a);
            let (ax, kind) = records::sal_index(&mut c, 0, 0x4e58)?;
            let s = c.byte(g::SITE_SPRITE_BY_SAL.wrapping_add(ax & 0xff));
            let big = s >= 0x13;
            let k = (kind.wrapping_sub(0x28)) & 0xfb;
            let v = s.wrapping_add(k);
            let cap = big && v >= 0x17;
            c.run(0x4e58, 4 + if big { 5 + cap as u32 } else { 0 } + 3)?;
            c.set_reg(BX, 0x196d);
            let mut al = s;
            if big {
                let x = pure::sub(B, kind as u16, 0x28);
                let x = pure::and(B, x, 0xfb);
                c.set_reg8(r8::CL, x as u8);
                let v = pure::add(B, s as u16, x);
                al = if cap { 0x17 } else { v as u8 };
            }
            let ax = ax & 0xff00 | al as u16;
            c.set_reg(AX, ax);
            c.set_word(g::SITE_SPRITE, ax);
            let (si, di) = (c.reg(SI), c.reg(DI));
            c.set_reg(SI, di);
            c.set_reg(DI, si);
            c.call(entry::NOTE_PLACE_TROOPS, 0x4e76)?;
            c.run(0x4e76, 1)?;
            let (si, di) = (c.reg(SI), c.reg(DI));
            c.set_reg(SI, di);
            c.set_reg(DI, si);
        }
    }
    let v = c.word(g::SITE_SPRITE);
    if v == 0 {
        c.run(0x4e78, 4)?;
        c.set_reg(AX, 0);
        return c.ret();
    }
    let k = c.byte(g::LOCATION_SPARE_EQUIPMENT_1);
    c.run(0x4e78, 7 + if k == 0 { 1 } else { 2 })?;
    c.set_reg(AX, v);
    let w = c.word(g::PLACE_TROOP_COUNT);
    c.set_reg(CX, w & 0xff00 | k as u16);
    c.set_reg(CX, k as u16);
    c.ret()
}

/// `loc_05e6d`: DI = the nearest (|dx| + |dy| from (DX, BX)) of the
/// map's shown locations (the list at A5C0h, 6 bytes each: location,
/// x, y with the map mode in the high byte) whose byte 8 is below AL and
/// whose mode is [46EBh]; AX its distance (FFFFh, DI 0 for none). BX,
/// DX, SI kept; the four locals stay below the stack.
pub fn nearest_shown_location(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5e6d)?;
    let mut c = Ctx::new(m);
    let (al, dx0, bx0, si0) = (c.reg8(r8::AL), c.reg(DX), c.reg(BX), c.reg(SI));
    let mode = c.map_view().mode;
    let mut best = 0xffffu16;
    let mut best_di = 0u16;
    let mut n = 8;
    let mut p = 0xa5bau16;
    loop {
        p = p.wrapping_add(6);
        let di = c.word(p);
        n += 4;
        if di == 0 {
            break;
        }
        n += 2;
        if c.byte(di.wrapping_add(8)) >= al {
            continue;
        }
        let bx = c.word(p.wrapping_add(4));
        n += 3;
        if (bx >> 8) as u8 != mode {
            continue;
        }
        let d1 = c.word(p.wrapping_add(2)).wrapping_sub(dx0);
        n += 4 + (d1 & 0x8000 != 0) as u32;
        let d1 = if d1 & 0x8000 != 0 { d1.wrapping_neg() } else { d1 };
        let d2 = (bx & 0xff).wrapping_sub(bx0);
        n += 2 + (d2 & 0x8000 != 0) as u32;
        let d2 = if d2 & 0x8000 != 0 { d2.wrapping_neg() } else { d2 };
        let d = d1.wrapping_add(d2);
        n += 3;
        if d < best {
            best = d;
            best_di = di;
            n += 3;
        }
    }
    n += 7;
    c.run(start, n)?;
    c.push(si0);
    let bp = c.reg(SP);
    c.set_reg(BP, bp);
    let low = bp.wrapping_sub(8);
    for (off, v) in [(8u16, best), (6, dx0), (4, bx0), (2, best_di)] {
        c.set_word_in(SS, bp.wrapping_sub(off), v);
    }
    c.set_reg(SI, p);
    c.set_reg(DI, best_di);
    c.set_reg(AX, best);
    c.set_reg(DX, dx0);
    c.set_reg(BX, bx0);
    let sp = pure::add(W, low, 8);
    c.set_reg(SP, sp);
    let s = c.pop();
    c.set_reg(SI, s);
    c.ret()
}

/// [`nearest_shown_location`] called: the nearest shown location (DI, 0 for none) and its distance (AX, FFFFh for none).
pub(super) fn nearest_shown(c: &mut Ctx, kind_limit: u8, ret: u16) -> Result<(u16, u16), Bail> {
    c.set_reg8(r8::AL, kind_limit);
    c.call(entry::NEAREST_SHOWN_LOCATION, ret)?;
    Ok((c.reg(DI), c.reg(AX)))
}

/// `loc_05605`: the map header's area (the rect 4710h less its frame:
/// +6, +62h, -6, -2, built on the stack) filled with colour F5h by the
/// driver (far [38DDh]) on the screen [0DBDAh]; [4724h] = FFh,
/// `loc_0d075`; then [`place_box_origin`].
pub fn clear_map_header(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5605)?;
    let mut c = Ctx::new(m);
    c.run(start, 20)?;
    let sp = c.reg(SP).wrapping_sub(8);
    c.set_reg(SP, sp);
    c.set_reg(SI, 0x4710);
    c.set_reg(DI, sp);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    for (add, v) in [(true, 6u16), (true, 0x62), (false, 6)] {
        let a = c.lods(W, DS);
        c.set_reg(AX, if add { a.wrapping_add(v) } else { a.wrapping_sub(v) });
        c.stos(W);
    }
    let a = c.lods(W, DS);
    let a = pure::sub(W, a, 2);
    c.set_reg(AX, a);
    c.stos(W);
    let di = c.reg(DI);
    c.set_reg(SI, di.wrapping_sub(8));
    c.set_reg8(r8::AL, 0xf5);
    let es = c.screen_buffers().active;
    c.set_sreg(ES, es);
    c.interp(0x562c, 0x5630)?;
    c.run(0x5630, 2)?;
    c.set_byte(g::MAP_HEADER_REGION, 0xff);
    c.call(entry::FONT_SELECT_SMALL_FONT, 0x5638)?;
    c.run(0x5638, 2)?;
    let sp = c.reg(SP).wrapping_add(8);
    c.set_reg(SP, sp);
    place_box_origin(c.m, 0x557b)
}

/// `loc_07bb9`: `loc_031f6` (AX kept), then [`show_message_0f`].
pub fn comment_on_troop(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7bb9)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let ax = c.reg(AX);
    c.push(ax);
    c.call(entry::DESCRIBE_TROOP, 0x7bbd)?;
    c.run(0x7bbd, 1)?;
    let a = c.pop();
    c.set_reg(AX, a);
    show_message_0f(c.m, 0x7bbe)
}

/// `loc_0636a` / `loc_0639a`: from the map point (SI, CX after
/// `loc_0b58b` of (DX, BX)) the map row walked right (to [46E7h]) or left
/// (to [46E3h]), 4 screen pixels a cell, wrapping at BP; each cell of ES:DI
/// with bits 30h = 10h gets its dot (`draw_map_dot`).
pub fn map_row_right(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x636a)?;
    map_row(m, start, true)
}

pub fn map_row_left(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x639a)?;
    map_row(m, start, false)
}

fn map_row(m: &mut Machine, start: u16, right: bool) -> Result<(), Bail> {
    let mut c = Ctx::new(m);
    let b = start.wrapping_sub(0x636a);
    c.run(start, 3)?;
    let (si, dx) = (c.reg(SI), c.reg(DX));
    c.set_reg(SI, dx);
    c.set_reg(DX, si);
    let (cx, bx) = (c.reg(CX), c.reg(BX));
    c.set_reg(CX, bx);
    c.set_reg(BX, cx);
    c.call(entry::MAP_FUNC, 0x6371 + b)?;
    c.run(0x6371 + b, 2)?;
    let (si, dx) = (c.reg(SI), c.reg(DX));
    c.set_reg(SI, dx);
    c.set_reg(DX, si);
    let cx = c.reg(CX);
    c.set_reg(BX, cx);
    loop {
        let di = c.reg(DI);
        let w = c.word_in(ES, di);
        let hit = w & 0x30 == 0x10;
        c.run(0x6375 + b, 4 + hit as u32)?;
        let a = c.and(W, w, 0x3030);
        c.set_reg(AX, a);
        c.cmp(B, a & 0xff, 0x10);
        if hit {
            c.call(entry::DRAW_MAP_DOT, 0x6398 + b - if right { 0 } else { 0x30 - 0x2d })?;
            c.run(if right { 0x6398 } else { 0x63c5 }, 1)?;
        }
        let dx = c.reg(DX);
        let (lim, out) = if right {
            let l = c.map_view().rect[2];
            (l, dx.wrapping_add(4) >= l)
        } else {
            let l = c.map_view().rect[0];
            (l, dx.wrapping_sub(4) < l)
        };
        let si = c.reg(SI);
        let bp = c.reg(BP);
        let (wrap, n) = if out {
            (false, 4)
        } else if right {
            let w = si.wrapping_add(1) >= bp;
            (w, 3 + 4 + if w { 3 } else { 0 })
        } else {
            let w = si.wrapping_sub(1) & 0x8000 != 0;
            (w, 3 + 3 + if w { 3 } else { 0 })
        };
        c.run(if right { 0x637f } else { 0x63af }, n)?;
        let d = if right { c.add(W, dx, 4) } else { c.sub(W, dx, 4) };
        c.set_reg(DX, d);
        c.cmp(W, d, lim);
        if out {
            return c.ret();
        }
        let di = c.reg(DI);
        if right {
            let di = c.inc(W, di);
            let s = c.inc(W, si);
            c.cmp(W, s, bp);
            let (s, di) = if wrap { (c.sub(W, s, bp), c.sub(W, di, bp)) } else { (s, di) };
            c.set_reg(SI, s);
            c.set_reg(DI, di);
        } else {
            let di = c.dec(W, di);
            let s = c.dec(W, si);
            let (s, di) = if wrap { (c.add(W, s, bp), c.add(W, di, bp)) } else { (s, di) };
            c.set_reg(SI, s);
            c.set_reg(DI, di);
        }
    }
}

/// `loc_04c92`: a scrolling scene set up: resource AL ([485Eh]) opened,
/// its place (DX, BX) and steps (BP, CX) into 486Eh..4874h, the
/// positions cleared; from its sprite table ([0DBB0h]): the scene's size
/// ([487Ah], [487Ch]), its sprite lists ([486Ch]) and the script AH
/// ([4868h], [486Ah]). DS kept.
pub fn setup_scroll_scene(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4c92)?;
    let mut c = Ctx::new(m);
    scroll_scene_at(&mut c, 0x4c92, 0)
}

/// `loc_04d57`: [`setup_scroll_scene`] for resource 31h at (5 + BH·4, 29h),
/// still.
pub fn scroll_scene_31(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4d57)?;
    let mut c = Ctx::new(m);
    scroll_scene_at(&mut c, 0x4d57, 9)
}

fn scroll_scene_at(c: &mut Ctx, at: u16, pre: u32) -> Result<(), Bail> {
    c.run(at, pre + 11)?;
    if pre != 0 {
        c.set_reg8(r8::AL, 0x31);
        c.set_reg(DX, 5);
        let bx = c.reg(BX);
        let bh = c.shl1(B, bx >> 8, 2);
        let dl = c.add(B, 5, bh);
        c.set_reg(DX, dl);
        c.set_reg(BX, 0x29);
        c.xor(W, 0, 0);
        c.set_reg(BP, 0);
        c.set_reg(CX, 0);
    }
    let (ds, ax) = (c.sreg(DS), c.reg(AX));
    c.push(ds);
    c.push(ax);
    c.xor(B, 0, 0);
    let a = ax & 0xff;
    c.set_reg(AX, a);
    c.set_word(g::SCROLL_SCENE_RESOURCE, a);
    let (dx, bx, bp, cx) = (c.reg(DX), c.reg(BX), c.reg(BP), c.reg(CX));
    c.set_word(g::SCROLL_X, dx);
    c.set_word(g::SCROLL_Y, bx);
    c.set_word(g::SCROLL_STEP_X, bp);
    c.set_word(g::SCROLL_STEP_Y, cx);
    c.set_word(g::SCROLL_FRACTION_X, 0);
    c.set_word(g::SCROLL_FRACTION_Y, 0);
    c.call(entry::OPEN_RESOURCE_BY_INDEX, 0x4cb8)?;
    c.run(0x4cb8, 31)?;
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    let (tab, seg) = (c.word(g::SPRITE_SHEET), c.word(g::SPRITE_SHEET + 2));
    c.set_sreg(DS, seg);
    let bx = c.word(tab);
    let o = c.word(bx.wrapping_add(tab).wrapping_sub(2));
    let si = c.add(W, tab, o);
    c.set_reg(DI, 0x4860);
    let si = c.add(W, si, 4);
    c.set_reg(SI, si);
    let x0 = c.lods(W, DS);
    let y0 = c.lods(W, DS);
    let x1 = c.lods(W, DS);
    let w = c.sub(W, x1, x0);
    c.set_word_in(SS, 0x487a, w);
    let y1 = c.lods(W, DS);
    let h = c.sub(W, y1, y0);
    c.set_word_in(SS, 0x487c, h);
    c.set_reg(DX, x0);
    c.set_reg(BX, y0);
    let si = c.reg(SI);
    let a = c.add(W, si, 2);
    c.set_word_in(SS, 0x486c, a);
    let o = c.word(si);
    let si = c.add(W, si, o);
    let ax = c.pop();
    c.xor(B, 0, 0);
    let ah = ax >> 8;
    let bp = c.shl1(W, ah, 1);
    c.set_reg(AX, bp);
    c.set_reg(BP, bp);
    let o = c.word(bp.wrapping_add(si));
    let si = c.add(W, si, o);
    c.set_reg(SI, si);
    c.set_word_in(SS, 0x4868, si);
    c.set_word_in(SS, 0x486a, si);
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.ret()
}

/// `loc_061d3`: [`sprite_row`] down a column: CL copies of the sprite AX
/// from (DX, BX) to BP, spaced its height + 2 or squeezed; DX then right
/// of it (its width + 1).
pub fn sprite_column(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x61d3)?;
    let mut c = Ctx::new(m);
    let cx = c.reg(CX) & 0xff;
    if cx == 0 {
        c.run(start, 3)?;
        c.set_reg(CX, 0);
        return c.ret();
    }
    c.run(start, 7)?;
    c.set_reg(CX, cx);
    let (bx, di, ax, dx) = (c.reg(BX), c.reg(DI), c.reg(AX), c.reg(DX));
    for v in [bx, di, ax, dx] {
        c.push(v);
    }
    let sub_ = video::subresource(&mut c, 0x61e0)?;
    let (bp0, bx1, si) = (c.reg(BP), c.reg(BX), sub_);
    let span = bp0.wrapping_sub(bx1);
    let h = (c.word_in(ES, si.wrapping_add(2)) & 0xff).wrapping_add(2);
    let q = span / cx;
    let (cnt, n) = if q >= h {
        (cx, 10)
    } else {
        let d = span.wrapping_sub(h);
        if d / cx >= 2 { (cx, 17) } else { (d >> 1, 20) }
    };
    if cnt == 0 {
        c.m.cpu.ip = 0x61e0;
        return Err(Bail);
    }
    c.run(0x61e0, n + 2 + 6)?;
    let di1 = pure::sub(W, bp0, bx1);
    c.set_reg(DI, di1);
    let b = c.word_in(ES, si.wrapping_add(2));
    let b = pure::and(W, b, 0xff);
    let b = pure::add(W, b, 2);
    c.set_reg(BP, b);
    c.set_reg(AX, di1);
    c.set_reg(DX, 0);
    c.m.cpu.mul_div(&mut c.m.hw, W, 6, cx as u32);
    if n > 10 {
        let d = pure::sub(W, di1, b);
        c.set_reg(DI, d);
        c.set_reg(AX, d);
        c.set_reg(DX, 0);
        c.m.cpu.mul_div(&mut c.m.hw, W, 6, cx as u32);
        let a = c.reg(AX);
        c.set_reg(BP, a);
        if n > 17 {
            c.set_reg(BP, 2);
            let k = pure::shr1(W, d, 1);
            c.set_reg(CX, k);
        }
    }
    let d = c.pop();
    c.set_reg(DX, d);
    let a = c.pop();
    c.set_reg(AX, a);
    let _ = (ax, dx);
    let mut first = true;
    loop {
        if !first {
            c.run(0x6211, 6)?;
        }
        first = false;
        for r in [AX, BX, CX, DX, BP] {
            let v = c.reg(r);
            c.push(v);
        }
        c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x6219)?;
        let cx = c.word_in(SS, c.reg(SP).wrapping_add(4)).wrapping_sub(1);
        c.run(0x6219, 7 + if cx == 0 { 3 } else { 0 })?;
        for r in [BP, DX, CX, BX, AX] {
            let v = c.pop();
            c.set_reg(r, v);
        }
        let (bx, bp) = (c.reg(BX), c.reg(BP));
        let bx = pure::add(W, bx, bp);
        c.set_reg(BX, bx);
        c.set_reg(CX, cx);
        if cx == 0 {
            break;
        }
    }
    let d = c.pop();
    c.set_reg(DI, d);
    let b = c.pop();
    c.set_reg(BX, b);
    c.call(entry::GET_SUBRESOURCE_POINTER, 0x6227)?;
    c.run(0x6227, 5)?;
    let si = c.reg(SI);
    let w = c.word_in(ES, si);
    let hi = pure::and(B, w >> 8, 0x0f);
    let ax = hi << 8 | w & 0xff;
    c.set_reg(AX, ax);
    let dx = c.reg(DX);
    let dx = pure::add(W, dx, ax);
    let dx = pure::inc(W, dx);
    c.set_reg(DX, dx);
    c.ret()
}

/// `loc_08250`: [`map_click_handler_and_rect`], then the on-map
/// resource opened (`open_onmap_resource`).
pub fn map_click_and_resource(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8250)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::MAP_CLICK_HANDLER_AND_RECT, 0x8253)?;
    c.run(0x8253, 1)?;
    super::resources::open_onmap_resource(c.m, 0xc13b)
}

/// `loc_07e1e`: [`equipment_bars`] for the troop's equipment at 4705h in the panel
/// 18E9h (from (x + 80h, y + 2Dh) to its bottom), tall font, colour F0h.
pub fn draw_place_equipment_bars(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7e1e)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::FONT_SELECT_TALL_FONT, 0x7e21)?;
    c.run(0x7e21, 7)?;
    c.set_reg(SI, 0x4705);
    let (x, y) = (c.word(g::PLACE_PANEL), c.word(g::PLACE_PANEL_Y0));
    let dx = pure::add(W, x, 0x80);
    c.set_reg(DX, dx);
    let bx = pure::add(W, y, 0x2d);
    c.set_reg(BX, bx);
    let bp = c.word(g::PLACE_PANEL_Y1);
    c.set_reg(BP, bp);
    c.set_word(g::TEXT_COLOUR, 0xf0);
    equipment_bars_at(&mut c)
}

/// `loc_07e3d`: the 7 equipment counts at SI drawn as bars of the sprites at
/// 192Fh (`sprite_column` from (DX, BX) to BP), their columns' x
/// ranges at 4C60h; when there is none, the phrase 69h instead. DI kept.
pub fn equipment_bars(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7e3d)?;
    let mut c = Ctx::new(m);
    equipment_bars_at(&mut c)
}

fn equipment_bars_at(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x7e3d, 1)?;
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x7e40)?;
    c.run(0x7e40, 7 + 0x0e + 4)?; // the `rep` iterations too
    let di0 = c.reg(DI);
    c.push(di0);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(DI, 0x4c60);
    c.set_reg(CX, 0x0e);
    c.xor(W, 0, 0);
    c.set_reg(AX, 0);
    c.rep_counted(0xab);
    let si = c.reg(SI);
    c.set_reg(DI, si);
    c.set_reg(CX, 7);
    c.xor(B, 0, 0);
    c.m.cpu.string_op(&mut c.m.hw, 0xae, None, 0xf3); // repe scasb
    if c.flag(pc::cpu::ZF) {
        c.run(0x7e56, 4)?;
        let bx = c.reg(BX);
        let bx = c.add(W, bx, 5);
        c.set_reg(BX, bx);
        let dx = c.reg(DX);
        let dx = c.add(W, dx, 0x0c);
        c.set_reg(DX, dx);
        c.call(entry::FONT_SET_DRAW_POSITION, 0x7e61)?;
        c.run(0x7e61, 2)?;
        c.set_reg(AX, 0x69);
        c.call(entry::FONT_DRAW_PHRASE_OR_COMMAND_STRING, 0x7e67)?;
        c.run(0x7e67, 2)?;
        let d = c.pop();
        c.set_reg(DI, d);
        return c.ret();
    }
    c.run(0x7e56, 2)?;
    c.xor(W, 0, 0);
    c.set_reg(DI, 0);
    for i in 0..7u16 {
        let si = c.reg(SI);
        let n = c.byte(si);
        c.run(0x7e6b, if n != 0 { 3 + 10 } else { 3 })?;
        if n != 0 {
            c.set_reg8(r8::AL, n);
            c.or(B, n as u16, n as u16);
            c.set_reg8(r8::CL, n);
            let bp = c.reg(BP);
            c.push(si);
            c.push(i);
            c.push(bp);
            let sp = c.byte(g::SKILL_BAR_SPRITES + i);
            c.xor(B, 0, 0);
            c.set_reg(AX, sp as u16);
            let d = c.shl1(W, i, 2);
            c.set_reg(DI, d);
            let dx = c.reg(DX);
            c.set_word(d.wrapping_add(0x4c60), dx);
            c.call(entry::SPRITE_COLUMN, 0x7e87)?;
            c.run(0x7e87, 4)?;
            let (dx, d) = (c.reg(DX), c.reg(DI));
            c.set_word(d.wrapping_add(0x4c62), dx);
            for r in [BP, DI, SI] {
                let v = c.pop();
                c.set_reg(r, v);
            }
        } else {
            c.set_reg8(r8::AL, 0);
            c.or(B, 0, 0);
        }
        c.run(0x7e8e, 4 + if i == 6 { 2 } else { 0 })?;
        let si = c.reg(SI);
        let s = c.inc(W, si);
        c.set_reg(SI, s);
        let d = c.inc(W, i);
        c.set_reg(DI, d);
        c.cmp(W, d, 7);
    }
    let d = c.pop();
    c.set_reg(DI, d);
    c.ret()
}

/// `loc_05dce`: the map's shown locations listed at A5C0h (after those
/// of the other mode when [46EBh] has bit 40h; `loc_0633b` first when it
/// has bit 80h): each visible one (`loc_062c9`, no bit 80h of byte 0Ah)
/// gets an entry (location, screen x, y with the mode) and its icon
/// (`location_icon`, 5 on for one farther than [1176h] by
/// `record_map_distance` with its kind below 20h) drawn
/// (`draw_sprite_centred`). A 0 ends the list.
pub fn list_shown_locations(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5dce)?;
    let mut c = Ctx::new(m);
    let mode = c.map_view().mode;
    let neg = mode & 0x80 != 0;
    c.run(start, 3 + if neg { 2 } else { 0 })?;
    c.set_reg8(r8::AL, mode);
    if neg {
        let ax = c.reg(AX);
        c.push(ax);
        c.call(entry::SCAN_UP_FROM_MARK, 0x5dd9)?;
        c.run(0x5dd9, 1)?;
        let a = c.pop();
        c.set_reg(AX, a);
    }
    let al = c.reg8(r8::AL);
    let bit = al & 0x40;
    let mut di = 0xa5c0u16;
    if bit == 0 {
        c.run(0x5dda, 3 + 1)?;
        c.set_reg(DI, di);
        let a = pure::and(B, al as u16, 0x40);
        c.set_reg8(r8::AL, a as u8);
    } else {
        let mut n = 3 + 1;
        di = di.wrapping_sub(6);
        loop {
            di = di.wrapping_add(6);
            n += 3;
            if c.word(di) == 0 {
                break;
            }
            n += 2;
            if c.byte(di.wrapping_add(5)) & bit != 0 {
                break;
            }
        }
        c.run(0x5dda, n + 1)?;
        let a = pure::and(B, al as u16, 0x40);
        c.set_reg8(r8::AL, a as u8);
        let mut d = pure::sub(W, 0xa5c0, 6);
        loop {
            d = pure::add(W, d, 6);
            let w = c.word(d);
            if w == 0 {
                break;
            }
            let b = c.byte(d.wrapping_add(5));
            if b & bit != 0 {
                break;
            }
        }
        c.set_reg(DI, d);
    }
    c.set_reg(SI, 0x100);
    let mut si = 0x100u16;
    loop {
        let w = c.word(si);
        if w == 0xffff {
            c.run(0x5df4, 4)?;
            let di = c.reg(DI);
            c.set_word(di, 0);
            return c.ret();
        }
        let f = Location(si).flags(&mut c);
        'one: {
            if f & location_flag::UNDISCOVERED != 0 {
                c.run(0x5df4, 4)?;
                break 'one;
            }
            c.run(0x5df4, 5)?;
            if record_off_view(&mut c, 0x5e02)? {
                c.run(0x5e02, 1)?;
                break 'one;
            }
            c.run(0x5e02, 7)?;
            let (di, s, dx, bx) = (c.reg(DI), c.reg(SI), c.reg(DX), c.reg(BX));
            c.set_word(di, s);
            c.set_word(di.wrapping_add(2), dx);
            let m2 = c.map_view().mode;
            let bx = (m2 as u16) << 8 | bx & 0xff;
            c.set_word(di.wrapping_add(4), bx);
            c.set_reg(BX, bx & 0xff);
            let (_, kind) = location_icon_of(&mut c, 0x5e15)?;
            c.run(0x5e15, if kind < 0x20 { 7 } else { 2 + 3 })?;
            if kind < 0x20 {
                for r in [AX, BX, DX, SI] {
                    let v = c.reg(r);
                    c.push(v);
                }
                let d = troops::record_distance(&mut c, 0x5e21)?;
                let lim = c.word(g::REACH);
                let far = d > lim;
                c.run(0x5e21, 6 + far as u32 + 3)?;
                for r in [SI, DX, BX, AX] {
                    let v = c.pop();
                    c.set_reg(r, v);
                }
                if far {
                    let a = c.reg(AX);
                    let a = pure::add(W, a, 5);
                    c.set_reg(AX, a);
                }
            }
            let (s, d) = (c.reg(SI), c.reg(DI));
            c.push(s);
            c.push(d);
            c.call(entry::DRAW_SPRITE_CENTRED, 0x5e33)?;
            c.run(0x5e33, 3)?;
            let d = c.pop();
            c.set_reg(DI, d);
            let s = c.pop();
            c.set_reg(SI, s);
            let d = pure::add(W, d, 6);
            c.set_reg(DI, d);
        }
        si = c.reg(SI);
        c.run(0x5e38, 2)?;
        si = pure::add(W, si, 0x1c);
        c.set_reg(SI, si);
    }
}

/// `loc_040f9`: in a map mode with [10h] set: the 51h map cells around
/// the position (`get_map_position`, `loc_0b56c` 9×9) with bit 40h whose
/// record (`loc_0409a`) is a location with bit 80h of byte 0Ah, due
/// (phase from its byte 0Bh) and ahead (`loc_05124`'s direction within
/// 60h of [11C7h]): the encounter told (its side in [0E1h], phrase CEh
/// or D0h, its place `loc_06231` + 48h, [23h] 3, `loc_0425b`,
/// `loc_04944`, `loc_0dbb2`, `loc_02efb`, `loc_02ffb`, `loc_0d397`).
pub fn scan_encounters(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x40f9, "scan encounters", |w, r| { let _ = &r; super::native_travel::scan_check(w) }, scan_encounters_frame)
}

fn scan_encounters_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x40f9)?;
    let mut c = Ctx::new(m);
    let mode = c.travel().screen_kind;
    if mode & 3 == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    if c.progress().party == 0 {
        c.run(start, 5)?;
        return c.ret();
    }
    c.run(start, 5)?;
    c.call(entry::GET_MAP_POSITION, 0x410b)?;
    c.run(0x410b, 3)?;
    c.set_reg(CX, 9);
    c.set_reg(AX, 9);
    c.call(entry::READ_MAP_ROWS, 0x4114)?;
    c.run(0x4114, 1)?;
    c.set_reg(CX, 0x51);
    let mut cx = 0x51u16;
    loop {
        let si = c.reg(SI);
        let al = c.byte(si);
        'one: {
            if al & 0x40 == 0 {
                c.run(0x4117, 3)?;
                c.lods(B, DS);
                break 'one;
            }
            c.run(0x4117, 7)?;
            c.lods(B, DS);
            let si = c.reg(SI);
            let di = c.word(si);
            c.set_reg(DI, di);
            c.push(cx);
            c.push(si);
            let tail = |c: &mut Ctx| -> Result<(), Bail> {
                c.run(0x417a, 2)?;
                let s = c.pop();
                c.set_reg(SI, s);
                let x = c.pop();
                c.set_reg(CX, x);
                Ok(())
            };
            if !records::location_found(&mut c, 0x4123)? {
                c.run(0x4123, 1)?;
                tail(&mut c)?;
                break 'one;
            }
            let si = c.reg(SI);
            let f = Location(si).flags(&mut c);
            let ph = c.progress().phase;
            let due = Location(si).found_from(&mut c);
            if f & location_flag::UNDISCOVERED == 0 {
                c.run(0x4123, 3)?;
                tail(&mut c)?;
                break 'one;
            }
            if ph < due {
                c.run(0x4123, 6)?;
                c.set_reg8(r8::AL, ph);
                tail(&mut c)?;
                break 'one;
            }
            c.run(0x4123, 8)?;
            c.set_reg8(r8::AL, ph);
            c.set_reg(DI, si);
            if story::already_there(&mut c, 0x4138)? {
                c.run(0x4138, 1)?;
                tail(&mut c)?;
                break 'one;
            }
            let al = c.reg8(r8::AL);
            let dir = c.travel().heading;
            let v = al.wrapping_sub(dir).wrapping_add(0x60);
            if v >= 0xc0 {
                c.run(0x4138, 5)?;
                c.set_reg8(r8::AL, v);
                tail(&mut c)?;
                break 'one;
            }
            // Ahead: the side (right from 60h) and its phrase.
            let right = v >= 0x60;
            c.run(0x4138, 5 + 4 + 2 * right as u32 + 3)?;
            let (side, phrase) = if right { (1u16, 0xd0u16) } else { (0, 0xce) };
            c.set_reg(AX, side << 8 | v as u16);
            c.set_reg(CX, phrase);
            c.update_phrase_args(|t| t.slots[super::phrase_args::DETAIL] = phrase);
            c.update_situation(|t| t.sighting_side = side as u8);
            c.call(entry::GET_LOCATION_TYPE_STRING_OFFSET, 0x415d)?;
            c.run(0x415d, 4)?;
            let ax = c.reg(AX).wrapping_add(0x48);
            c.set_reg(AX, ax);
            c.update_phrase_args(|t| t.slots[super::phrase_args::SUBJECT] = ax);
            c.update_progress(|t| t.talk_reason = 3);
            c.call(entry::DISCOVER_LOCATION, 0x416b)?;
            for (at, to) in [(0x416bu16, 0x4944u16), (0x416e, 0xdbb2), (0x4171, 0x2efb), (0x4174, 0x2ffb), (0x4177, 0xd397)] {
                c.run(at, 1)?;
                c.call(to, at + 3)?;
            }
            tail(&mut c)?;
        }
        let si = c.reg(SI);
        cx = c.reg(CX).wrapping_sub(1);
        c.run(0x417c, 2 + (cx == 0) as u32)?;
        c.set_reg(SI, si.wrapping_add(2));
        c.set_reg(CX, cx);
        if cx == 0 {
            return c.ret();
        }
    }
}

/// `loc_05f79`: with a caption up ([46F8h], taken): under the cursor's
/// hotspot (`loc_0d41b`, BP) another element: `loc_0d316`, `loc_0d2ea`
/// and [`fade_panel`]; on none (its first byte FFh) the caption cleared
/// ([46F7h] 0, the frame 1668h redrawn on the front buffer, `loc_07b2b`
/// with AL 8).
pub fn drop_caption(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5f79)?;
    let mut c = Ctx::new(m);
    let old = c.map_selection().caption;
    if old == 0 {
        c.run(start, 5)?;
        c.set_reg(AX, 0);
        return c.ret();
    }
    c.run(start, 5)?;
    c.update_map_selection(|t| t.caption = 0);
    c.set_reg(AX, old);
    let ui_list = cursor::current_ui_list(&mut c, 0x5f86)?;
    let b = c.byte_in(SS, ui_list);
    let a = c.reg(AX);
    if b != 0xff {
        c.run(0x5f86, 4 + 1)?;
        c.set_reg(AX, a & 0xff00 | b as u16);
        let v = pure::inc(B, b as u16);
        c.set_reg8(r8::AL, v as u8);
        c.call(entry::ASK_REDRAW, 0xd2e5)?;
        c.run(0xd2e5, 1)?;
        c.call(entry::LEAVE_SCREEN, 0xd2e8)?;
        c.run(0xd2e8, 1)?;
        return super::screens::fade_panel(c.m, 0xd280);
    }
    c.run(0x5f86, 3 + 4)?;
    c.set_reg8(r8::AL, 0);
    c.update_map_selection(|t| t.caption = 0);
    c.update_map_selection(|t| t.caption_kind = 0);
    c.set_reg(SI, 0x1668);
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x5fa2)?;
    c.run(0x5fa2, 2)?;
    c.set_word(g::SPRITE_LIST, 0);
    c.call(entry::PARTICLES_UPDATE_DIRTY_RECT, 0x5fab)?;
    c.run(0x5fab, 2)?;
    c.set_reg8(r8::AL, 8);
    super::troops::gfx_call_30_unless_redrawing(c.m, 0x7b2b)
}

/// `loc_041e1`: while [196Ch] counts down, CF clear. Else the 8 map cells
/// ahead (`loc_0b56c`, a row or a column by the direction [11C7h]) are
/// searched for a location (bit 40h, `loc_0409a`; with bit 80h of byte
/// 0Ah only once due) lying ahead (`loc_05124` within 20h of [11C7h]):
/// its offset (direction·32) in [1968h], its scene sprite (196Dh by
/// `calc_SAL_index`) in [196Ah], [196Ch] 6, CF set.
pub fn location_ahead(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x41e1)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::SITE_SEARCH_DELAY);
    if k != 0 {
        c.run(start, 5)?;
        c.set_byte(g::SITE_SEARCH_DELAY, k - 1);
        c.set_flag(CF, false);
        return c.ret();
    }
    // A column of cells ahead when facing within 20h of north or south,
    // else a row.
    let dir = c.travel().heading;
    let a = dir.wrapping_add(0x20);
    let col = a & 0x40 == 0;
    c.run(start, 8 + (!col) as u32 + 1)?;
    c.set_reg8(r8::AL, a);
    if col {
        c.set_reg(CX, 1);
        c.set_reg(AX, 8);
    } else {
        c.set_reg(CX, 8);
        c.set_reg(AX, 1);
    }
    c.call(entry::READ_MAP_ROWS, 0x41fb)?;
    c.run(0x41fb, 1)?;
    c.set_reg(CX, 8);
    let mut cx = 8u16;
    loop {
        let si = c.reg(SI);
        let al = c.byte(si);
        let next = |c: &mut Ctx, cx: u16| -> Result<bool, Bail> {
            let more = cx != 1;
            c.run(0x4203, 2 + if more { 0 } else { 2 })?;
            let s = c.reg(SI).wrapping_add(2);
            c.set_reg(SI, s);
            c.set_reg(CX, cx - 1);
            if !more {
                c.set_flag(CF, false);
            }
            Ok(more)
        };
        if al & 0x40 == 0 {
            c.run(0x41fe, 3)?;
            c.lods(B, DS);
            if !next(&mut c, cx)? {
                return c.ret();
            }
            cx -= 1;
            continue;
        }
        c.run(0x41fe, 7)?;
        c.lods(B, DS);
        let si = c.reg(SI);
        let di = c.word(si);
        c.set_reg(DI, di);
        c.push(cx);
        c.push(si);
        let skip = |c: &mut Ctx, at: u16, n: u32| -> Result<(), Bail> {
            c.run(at, n + 3)?;
            let s = c.pop();
            c.set_reg(SI, s);
            let x = c.pop();
            c.set_reg(CX, x);
            Ok(())
        };
        let location_found = records::location_found(&mut c, 0x4211)?;
        let found = 'f: {
            if !location_found {
                skip(&mut c, 0x4211, 1)?;
                break 'f false;
            }
            let si = c.reg(SI);
            let f = Location(si).flags(&mut c);
            if f & location_flag::UNDISCOVERED != 0 {
                let ph = c.progress().phase;
                let due = Location(si).found_from(&mut c);
                if ph < due {
                    skip(&mut c, 0x4211, 6)?;
                    break 'f false;
                }
                c.run(0x4211, 8)?;
                c.set_reg8(r8::AL, ph);
            } else {
                c.run(0x4211, 5)?;
            }
            c.set_reg(DI, si);
            if story::already_there(&mut c, 0x4226)? {
                skip(&mut c, 0x4226, 1)?;
                break 'f false;
            }
            let al = c.reg8(r8::AL);
            let v = al.wrapping_sub(dir).wrapping_add(0x20);
            if v >= 0x40 {
                skip(&mut c, 0x4226, 5)?;
                break 'f false;
            }
            // Its offset: the direction off ours (-20h..1Fh) · 32.
            c.run(0x4226, 15)?;
            let offset = (v.wrapping_sub(0x20) as i8 as i16 as u16) << 5;
            c.set_word(g::SITE_OFFSET, offset);
            records::sal_index(&mut c, 0, 0x4247)?;
            c.run(0x4247, 8)?;
            c.set_reg(BX, 0x196d);
            let ax = c.reg(AX);
            let s = c.byte(g::SITE_SPRITE_BY_SAL.wrapping_add(ax & 0xff));
            let ax = ax & 0xff00 | s as u16;
            c.set_reg(AX, ax);
            c.set_word(g::SITE_SPRITE, ax);
            let s = c.pop();
            c.set_reg(SI, s);
            let x = c.pop();
            c.set_reg(CX, x);
            c.set_byte(g::SITE_SEARCH_DELAY, 6);
            c.set_flag(CF, true);
            true
        };
        if found {
            return c.ret();
        }
        if !next(&mut c, cx)? {
            return c.ret();
        }
        cx -= 1;
    }
}

/// `loc_062f2`: the troops redrawn (`loc_068eb`), then the marker 36h at
/// the troop SI on the map: at its own place ([`marker_at_dx_bx`]'s view
/// check `loc_062d6`) when it is at its location (bit 40h), else at its
/// location's ([`marker_at_record`]).
pub fn troop_marker(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x62f2)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let troop = troops::shown_troop_record(&mut c, 0x62f5)?;
    let si = troop.0;
    let b3 = Troop(si).state(&mut c);
    if b3 & 0x40 != 0 {
        c.run(0x62f5, 5)?;
        let (x, y) = (Troop(si).x(&mut c), Troop(si).y(&mut c));
        c.set_reg(DX, x);
        c.set_reg(BX, y);
        c.call(entry::MAP_POINT_OUTSIDE_VIEW, 0x630f)?;
        return map_marker(&mut c, 0x630f, 2, |c| c.set_reg(AX, 0x36));
    }
    c.run(0x62f5, 4)?;
    let l = Troop(si).location(&mut c);
    c.set_reg(SI, l);
    c.call(entry::RECORD_OUTSIDE_VIEW, 0x6301)?;
    map_marker(&mut c, 0x6301, 2, |c| c.set_reg(AX, 0x36))
}

/// `loc_062fe`: the marker 36h at the record SI's place on the map, when
/// it is in view (`loc_062c9`).
pub fn marker_at_record(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x62fe)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::RECORD_OUTSIDE_VIEW, 0x6301)?;
    map_marker(&mut c, 0x6301, 2, |c| c.set_reg(AX, 0x36))
}

/// `loc_06314`: the marker 4Ch at the map position (`get_map_position`)
/// when in view (`loc_062d6`), 0Dh higher.
pub fn marker_at_dx_bx(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6314)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::GET_MAP_POSITION, 0x6317)?;
    c.run(0x6317, 1)?;
    c.call(entry::MAP_POINT_OUTSIDE_VIEW, 0x631a)?;
    map_marker(&mut c, 0x631a, 4, |c| {
        c.set_reg(AX, 0x4c);
        let f = c.m.cpu.flags();
        c.push(f);
        let dx = c.reg(DX).wrapping_sub(0x0d);
        c.set_reg(DX, dx);
        let f = c.pop();
        c.m.cpu.set_flags(f);
    })
}

/// From `loc_06322` (after `pre` instructions from `at`, whose effect
/// `ops` has; CF from the view check): unless CF, the sprite AX drawn at
/// (DX, BX - its height) clipped (`draw_sprite_clipped_clobbering_bx_dx`)
/// with its resource opened meanwhile.
fn map_marker(c: &mut Ctx, at: u16, pre: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    let out = c.flag(CF);
    c.run(at, pre + if out { 2 } else { 4 })?;
    ops(c);
    if out {
        return c.ret();
    }
    let r = c.word(g::RESOURCE_ID);
    c.push(r);
    let ax = c.reg(AX);
    c.push(ax);
    c.call(entry::LOAD_ICONES_SPRITES, 0x632c)?;
    c.run(0x632c, 2)?;
    let a = c.pop();
    c.set_reg(AX, a);
    c.call(entry::GET_SUBRESOURCE_POINTER, 0x6330)?;
    c.run(0x6330, 2)?;
    let si = c.reg(SI);
    let h = c.byte_in(ES, si.wrapping_add(2));
    let bx = c.reg(BX);
    let bl = c.sub(B, bx & 0xff, h as u16);
    c.set_reg(BX, bx & 0xff00 | bl);
    c.call(entry::DRAW_SPRITE_CLIPPED_CLOBBERING, 0x6337)?;
    c.run(0x6337, 2)?;
    let a = c.pop();
    c.set_reg(AX, a);
    super::resources::open_resource_by_index(c.m, 0xc13e)
}

/// `loc_057e5`: the map's region colours into the 100h bytes at BP
/// (70h for none; resource 3Ah opened; registers kept): for each
/// location from 100h (no bit 80h of byte 0Ah), its region (byte 10h)
/// gets 75h (78h with bit 2 of [2942h]), or 50h + its byte 12h / 16
/// for a sietch with bit 40h; with [4722h] instead the troops' strength
/// there (`loc_06639` with `loc_05728`, then `loc_0586e`, BH).
pub fn region_colours(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x57e5)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SAVE_REGS, 0x57e8)?;
    c.run(0x57e8, 3)?;
    let es = c.sreg(ES);
    c.push(es);
    resources::open_resource(&mut c, 0x3a, 0x57ef)?;
    c.run(0x57ef, 6 + 0x100)?; // the `rep` iterations too
    let ds = c.sreg(DS);
    c.push(ds);
    let e = c.pop();
    c.set_sreg(ES, e);
    let bp = c.reg(BP);
    c.set_reg(DI, bp);
    c.set_reg8(r8::AL, 0x70);
    c.set_reg(CX, 0x100);
    c.rep_counted(0xaa);
    let k = c.byte(g::PLACE_VIEW_STRENGTH);
    if k == 0 {
        let alt = c.byte(g::CMD_ARGS) & 2 != 0;
        let mut n = 2 + 3;
        let mut p = 0x100u16;
        loop {
            let f = Location(p).flags(&mut c);
            n += 3;
            if f & location_flag::UNDISCOVERED == 0 {
                n += 6 + alt as u32 + 2 + if f & location_flag::PROSPECTED != 0 { 6 } else { 0 } + 1;
            }
            p = p.wrapping_add(0x1c);
            n += 3;
            if c.byte(p) == 0xff {
                break;
            }
        }
        c.run(0x57fa, n + 2)?;
        c.set_reg(SI, 0x100);
        c.set_reg(DI, bp);
        let mut region = 0u16;
        let mut place = 0x100u16;
        loop {
            let flags = Location(place).flags(&mut c);
            c.set_reg8(r8::AL, flags);
            if flags & location_flag::UNDISCOVERED == 0 {
                region = Location(place).region(&mut c) as u16;
                // `pushf` / `popf` around the colour: the word stays
                // below SP.
                c.test(B, flags as u16, 0x40);
                let kept = c.m.cpu.flags();
                c.push(kept);
                c.pop();
                let colour = if flags & location_flag::PROSPECTED != 0 {
                    (Location(place).spice(&mut c) >> 4).wrapping_add(0x50)
                } else if alt {
                    0x78
                } else {
                    0x75
                };
                c.set_reg8(r8::AL, colour);
                c.set_byte(region.wrapping_add(bp), colour);
            }
            place = place.wrapping_add(0x1c);
            if c.byte(place) == 0xff {
                break;
            }
        }
        c.set_reg(SI, place);
        c.set_reg(BX, region);
        let e = c.pop();
        c.set_sreg(ES, e);
        c.call(code::RESTORE_REGS, 0x583e)?;
        c.run(0x583e, 1)?;
        return c.ret();
    }
    c.run(0x57fa, 3)?;
    c.set_reg(DI, 0x100);
    let mut di = 0x100u16;
    loop {
        let f = Location(di).flags(&mut c);
        c.run(0x5842, if f & location_flag::UNDISCOVERED != 0 { 3 } else { 8 })?;
        if f & location_flag::UNDISCOVERED != 0 {
            c.set_reg8(r8::AL, f);
        } else {
            c.set_reg8(r8::AL, f);
            let bp = c.reg(BP);
            c.push(bp);
            c.set_reg(BX, 0);
            c.set_reg(CX, 0);
            troops::run_for_location_troops(&mut c, entry::COUNT_BY_JOB, 0x5854)?;
            c.run(0x5854, 2)?;
            let b = c.pop();
            c.set_reg(BP, b);
            c.call(entry::DISPATCH_BY_TROOPS_PRESENT, 0x5858)?;
            c.run(0x5858, 4)?;
            let d = c.reg(DI);
            let r = Location(d).region(&mut c);
            c.set_reg(AX, r as u16);
            c.set_reg(SI, r as u16);
            let bp = c.reg(BP);
            let bh = c.reg8(r8::BH);
            c.m.cpu.write8(&mut c.m.hw, SS, bp.wrapping_add(r as u16), bh);
            di = d;
        }
        let nd = di.wrapping_add(0x1c);
        let nb = c.byte(nd);
        c.run(0x5861, 3 + if nb == 0xff { 2 } else { 0 })?;
        c.set_reg(DI, nd);
        di = nd;
        if nb == 0xff {
            break;
        }
    }
    let e = c.pop();
    c.set_sreg(ES, e);
    c.call(code::RESTORE_REGS, 0x586d)?;
    c.run(0x586d, 1)?;
    c.ret()
}

/// `loc_0186b`: the map screen toggled ([0FBh] negated): to the map
/// ([`open_map_screen`]), or back: `loc_0d2bd`, `leave_map_screen`,
/// [28E7h] = [28E8h], `loc_0b930`, the buttons 1C14h/1C22h back to 80h
/// and drawn (`loc_0c097`, BP D75Ah), the transition 34h (`loc_0c108`),
/// front buffer, `loc_0ae04`, [`g::LAST_ACTION_TIME`] the time, the head up
/// ([`ui_head_animate_up`]). With [46D9h] set the code jumps to 2DB1h
/// instead; the port leaves that to the original.
pub fn toggle_map_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x186b)?;
    let mut c = Ctx::new(m);
    toggle_map_at(&mut c, start, 0)
}

fn toggle_map_at(c: &mut Ctx, at: u16, pre: u32) -> Result<(), Bail> {
    c.run(at, pre + 1)?;
    c.call(entry::CLEAR_SOME_MOUSE_RECT, 0x186e)?;
    let v = c.situation().map_interface;
    let nv = v.wrapping_neg();
    if nv & 0x80 != 0 {
        c.run(0x186e, 3)?;
        let r = c.neg(B, v as u16);
        c.update_situation(|t| t.map_interface = r as u8);
        return open_map_screen(c.m, 0x5a1a);
    }
    c.run(0x186e, 3)?;
    let r = c.neg(B, v as u16);
    c.update_situation(|t| t.map_interface = r as u8);
    c.call(entry::LEAVE_SCREENS, 0x187a)?;
    c.run(0x187a, 1)?;
    c.call(entry::LEAVE_MAP_SCREEN, 0x187d)?;
    c.run(0x187d, 3)?;
    let a = c.byte(g::TALK_MODE_SAVED);
    c.set_reg8(r8::AL, a);
    c.set_byte(g::TALK_MODE, a);
    c.call(entry::REMOVE_GLOBE_FRAME_TASKS, 0x1886)?;
    c.run(0x1886, 4)?;
    c.set_word(g::BOOK_COUNTER_1_FLAGS, 0x80);
    c.set_word(g::BOOK_COUNTER_2_FLAGS, 0x80);
    gfx::draw_on_front_buffer(c, entry::FRIEZE_SIDES_CLOSED_BOOK, 0x1898)?;
    if c.byte(g::GAME_ENDING) != 0 {
        c.m.cpu.ip = 0x1898;
        return Err(Bail);
    }
    c.run(0x1898, 6)?;
    c.set_reg8(r8::AL, 0x34);
    c.set_reg(BP, 0x2db1);
    c.cmp(B, 0, 0);
    c.xor(W, 0, 0);
    c.set_reg(DX, 0);
    c.call(entry::TRANSITION_AL, 0x18ab)?;
    c.run(0x18ab, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x18ae)?;
    c.run(0x18ae, 1)?;
    c.call(entry::MUSIC_STEP_IF_ENABLED, 0x18b1)?;
    c.run(0x18b1, 1)?;
    let t = c.timer();
    c.set_reg(AX, t);
    c.run(0x18b4, 2)?;
    c.set_word(g::LAST_ACTION_TIME, t);
    super::ui::ui_head_animate_up(c.m, 0x17e6)
}

/// `loc_08763`: with [46F3h] set, [`refresh_map_panel_buttons`] and the map screen
/// toggled ([`toggle_map_screen`]); else just [`refresh_map_panel_buttons`].
pub fn redraw_and_toggle(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8763)?;
    let mut c = Ctx::new(m);
    let k = c.map_selection().map_screen;
    if k == 0 {
        c.run(start, 2)?;
        return refresh_map_panel_buttons(c.m, 0x8770);
    }
    c.run(start, 3)?;
    c.call(entry::REFRESH_MAP_PANEL_BUTTONS, 0x876d)?;
    toggle_map_at(&mut c, 0x876d, 1)
}

/// `loc_05c03`: the map's hover: after 3E8h ticks over the element 194Ah
/// the map redrawn (`loc_05beb`, cursor hidden meanwhile); over the map
/// (4710h, as [0DBE0h] or [0DBE2h]) the nearest shown location within 9
/// of the cursor (`nearest_shown_location`, `point_in_rect` first)
/// becomes [46FCh], its caption redrawn (`loc_05692`) when it changed,
/// and with none the header by the cursor (`map_header_by_cursor`).
pub fn map_hover(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5c03)?;
    let mut c = Ctx::new(m);
    let e0 = c.word(g::SPRITE_LIST);
    c.run(start, 3)?;
    c.set_reg(DI, e0);
    if e0 == 0x194a {
        c.run(0x5c0d, 1)?;
        let (t1, t0) = (c.timer(), c.word(g::LAST_ACTION_TIME));
        c.set_reg(AX, t1);
        let long = t1.wrapping_sub(t0) >= 0x3e8;
        c.run(0x5c10, 3 + long as u32)?;
        let a = pure::sub(W, t1, t0);
        c.set_reg(AX, a);
        if long {
            c.call(entry::CALL_RESTORE_CURSOR, 0x5c1c)?;
            c.run(0x5c1c, 1)?;
            c.call(entry::DROP_MAP_SPRITE_LIST, 0x5c1f)?;
            c.run(0x5c1f, 1)?;
            return super::mouse::draw_mouse(c.m, 0xdbec);
        }
    }
    let e2 = c.word(g::SPRITE_LIST_2);
    c.run(0x5c22, 2 + if e0 == 0x4710 { 1 } else { 3 + 1 })?;
    if e0 != 0x4710 {
        c.set_reg(DI, e2);
        if e2 != 0x4710 {
            return c.ret();
        }
    }
    let inside_rect = cursor::inside_rect(&mut c, 0x5c35)?;
    c.run(0x5c35, if inside_rect { 4 } else { 2 })?;
    if inside_rect {
        c.update_map_view(|t| t.mode = 0x40);
        let (_, distance) = nearest_shown(&mut c, 0xff, 0x5c41)?;
        c.run(0x5c41, 3 + if distance < 9 { 0 } else { 1 })?;
        c.update_map_view(|t| t.mode = 0xc0);
        if distance >= 9 {
            c.set_reg(DI, 0);
        }
    } else {
        c.set_reg(DI, 0);
    }
    let di = c.reg(DI);
    let old = c.map_selection().subject;
    c.run(0x5c4d, 4 + if old != di { 5 } else { 0 })?;
    c.set_reg(AX, old);
    c.update_map_selection(|t| t.subject = di);
    if old != di {
        let (bx, dx) = (c.reg(BX), c.reg(DX));
        c.push(bx);
        c.push(dx);
        c.push(di);
        let fb = c.screen_buffers().active;
        c.push(fb);
        c.call(entry::CALL_RESTORE_CURSOR, 0x5c61)?;
        c.run(0x5c61, 1)?;
        c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x5c64)?;
        c.run(0x5c64, 1)?;
        c.call(entry::DRAW_MAP_PLACE_PANEL, 0x5c67)?;
        c.run(0x5c67, 4)?;
        let v = c.pop();
        c.update_screen_buffers(|t| t.active = v);
        for r in [DI, DX, BX] {
            let v = c.pop();
            c.set_reg(r, v);
        }
    }
    let di = c.reg(DI);
    if di != 0 {
        c.run(0x5c6e, 3)?;
        return c.ret();
    }
    c.run(0x5c6e, 3)?;
    c.call(entry::MAP_HEADER_BY_CURSOR, 0x5c75)?;
    c.run(0x5c75, 1)?;
    c.ret()
}

/// `loc_07443`: the location DI raided: its byte 0Bh 5 and the circle
/// (`location_circle`), then the day + 2; charisma down 4, `loc_06f56`
/// with 1; bit 8 of byte 0Ah; its region mark into [115Ah]; its troops
/// through `loc_075af` and `loc_075ea`, then `loc_0762a` repeated until
/// CX is at most DX (1 on a quarter of the seed's ticks); unless
/// `loc_01cda` leaves DL above 1, [`g::ENDGAME_STAGE`] 1, bit 2 of [0FF7h] and
/// [1007h] cleared and `loc_0765e`; then [`count_shown_location`].
pub fn location_raided(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x7443, "raid", |w, r| { let _ = &r; super::native_raids::raided(w, r.di) }, location_raided_frame)
}

fn location_raided_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7443)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let (si, di) = (c.reg(SI), c.reg(DI));
    c.push(si);
    c.push(di);
    Location(di).set_radius(&mut c, harkonnen::RAID_RADIUS);
    c.call(entry::LOCATION_CIRCLE, 0x744c)?;
    c.run(0x744c, 3)?;
    let di = c.pop();
    c.set_reg(DI, di);
    let si = c.pop();
    c.set_reg(SI, si);
    c.call(entry::GET_INGAME_DAY_Q, 0x7451)?;
    c.run(0x7451, 4)?;
    let al = c.reg8(r8::AL);
    let di = c.reg(DI);
    Location(di).set_raid_ends(&mut c, harkonnen::raid_ends(al));
    story::raise_charisma(&mut c, 4, 0x745b)?;
    c.run(0x745b, 2)?;
    troops::raise_all_motivation(&mut c, 1, 0x7460)?;
    c.run(0x7460, 9)?;
    let di = c.reg(DI);
    let f = Location(di).flags(&mut c);
    let f = pure::or(B, f as u16, 8);
    Location(di).set_flags(&mut c, f as u8);
    let cx = c.reg(CX);
    c.push(cx);
    let cl = c.byte(di);
    c.set_reg8(r8::CL, cl);
    // `rol` for its flags; the mark is the rule's.
    let _ = c.m.cpu.shift(0, W, 0x8000, (cl & 0x1f) as u32);
    let r = harkonnen::region_mark(cl);
    c.set_reg(AX, r);
    c.set_word(g::REGIONS_TO_UNMARK, r);
    let x = c.pop();
    c.set_reg(CX, x);
    troops::run_for_each_troop(&mut c, entry::RAID_RALLY_OWN_TROOP, 0x7476)?;
    c.run(0x7476, 2)?;
    troops::run_for_each_troop(&mut c, entry::RAID_RENEW_HARKONNEN_TROOP, 0x747c)?;
    raid_from_747c(&mut c)
}

/// `loc_07429`: the player's troops meet the place DI's own troop (a
/// troop arriving there, `troop_arrived`, or the attack jobs). Away from
/// the player's place ([`g::PLACE`]) `loc_071b2` with AL 7 first. A place
/// of kind 28h or more is raided ([`location_raided`]); a sietch only
/// loses its Harkonnen mark (bit 2 of byte 0Ah), its troops rallied
/// (`loc_075af`), then the garrison and the end of
/// [`location_raided`] (from 747Ch).
pub fn troops_meet(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x7429, "troops meet", |w, r| { let _ = &r; super::native_raids::troops_meet(w, r.di) }, troops_meet_frame)
}

fn troops_meet_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7429)?;
    let mut c = Ctx::new(m);
    let away = c.reg(DI) != c.word(g::PLACE);
    if away {
        c.run(start, 4)?;
        c.set_reg8(r8::AL, 7);
        c.call(entry::CALL_29F0_F, 0x7434)?;
    } else {
        c.run(start, 2)?;
    }
    let di = c.reg(DI);
    let kind = Location(di).kind(&mut c);
    let raided = harkonnen::meeting_raids(kind);
    super::rule_paths::hit(c.m, "meeting: away", away);
    super::rule_paths::hit(c.m, "meeting: raid", raided);
    super::rule_paths::hit(c.m, "meeting: sietch freed", !raided);
    if raided {
        c.run(0x7434, 2)?;
        return location_raided(c.m, 0x7443);
    }
    // To 7479h and its call.
    c.run(0x7434, 5 + 1)?;
    let f = Location(di).flags(&mut c);
    let f = c.and(B, f as u16, !(location_flag::HARKONNEN as u16));
    Location(di).set_flags(&mut c, f as u8);
    troops::run_for_each_troop(&mut c, entry::RAID_RALLY_OWN_TROOP, 0x747c)?;
    raid_from_747c(&mut c)
}

/// `loc_07443` from 747Ch: the garrison left (`loc_0762a` until CX is at
/// most DX), the endgame's check, [`count_shown_location`].
fn raid_from_747c(c: &mut Ctx) -> Result<(), Bail> {
    let mut c = c;
    let dx = harkonnen::garrison_bound(c.word(0));
    super::rule_paths::hit(c.m, if dx == 1 { "raid: garrison 1" } else { "raid: garrison 0" }, true);
    c.run(0x747c, 3 + dx as u32)?;
    c.set_reg(DX, dx);
    loop {
        c.run(0x7487, 3)?;
        c.set_reg(CX, 0);
        troops::run_for_each_troop(&mut c, entry::RAID_GARRISON_HARKONNEN_TROOP, 0x748f)?;
        let (cx, dx) = (c.reg(CX), c.reg(DX));
        c.run(0x748f, 2 + if cx > dx { 0 } else { 3 })?;
        if cx <= dx {
            break;
        }
    }
    let (si, di) = (c.reg(SI), c.reg(DI));
    c.push(si);
    c.push(di);
    let counted = troops::field_spice_counted(&mut c, 0x7498)?;
    c.run(0x7498, if (counted as u8) > 1 { 2 + 3 } else { 7 })?;
    if (counted as u8) <= 1 {
        c.update_economy(|t| t.endgame_stage = 1);
        for p in [0xff7u16, 0x1007] {
            let v = c.byte(p);
            let v = pure::and(B, v as u16, 0xfd);
            c.set_byte(p, v as u8);
        }
        let d = c.pop();
        c.set_reg(DI, d);
        c.call(entry::ADD_LOCATION_SUM, 0x74b0)?;
        c.run(0x74b0, 4)?;
        let d = c.reg(DI);
        c.push(d);
    }
    let d = c.pop();
    c.set_reg(DI, d);
    let s = c.pop();
    c.set_reg(SI, s);
    count_shown_location(c.m, 0x5d50)
}

/// `map_func_qq`: with [46DEh] set, each location from 100h with a
/// wind-trap (bit 20h of byte 0Ah) gains water (byte 1Bh, up to FAh) by half the cells of
/// kind 10h around it + 1 (`count_10_bytes` at its map cell, word 6);
/// then [`spread_spice`].
pub fn grow_water(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x63f0, "grow water", |w, r| { let _ = &r; super::native_day::grow_water(w) }, grow_water_frame)
}

fn grow_water_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x63f0)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::DAY_CHANGED);
    if k == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    c.run(start, 4)?;
    let es = c.word(g::MAP_GFX_SEGMENT);
    c.set_sreg(ES, es);
    c.set_reg(DI, 0x100);
    let mut di = 0x100u16;
    loop {
        let al = Location(di).flags(&mut c);
        let bl = Location(di).water(&mut c);
        'one: {
            if al & location_flag::WIND_TRAP == 0 {
                c.run(0x63fe, 3)?;
                c.set_reg8(r8::AL, al);
                break 'one;
            }
            if ecology::wind_trap_water(bl, 0).is_none() {
                super::rule_paths::hit(c.m, "ecology: wind-trap full", true);
                c.run(0x63fe, 7)?;
                c.set_reg8(r8::AL, al);
                c.set_reg(BX, 0xfa00 | bl as u16);
                break 'one;
            }
            c.run(0x63fe, 9)?;
            c.set_reg8(r8::AL, al);
            c.set_reg(BX, 0xfa00 | bl as u16);
            let si = Location(di).cell(&mut c);
            c.set_reg(SI, si);
            let count = bytes_with_10(&mut c, 0x6414)?;
            let v = ecology::wind_trap_water(bl, count).expect("below the most");
            let cap = v == ecology::MAX_WATER;
            c.run(0x6414, 5 + cap as u32 + 1)?;
            let d = pure::shr1(W, count, 1);
            let d = pure::inc(W, d);
            c.set_reg(DX, d);
            c.set_reg(BX, 0xfa00 | v as u16);
            let di = c.reg(DI);
            Location(di).set_water(&mut c, v);
            ecology::count(c.m, 0, 0, 1);
            super::rule_paths::hit(c.m, "ecology: wind-trap watered", true);
        }
        di = c.reg(DI);
        let nd = di.wrapping_add(0x1c);
        let w = c.word(nd);
        c.run(0x6422, 3 + if w == 0xffff { 1 } else { 0 })?;
        let d = pure::add(W, di, 0x1c);
        c.set_reg(DI, d);
        di = d;
        if w == 0xffff {
            break;
        }
    }
    spread_at(&mut c, 0x65b6, 0)
}

/// `loc_065b6`: 46h steps of the shift-register seed CS:[65B4h] (taps
/// 402h); for each, the map cells at it and every 7FFh after (below
/// C5F9h, in [0DD00h]) of kind 10h become kind 20h, counted in BP; with
/// any in the map's hotspot mode [46ECh] is counted. Bails at entry with
/// DF set.
pub fn spread_spice(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x65b6)?;
    let mut c = Ctx::new(m);
    spread_at(&mut c, start, 0)
}

fn spread_at(c: &mut Ctx, at: u16, pre: u32) -> Result<(), Bail> {
    if c.flag(pc::cpu::DF) {
        c.m.cpu.ip = at;
        return Err(Bail);
    }
    let seg = c.word(g::MAP_GFX_SEGMENT);
    let seed = c.code_word(0x65b4);
    // The rule ([`ecology::grow`]) over the cells as the bus serves them.
    let grown = {
        let m = &*c.m;
        ecology::grow(|o| m.hw.peek(m.cpu.phys(seg, o)), seed)
    };
    let bp = grown.grown.len() as u16;
    let mode = c.map_view().mode;
    // The original's path: 4 a seed step (1 more with the taps), 8 a
    // cell looked at (5 more when it grows), then the end.
    let n = pre + 4 + 4 * ecology::GROW_STEPS + grown.taps + 8 * grown.looked + 5 * bp as u32
        + 3 + if bp == 0 { 1 } else { 2 + if mode & 0x80 != 0 { 2 } else { 1 } };
    if n > 300_000 {
        c.m.cpu.ip = at;
        return Err(Bail);
    }
    let (writes, si) = (grown.grown, grown.seed);
    let ax = (grown.last_kind as u16) << 8 | grown.last as u16;
    let di = grown.after;
    c.run(at, n)?;
    ecology::count(c.m, 1, writes.len() as u64, 0);
    super::rule_paths::hit(c.m, "ecology: day grown", true);
    super::rule_paths::hit_n(c.m, "ecology: cell grown", writes.len() as u64);
    c.set_sreg(ES, seg);
    for (p, v) in writes {
        c.m.cpu.write8(&mut c.m.hw, ES, p, v);
    }
    c.set_reg(AX, ax);
    c.set_reg(DI, di);
    c.set_reg(SI, si);
    c.set_reg(CX, 0);
    c.set_reg(BP, bp);
    c.set_word_in(pc::cpu::CS, 0x65b4, si);
    c.or(W, bp, bp);
    if bp != 0 {
        c.cmp(B, mode as u16, 0);
        if mode & 0x80 != 0 {
            let v = c.map_view().changes;
            let v = c.inc(B, v as u16);
            c.update_map_view(|t| t.changes = v as u8);
        }
    }
    c.ret()
}

/// `sub_59c1`: with the map point up ([4723h]): below 98h it moves by
/// (DI, CX), kept 5 inside 0..8Ch, 0..18h ([11C1h], [11C3h]; drawn
/// before and after by [`toggle_drag_frame`]); from 98h down
/// [`map_point_moved`].
pub fn move_map_point(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x59c1)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::CURSOR_PLAIN);
    if k == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    let bx = c.reg(BX);
    if bx >= 0x98 {
        c.run(start, 4)?;
        return map_point_moved(c.m, 0x599f);
    }
    c.run(start, 5)?;
    c.call(entry::TOGGLE_DRAG_FRAME, 0x59d1)?;
    let (di, cx) = (c.reg(DI), c.reg(CX));
    let (x, y) = (c.travel().kept[0], c.travel().kept[1]);
    let clamp = |v: u16, lim: u16, d: u16| -> (u16, u32) {
        let a = v.wrapping_add(d).wrapping_sub(5);
        if a < lim {
            (d, 0)
        } else if (a as i16) < lim as i16 {
            (d.wrapping_sub(a), 2)
        } else {
            (d.wrapping_sub(a.wrapping_sub(lim)), 3)
        }
    };
    let (d1, e1) = clamp(x, 0x8c, di);
    let (d2, e2) = clamp(y, 0x18, cx);
    c.run(0x59d1, 6 + e1 + 6 + e2 + 2)?;
    c.set_reg(SI, 0x11c1);
    c.set_reg(DI, d1);
    let nx = x.wrapping_add(d1);
    c.update_travel(|t| t.kept[0] = nx);
    // AX: the y overshoot as the clamp computed it.
    let a = y.wrapping_add(cx).wrapping_sub(5);
    let overshoot = if e2 == 3 { a.wrapping_sub(0x18) } else { a };
    c.set_reg(CX, d2);
    c.set_reg(AX, overshoot);
    let ny = pure::add(W, y, d2);
    c.update_travel(|t| t.kept[1] = ny);
    toggle_drag_frame(c.m, 0x5982)
}

/// `loc_05206`: a step from (DX, BX) along the heading `heading_for_move`
/// sets: the `direction_step` (DX, BX) scaled by the row factor
/// [4880h + 2|BX|] / 20h; the across part plus the fraction [11CCh] carried
/// (above 1FFh it divides the along part instead), its whole part added
/// to BX, the along part to DX; past the pole (BX + 60h from C0h) the
/// heading [11C7h] and DX turn by 80h / 8000h. Bails before a division
/// that would fault.
pub fn heading_step(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5206)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::HEADING_FOR_MOVE, 0x5209)?;
    let (bx0, dx0) = (c.reg(BX), c.reg(DX));
    let neg = bx0 & 0x4000 != 0;
    c.run(0x5209, 7 + neg as u32)?;
    let h = c.travel().heading;
    c.set_reg8(r8::AL, h);
    c.push(dx0);
    c.push(bx0);
    let mut b = pure::shl1(W, bx0, 1);
    if neg {
        b = pure::neg(W, b);
    }
    c.set_reg(BX, b);
    let bp = c.word(b.wrapping_add(0x4880));
    c.set_reg(BP, bp);
    let (step_x, step_y) = step_for_direction(&mut c, 0x521b)?;
    let (bp, dx, bx) = (c.reg(BP), step_x, step_y);
    let fits = |q: i32| (-0x7fff..=0x7fff).contains(&q);
    let q1 = (bp as i16 as i32) * (dx as i16 as i32) / 0x20;
    let q2 = (bx as i16 as i32) * (bp as i16 as i32) / 0x20;
    if !fits(q1) || !fits(q2) {
        c.m.cpu.ip = 0x521b;
        return Err(Bail);
    }
    let (q1, q2) = (q1 as u16, q2 as u16);
    let neg2 = q2 & 0x8000 != 0;
    let frac = c.travel().carry;
    let s = (if neg2 { q2.wrapping_neg() } else { q2 }).wrapping_add(frac);
    let big = s >> 8 > 1;
    if big {
        let q3 = ((q1 as i16 as i32) << 8) / (s as i16 as i32);
        if !fits(q3) {
            c.m.cpu.ip = 0x521b;
            return Err(Bail);
        }
    }
    let ax = if big { 0x100 } else { s };
    let mut v = (ax >> 8) as u8 as i8 as i16 as u16;
    if neg2 {
        v = v.wrapping_neg();
    }
    let t = bx0.wrapping_add(v).wrapping_add(0x60);
    let pole = t >= 0xc0;
    c.run(0x521b, 14 + neg2 as u32 + if big { 9 } else { 0 } + 5 + neg2 as u32 + 8 + if pole { 2 } else { 0 } + 1)?;
    c.set_reg(CX, 0x20);
    c.set_reg(AX, bp);
    c.m.cpu.mul_div(&mut c.m.hw, W, 5, dx as u32); // imul dx
    c.m.cpu.mul_div(&mut c.m.hw, W, 7, 0x20); // idiv cx
    let a = c.reg(AX);
    c.set_reg(AX, bx);
    c.set_reg(BX, a);
    c.m.cpu.mul_div(&mut c.m.hw, W, 5, bp as u32); // imul bp
    c.m.cpu.mul_div(&mut c.m.hw, W, 7, 0x20); // idiv cx
    c.set_reg(DX, q1);
    c.set_reg(BX, q2);
    let mut a = q2;
    if neg2 {
        a = pure::neg(W, q2);
    }
    let a = pure::add(W, a, frac);
    c.set_reg(AX, a);
    if big {
        c.set_reg(CX, s);
        let hi = if q1 & 0x8000 != 0 { 0xff00 } else { 0 };
        c.set_reg(DX, hi | q1 >> 8);
        c.set_reg(AX, q1 << 8);
        c.m.cpu.mul_div(&mut c.m.hw, W, 7, s as u32); // idiv cx
        let q3 = c.reg(AX);
        c.set_reg(DX, q3);
        c.set_reg(AX, 0x100);
    }
    c.update_travel(|t| t.carry = t.carry & 0xff00 | ax & 0xff);
    c.set_reg(AX, (ax >> 8) as u8 as i8 as i16 as u16);
    if neg2 {
        c.set_reg(AX, v);
    }
    let pb = c.pop();
    let nb = pure::add(W, pb, v);
    c.set_reg(BX, nb);
    let pa = c.pop();
    let d = c.reg(DX);
    let mut nd = pure::add(W, d, pa);
    c.set_reg(AX, pa);
    let t = pure::add(W, nb, 0x60);
    c.set_reg(AX, t);
    if pole {
        let h = c.travel().heading;
        let h = pure::add(B, h as u16, 0x80);
        c.update_travel(|t| t.heading = h as u8);
        nd = pure::add(W, nd, 0x8000);
    }
    c.set_reg(DX, nd);
    c.ret()
}

/// `sub_5a56`: into the map view. Already in it ([46EBh] bit 7): its
/// redraw (`map_view_redraw`). Else the screen set up (`loc_0d2bd`,
/// `loc_04aca`, `loc_0b930`, palette 6B34h, 1482h to 46E3h, `loc_05b69`,
/// the portrait), [46EBh] 80h, the music, the redraw installed as the
/// frame handler [46EDh] and run, `loc_0d792` and the buttons 1CCAh.
pub fn enter_map_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5a56)?;
    let mut c = Ctx::new(m);
    let v = c.map_view().mode;
    if v & 0x80 != 0 {
        return map_view_redraw(&mut c, start, 2, |c| c.cmp(B, v as u16, 0));
    }
    c.run(start, 3)?;
    c.call(entry::LEAVE_SCREENS, 0x5a60)?;
    c.run(0x5a60, 1)?;
    c.call(entry::HOLD_TRAVEL, 0x5a63)?;
    c.run(0x5a63, 1)?;
    c.call(entry::REMOVE_GLOBE_FRAME_TASKS, 0x5a66)?;
    c.run(0x5a66, 3)?;
    tasks::add_task(&mut c, entry::ANIMATE_MAP_SPRITES, 0x0f, 0x5a6f)?;
    c.run(0x5a6f, 3)?;
    video::copy_rect_to(&mut c, 0x1482, 0x46e3, 0x5a78)?;
    c.run(0x5a78, 1)?;
    c.call(entry::FRAME_VIEW, 0x5a7b)?;
    c.run(0x5a7b, 1)?;
    c.call(entry::UI_DRAW_HEAD_AND_SHOULDERS, 0x5a7e)?;
    c.run(0x5a7e, 2)?;
    c.update_map_view(|t| t.mode = 0x80);
    c.call(entry::PICK_MUSIC, 0x5a86)?;
    c.run(0x5a86, 4)?;
    c.set_word(g::DRAW_ORDER_PICKER, 0xc835);
    c.set_reg(AX, 0x5a9a);
    c.update_map_view(|t| t.redraw = 0x5a9a);
    c.call(entry::UI_MAIN_VIEW_MAP_INTERFACE, 0x5a94)?;
    c.run(0x5a94, 1)?;
    c.call(entry::FRIEZE_SIDES_MAP, 0x5a97)?;
    super::screens::set_buttons(&mut c, 0x5a97, 3, |c| c.set_reg(SI, 0x1cca))
}

/// From `loc_05a9a` (after `pre` instructions from `at` with `ops`): the
/// map view redrawn with [46EBh] 80h meanwhile (`loc_05b8d`, `loc_0b6c3`,
/// the shown locations, the troop marker, [3CBEh] 0, `loc_06715`, the
/// place 46E3h, `loc_0878c`; `loc_05406` for its bit 40h), the click
/// handler 1A9Eh, [0DC58h] = 46E3h.
fn map_view_redraw(c: &mut Ctx, at: u16, pre: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    c.run(at, pre + 1)?;
    ops(c);
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x5a9d)?;
    c.run(0x5a9d, 1)?;
    c.call(entry::COPY_VIEW_TO_BOTH_RECTS, 0x5aa0)?;
    c.run(0x5aa0, 4)?;
    let old = c.map_view().mode;
    c.update_map_view(|t| t.mode = 0x80);
    let ax = c.reg(AX) & 0xff00 | old as u16;
    c.set_reg(AX, ax);
    c.push(ax);
    c.call(entry::DRAW_ZOOMED_GLOBE, 0x5aaa)?;
    for (to, ret) in [(0xc13bu16, 0x5aadu16), (0x5dce, 0x5ab0), (0x6314, 0x5ab3), (0xc412, 0x5ab6)] {
        c.run(ret - 3, 1)?;
        c.call(to, ret)?;
    }
    c.run(0x5ab6, 2)?;
    c.set_word(g::PARTICLES, 0);
    c.call(entry::REFRESH_ALL_TROOPS, 0x5abf)?;
    c.run(0x5abf, 2)?;
    saves::redraw_rect(c, 0x46e3, 0x5ac5)?;
    c.run(0x5ac5, 1)?;
    c.call(entry::MAP_PANEL_BUTTONS, 0x5ac8)?;
    let ax = c.word_in(pc::cpu::SS, c.reg(pc::cpu::SP));
    let bit = ax & 0x40 != 0;
    c.run(0x5ac8, if bit { 5 } else { 6 })?;
    let ax = c.pop();
    c.set_reg(AX, ax);
    c.update_map_view(|t| t.mode = ax as u8);
    let a = c.and(B, ax & 0xff, 0x40);
    c.set_reg(AX, ax & 0xff00 | a);
    if bit {
        c.call(entry::CENTER_MAP_AND_OPEN_PLACE_VIEW, 0x5ad3)?;
        c.run(0x5ad3, 2)?;
    }
    screens::set_click(c, 0x1a9e, 0x5ad9)?;
    c.run(0x5ad9, 4)?;
    c.set_reg(SI, 0x46e3);
    c.set_word(g::MOUSE_RECT, 0x46e3);
    c.ret()
}

/// `loc_08acc`: with bit 10h of [47DEh], the count AL for the phrase BP
/// noted by [`set_sentence_voice_part`]: CFh up to 8; 55h and 61h less 1, up to 4;
/// 44h in mode 1 less 1, up to 8. BX kept.
pub fn note_phrase_count(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8acc)?;
    let mut c = Ctx::new(m);
    let saved = c.m.cpu.flags();
    let (n, _) = phrase_count_walk(&mut c, false);
    c.m.cpu.set_flags(saved);
    c.run(start, n)?;
    let (_, call) = phrase_count_walk(&mut c, true);
    if let Some(call) = call {
        if call {
            c.call(entry::SET_SENTENCE_VOICE_PART, 0x8ac1)?;
            c.run(0x8ac1, 2)?;
        }
        let b = c.pop();
        c.set_reg(BX, b);
    }
    c.ret()
}

/// The code of `loc_08acc` up to its call or its end (with `write`, its
/// registers and push too).
fn phrase_count_walk(c: &mut Ctx, write: bool) -> (u32, Option<bool>) {
    let t = c.sentence().entry_flags as u8;
    c.test(B, t as u16, 0x10);
    if t & 0x10 == 0 {
        return (3, None);
    }
    let bx = c.reg(BX);
    if write {
        c.push(bx);
    }
    let bp = c.reg(BP);
    let mut ax = c.reg(AX);
    let mut bh = (bx >> 8) as u8;
    let mut n = 4u32;
    let mut lim = None;
    for (k, l) in [(0xcfu16, 8u8), (0x55, 4), (0x61, 4), (0x44, 8)] {
        n += 2;
        c.cmp(W, bp, k);
        if bp == k {
            lim = Some((k, l));
            break;
        }
    }
    let call = match lim {
        None => false,
        Some((k, l)) => {
            let mut go = true;
            if k == 0x44 {
                n += 4;
                let v = c.and(B, t as u16, 0x0f);
                bh = v as u8;
                c.cmp(B, v, 1);
                go = v == 1;
            }
            if go {
                if k != 0xcf {
                    n += 1;
                    ax = c.dec(W, ax);
                }
                n += 2;
                c.cmp(B, ax & 0xff, l as u16);
                if (ax as u8) > l {
                    n += 2;
                    ax = ax & 0xff00 | l as u16;
                }
            }
            go
        }
    };
    if write {
        c.set_reg(AX, ax);
        c.set_reg(BX, (bh as u16) << 8 | bx & 0xff);
    }
    (n + if call { 1 } else { 2 }, Some(call))
}

/// `ui_main_view_map_interface`: the map view's redraw (the frame
/// handler [`enter_map_view`] installs).
pub fn ui_main_view_map_interface(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5a9a)?;
    let mut c = Ctx::new(m);
    map_view_redraw(&mut c, start, 0, |_| {})
}

/// `loc_08a3b`: with bit 10h of [47DEh], the phrase AX checked against
/// the room [477Fh]: by its range for the room (8Bh: from 108h; 84h:
/// 48h, 49h..4Bh, 18h..23h above it; 83h / 8Ch: E8h..EEh; 86h..88h with
/// [47DEh] mode 1: D1h..D7h; 85h, mode 1: 74h as 1, else 0; 89h:
/// DAh..E1h) rebased and noted by [`set_sentence_voice_part`]. BX kept.
pub fn check_room_phrase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8a3b)?;
    let mut c = Ctx::new(m);
    let saved = c.m.cpu.flags();
    let (n, _) = room_phrase_walk(&mut c, false);
    c.m.cpu.set_flags(saved);
    c.run(start, n)?;
    let (_, call) = room_phrase_walk(&mut c, true);
    match call {
        None => c.ret(),
        Some(false) => {
            let b = c.pop();
            c.set_reg(BX, b);
            c.ret()
        }
        Some(true) => {
            c.call(entry::SET_SENTENCE_VOICE_PART, 0x8ac1)?;
            c.run(0x8ac1, 2)?;
            let b = c.pop();
            c.set_reg(BX, b);
            c.ret()
        }
    }
}

/// The code of `loc_08a3b` up to its call (with `write`, its registers
/// and push too): its count, and whether it pushed and calls.
fn room_phrase_walk(c: &mut Ctx, write: bool) -> (u32, Option<bool>) {
    let t = c.sentence().entry_flags as u8;
    c.test(B, t as u16, 0x10);
    if t & 0x10 == 0 {
        return (3, None);
    }
    let bx0 = c.reg(BX);
    if write {
        c.push(bx0);
    }
    let bh = c.phrase().code;
    let mut bl = bx0 as u8;
    let mut ax = c.reg(AX);
    // test, jne, push, mov bh; cmp bh, 8Bh, jne.
    let mut n = 6u32;
    let mode = |c: &mut Ctx, bl: &mut u8| {
        let m = c.sentence().entry_flags as u8;
        let v = c.and(B, m as u16, 0x0f);
        *bl = v as u8;
        c.cmp(B, v, 1);
        v == 1
    };
    // `cmp al, k` / `cmp ax, k` then `jae` over the call.
    let below = |c: &mut Ctx, ax: u16, wide: bool, k: u16| {
        if wide {
            c.cmp(W, ax, k);
            ax < k
        } else {
            c.cmp(B, ax & 0xff, k);
            ((ax & 0xff) as u16) < k
        }
    };
    c.cmp(B, bh as u16, 0x8b);
    let call = if bh == 0x8b {
        n += 2;
        ax = c.sub(W, ax, 0x108);
        true
    } else {
        n += 2;
        c.cmp(B, bh as u16, 0x84);
        if bh == 0x84 {
            n += 2;
            ax = c.sub(W, ax, 0x48);
            if ax == 0 {
                true
            } else {
                n += 3;
                ax = c.dec(W, ax);
                c.cmp(B, ax & 0xff, 3);
                if (ax as u8) < 3 {
                    true
                } else {
                    n += 4;
                    ax = c.sub(W, ax, 0xffcf);
                    below(c, ax, true, 0xc)
                }
            }
        } else {
            n += 2;
            c.cmp(B, bh as u16, 0x83);
            let hit = if bh == 0x83 {
                n += 1;
                true
            } else {
                n += 2;
                c.cmp(B, bh as u16, 0x8c);
                bh == 0x8c
            };
            if hit {
                n += 4;
                ax = c.sub(W, ax, 0xe8);
                below(c, ax, false, 7)
            } else {
                n += 4;
                bl = c.sub(B, bh as u16, 0x86) as u8;
                c.cmp(B, bl as u16, 3);
                if bl < 3 {
                    n += 4;
                    if !mode(c, &mut bl) {
                        false
                    } else {
                        n += 4;
                        ax = c.sub(W, ax, 0xd1);
                        below(c, ax, false, 7)
                    }
                } else {
                    n += 2;
                    c.cmp(B, bh as u16, 0x85);
                    if bh == 0x85 {
                        n += 4;
                        if !mode(c, &mut bl) {
                            false
                        } else {
                            n += 3;
                            c.cmp(W, ax, 0x74);
                            let eq = ax == 0x74;
                            ax &= 0xff00;
                            if eq {
                                n += 2;
                                ax = c.inc(W, ax);
                            }
                            true
                        }
                    } else {
                        n += 2;
                        c.cmp(B, bh as u16, 0x89);
                        if bh != 0x89 {
                            false
                        } else {
                            n += 3;
                            ax = c.sub(W, ax, 0xda);
                            below(c, ax, false, 8)
                        }
                    }
                }
            }
        }
    };
    if write {
        c.set_reg(AX, ax);
        c.set_reg(BX, (bh as u16) << 8 | bl as u16);
    }
    (n + if call { 1 } else { 2 }, Some(call))
}

/// `loc_05f25`: the caption box for a text CX wide around (DX, BL):
/// at SI (left = DX + 0Fh, less 82h from D2h; top = BL - CX / 2 kept in
/// 4..94h - CX; right + 6Ah; bottom + CX), [0DBE0h] = SI; its frame
/// corner (DX, BL) - 0Ah at 0D816h; then drawn in colour 6
/// ([`redraw_panel_box`]).
pub fn caption_box(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5f25)?;
    let mut c = Ctx::new(m);
    let (bx0, dx0, cx, si) = (c.reg(BX) & 0xff, c.reg(DX), c.reg(CX), c.reg(SI));
    let half = cx >> 1;
    let b1 = bx0.wrapping_sub(half);
    let lo = (b1 as i16) < 4;
    let b2 = if lo { 4 } else { b1 };
    let lim = 0x94u16.wrapping_sub(cx);
    let hi = !((b2 as i16) < (lim as i16));
    let b3 = if hi { lim } else { b2 };
    let d1 = dx0.wrapping_add(0x0f);
    let wrap = !((d1 as i16) < 0xd2);
    c.run(start, 8 + lo as u32 + 4 + hi as u32 + 3 + wrap as u32 + 17)?;
    c.set_reg(BX, bx0);
    c.push(bx0);
    c.push(dx0);
    let a = pure::shr1(W, cx, 1);
    c.set_reg(AX, a);
    let b = pure::sub(W, bx0, a);
    let a = pure::sub(W, 0x94, cx);
    c.set_reg(AX, a);
    let mut d = pure::add(W, dx0, 0x0f);
    if wrap {
        d = pure::sub(W, d, 0x82);
    }
    let _ = b;
    c.set_word(si, d);
    c.set_word(si.wrapping_add(2), b3);
    let d2 = pure::add(W, d, 0x6a);
    c.set_word(si.wrapping_add(4), d2);
    let b4 = pure::add(W, b3, cx);
    c.set_word(si.wrapping_add(6), b4);
    c.set_word(g::SPRITE_LIST, si);
    let dx = c.pop();
    let bx = c.pop();
    c.set_reg(AX, 0x0a);
    let dx = pure::sub(W, dx, 0x0a);
    let bx = pure::sub(W, bx, 0x0a);
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    c.set_reg(DI, 0xd816);
    c.set_word(g::COMM_STEP, dx);
    c.set_word(g::SPAN_ROW, bx);
    c.set_reg8(r8::AL, 6);
    super::gfx::redraw_panel_box(c.m, 0x7b0f)
}

/// `loc_05d6d`: [46ECh] 0; outside the map views ([46EBh] 0) nothing;
/// in one (positive) `loc_0dbb2` and its own redraw [46EDh]
/// ([`ui_main_view_map_interface`], `redraw_map_frame`); in the map view proper
/// (bit 7) its redraw with [46EBh] 80h meanwhile (`loc_05b8d`,
/// `loc_0b6c3`, the shown locations, the troop marker, [3CBEh] 0,
/// `loc_06715`, the place 46E3h, the troop [46EFh]'s location marked,
/// `loc_01c18`; `loc_0542f` for bit 40h), the map resource opened last.
pub fn refresh_map_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5d6d)?;
    let mut c = Ctx::new(m);
    let v = c.map_view().mode;
    if v == 0 {
        c.run(start, 5)?;
        c.update_map_view(|t| t.changes = 0);
        return c.ret();
    }
    if v & 0x80 == 0 {
        c.run(start, 5)?;
        c.update_map_view(|t| t.changes = 0);
        c.call(entry::CALL_RESTORE_CURSOR, 0x5d7e)?;
        c.run(0x5d7e, 1)?;
        let redraw = c.map_view().redraw;
        return c.jump(redraw);
    }
    c.run(start, 4)?;
    c.update_map_view(|t| t.changes = 0);
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x5d85)?;
    c.run(0x5d85, 1)?;
    c.call(entry::CALL_RESTORE_CURSOR, 0x5d88)?;
    c.run(0x5d88, 1)?;
    c.call(entry::COPY_VIEW_TO_BOTH_RECTS, 0x5d8b)?;
    c.run(0x5d8b, 5)?;
    let old = c.map_view().mode;
    c.update_map_view(|t| t.mode = 0x80);
    let ax = c.reg(AX) & 0xff00 | old as u16;
    c.set_reg(AX, ax);
    c.push(ax);
    let t = c.map_selection().selected;
    c.push(t);
    c.call(entry::DRAW_ZOOMED_GLOBE, 0x5d99)?;
    for (to, ret) in [(0xc13bu16, 0x5d9cu16), (0x5dce, 0x5d9f), (0x6314, 0x5da2), (0xc412, 0x5da5)] {
        c.run(ret - 3, 1)?;
        c.call(to, ret)?;
    }
    c.run(0x5da5, 2)?;
    c.set_word(g::PARTICLES, 0);
    c.call(entry::REFRESH_ALL_TROOPS, 0x5dae)?;
    c.run(0x5dae, 2)?;
    saves::redraw_rect(&mut c, 0x46e3, 0x5db4)?;
    let si = c.word_in(SS, c.reg(SP));
    c.run(0x5db4, 3 + if si != 0 { 1 } else { 1 })?;
    let si = c.pop();
    c.set_reg(SI, si);
    if si != 0 {
        c.call(entry::MARK_TROOP_LOCATION, 0x5dbc)?;
        c.run(0x5dbc, 1)?;
    }
    c.call(entry::REFRESH_MAP_OVERLAYS, 0x5dbf)?;
    let ax = c.word_in(SS, c.reg(SP));
    let bit = ax & 0x40 != 0;
    c.run(0x5dbf, if bit { 5 } else { 5 })?;
    let ax = c.pop();
    c.update_map_view(|t| t.mode = ax as u8);
    let a = pure::and(B, ax & 0xff, 0x40);
    c.set_reg(AX, ax & 0xff00 | a);
    if bit {
        c.call(entry::REOPEN_PLACE_VIEW, 0x5dca)?;
        c.run(0x5dca, 1)?;
    }
    super::resources::open_onmap_resource(c.m, 0xc13b)
}

/// `loc_0813e`: the route lines of the troop SI on the map: its points
/// (`add_point_entry` into a list on the stack, after `shown_troop`):
/// its own place (+6, +8), then its target location's (record +4), or
/// for the troop 8E0h every location of the list 4718h; each pair joined
/// by a line in colour 0Ch (far [3901h], clipped to 46E3h); across the
/// map's seam (x apart by 50h or more, against the move's sign) drawn
/// from the side's end, 190h past it. Bails unless SS = DS.
pub fn route_lines(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x813e)?;
    let mut c = Ctx::new(m);
    if c.sreg(SS) != c.sreg(DS) {
        return Err(Bail);
    }
    c.run(start, 3)?;
    let sp = c.reg(SP).wrapping_sub(0x30);
    c.set_reg(SP, sp);
    c.set_reg(DI, sp);
    c.call(entry::SHOWN_TROOP, 0x8146)?;
    c.run(0x8146, 3)?;
    let si = c.reg(SI);
    let (dx, bx) = (Troop(si).x(&mut c), Troop(si).y(&mut c));
    add_point(&mut c, dx, bx, 0x814f)?;
    let si = c.reg(SI);
    c.run(0x814f, if si == 0x8e0 { 3 } else { 6 })?;
    if si == 0x8e0 {
        c.set_reg(SI, 0x4718);
        let mut at = 0x8158;
        loop {
            let si = c.reg(SI);
            let p = c.word(si);
            if p == 0 {
                c.run(at, 3)?;
                c.lods(W, DS);
                break;
            }
            c.run(at, 7)?;
            c.lods(W, DS);
            let (dx, bx) = (Location(p).x(&mut c), Location(p).y(&mut c));
            add_point(&mut c, dx, bx, 0x8168)?;
            at = 0x8168;
            c.run(at, 1)?;
            at = 0x8158;
        }
    } else {
        let p = Troop(si).location(&mut c);
        let (dx, bx) = (Location(p).x(&mut c), Location(p).y(&mut c));
        add_point(&mut c, dx, bx, 0x8176)?;
    }
    c.run(0x8176, 1)?;
    let sp = c.reg(SP);
    c.set_reg(SI, sp);
    loop {
        let si = c.reg(SI);
        let next = c.word(si.wrapping_add(6));
        if next == 0x8000 {
            c.run(0x8178, 10)?;
            for r in [DX, BX, AX] {
                let v = c.lods(W, DS);
                if r != AX {
                    c.set_reg(r, v);
                }
            }
            c.set_reg(DI, next);
            let sp = c.reg(SP).wrapping_add(0x30);
            c.set_reg(SP, sp);
            return c.ret();
        }
        // The pair: from (x, y) (first seen as x0) to (di, cx) (w0).
        let (x, y, x0) = (c.word(si), c.word(si.wrapping_add(2)), c.word(si.wrapping_add(4)));
        let s1 = si.wrapping_add(6);
        let (cy, w0) = (c.word(s1.wrapping_add(2)), c.word(s1.wrapping_add(4)));
        let dax = x0.wrapping_sub(w0);
        let dsi = x.wrapping_sub(next);
        let same = (dax ^ dsi) & 0x8000 == 0;
        let mut n = 8 + 7;
        let (left, right) = (c.map_view().rect[0], c.map_view().rect[2]);
        let mut seam = None;
        let mut chk = None;
        if !same {
            let neg = dsi & 0x8000 != 0;
            let a = if neg { dsi.wrapping_neg() } else { dsi };
            n += 5 + neg as u32;
            chk = Some((a, neg));
            if a >= 0x50 {
                n += 2;
                let inside = (x as i16) >= (left as i16) && {
                    n += 2;
                    (x as i16) < (right as i16)
                };
                if inside {
                    n += 3;
                }
                let s = if inside { dsi.wrapping_neg() } else { dsi };
                n += 4 + (s & 0x8000 == 0) as u32;
                seam = Some((inside, s));
            }
        }
        n += 4;
        c.run(0x8178, n)?;
        c.lods(W, DS);
        c.set_reg(DX, x);
        c.lods(W, DS);
        c.set_reg(BX, y);
        c.lods(W, DS);
        c.set_reg(DI, next);
        c.push(s1);
        c.set_reg(CX, cy);
        // The flags of the last step (the `xor` of the two moves, the `cmp`
        // with 50h, or the seam's `add`) pass through the driver's far call
        // (it reads none) and are not shown unread after it.
        c.set_reg(AX, dax ^ dsi);
        c.set_reg(SI, dsi);
        match (chk, seam) {
            (None, _) => {
                c.xor(W, dax, dsi);
            }
            (Some((a, _)), None) => {
                c.set_reg(AX, a);
                c.cmp(W, a, 0x50);
            }
            _ => {}
        };
        if let Some((inside, s)) = seam {
            let (mut dx, mut di, mut cx, mut bx) = (x, next, cy, y);
            if inside {
                std::mem::swap(&mut dx, &mut di);
                std::mem::swap(&mut cx, &mut bx);
            }
            c.set_reg(SI, s);
            let ax = if s & 0x8000 == 0 { 0x190u16.wrapping_neg() } else { 0x190 };
            let dx = c.add(W, dx, ax);
            c.set_reg(AX, ax);
            c.set_reg(DX, dx);
            c.set_reg(DI, di);
            c.set_reg(CX, cx);
            c.set_reg(BX, bx);
        }
        let es = c.screen_buffers().active;
        c.set_sreg(ES, es);
        c.set_reg8(r8::AL, 0x0c);
        c.set_reg(BP, 0x5555);
        c.set_reg(SI, 0x46e3);
        c.interp(0x81cc, 0x81d0)?;
        c.run(0x81d0, 2)?;
        let s = c.pop();
        c.set_reg(SI, s);
    }
}

/// `loc_04586`: the message line's subject: out of view (`in_view`) 0;
/// within 9 of a shown location (`nearest_shown_location`) that location;
/// else the direction of the map pointer [4749h] (`direction_256`, by
/// eighths: FFF0h + k, FFFFh off the eighth's middle or with no pointer); the line
/// redrawn ([`redraw_message_line`]) when that changes [46FCh].
pub fn message_subject(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4586)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    if !point_in_view(&mut c, 0x4589)? {
        c.run(0x4589, 2)?;
        c.set_reg(DI, 0);
        return subject_tail(&mut c, 0);
    }
    c.run(0x4589, 4)?;
    c.set_reg(DI, 0);
    let (place, distance) = nearest_shown(&mut c, 0xff, 0x4593)?;
    if distance < 9 {
        c.run(0x4593, 2)?;
        return subject_tail(&mut c, place);
    }
    // The pointer box and the mouse are each read where the original
    // reads them (459Bh, 45A6h, 45ACh, 45B0h): an interrupt in the
    // stretch before can move them.
    c.run(0x4593, 3)?; // cmp; jb; mov di
    c.set_reg(DI, 0xffff);
    let pointer = c.word(g::MAP_POINTER_BOX);
    if pointer == 0 {
        c.run(0x459b, 3)?; // mov dx; or; jz
        c.set_reg(DX, 0);
        return subject_tail(&mut c, 0xffff);
    }
    // The pointer's direction from the mouse.
    c.run(0x459b, 4)?; // mov dx; or; jz; add
    let middle = pointer.wrapping_add(0x0b);
    c.set_reg(DX, middle);
    let mouse_x = c.word(super::globals::MOUSE_X);
    c.run(0x45a6, 2)?; // sub; neg
    c.set_reg(DX, mouse_x.wrapping_sub(middle));
    let mouse_y = c.word(super::globals::MOUSE_Y);
    c.run(0x45ac, 1)?; // mov bx
    c.set_reg(BX, mouse_y);
    let top = c.word(g::MAP_POINTER_BOX_BOTTOM);
    c.run(0x45b0, 2)?; // sub; call
    c.set_reg(BX, mouse_y.wrapping_sub(top));
    let direction_ = math::direction_of(&mut c, 0x45b7)?;
    // By eighths, only near an eighth's middle.
    let turned = direction_.wrapping_add(3);
    let off = turned & 0x1f;
    if off >= 6 {
        c.run(0x45b7, 6)?;
        c.set_reg(AX, (off as u16) << 8 | turned as u16);
        c.set_reg(DI, 0xffff);
        return subject_tail(&mut c, 0xffff);
    }
    let eighth = (turned.rotate_left(3) & 7) as u16 | 0xfff0;
    c.run(0x45b7, 12)?;
    c.set_reg(AX, eighth);
    c.set_reg(DI, eighth);
    subject_tail(&mut c, eighth)
}

/// From 45D3h: [46FCh] = DI (`subject`); on a change the line redrawn.
fn subject_tail(c: &mut Ctx, subject: u16) -> Result<(), Bail> {
    let old = c.map_selection().subject;
    c.run(0x45d3, if old == subject { 5 } else { 4 })?;
    c.update_map_selection(|t| t.subject = subject);
    c.set_reg(AX, old);
    if old == subject {
        return c.ret();
    }
    super::story::redraw_message_line(c.m, 0x45de)
}

/// `loc_05ee4`: the caption of the map marker for the location DI
/// ([`find_marker`]): its kind (`location_map_kind`) noted in [46F7h]
/// (the same location and kind: the box just refilled,
/// [`fill_and_outline`]; else the old marks dropped first), and for a
/// marker shown (bit 7 of its y high byte) the box sized for the kind's
/// text width (11D0h table) at it ([`caption_box`]).
pub fn marker_caption(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5ee4)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let location = c.reg(DI);
    if !marker_found(&mut c, location, 0x5ee7)? {
        c.run(0x5ee7, 2)?;
        return c.ret();
    }
    c.run(0x5ee7, 3)?;
    c.set_reg(SI, 0x1668);
    let ax = map_kind_of(&mut c, 0x5eef)?;
    let (di, cur) = (c.reg(DI), c.map_selection().caption);
    let al = (ax as u8).wrapping_add(1);
    let kind = c.map_selection().caption_kind;
    let ops = |c: &mut Ctx| {
        c.set_reg(BX, ax);
        let a = pure::inc(W, ax);
        c.set_reg(AX, a);
    };
    if di == cur {
        if al == kind {
            c.run(0x5eef, 7)?;
            ops(&mut c);
            return super::gfx::fill_and_outline(c.m, 0x7b1b);
        }
        c.run(0x5eef, 7)?;
        ops(&mut c);
        c.call(entry::SAVE_REGS, 0x5f04)?;
        c.run(0x5f04, 2)?;
        c.set_byte(g::SKIP_BOX_RESTORE, 1);
        c.call(entry::DROP_MAP_MARKS, 0x5f0c)?;
        c.run(0x5f0c, 1)?;
        c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x5f0f)?;
        c.run(0x5f0f, 1)?;
        c.call(entry::RESTORE_REGS, 0x5f12)?;
    } else {
        c.run(0x5eef, 4)?;
        ops(&mut c);
    }
    let al = c.reg8(r8::AL);
    let bx = c.reg(BX);
    let cl = c.byte(bx.wrapping_add(0x11d0));
    let bp = c.reg(BP);
    let (dx, by) = (c.word_in(SS, bp.wrapping_add(2)), c.word_in(SS, bp.wrapping_add(4)));
    let shown = by & 0x8000 != 0;
    c.run(0x5f12, 7 + if shown { 0 } else { 1 })?;
    c.update_map_selection(|t| t.caption_kind = al);
    c.set_reg(CX, cl as u16);
    c.set_reg(DX, dx);
    c.set_reg(BX, by);
    if !shown {
        return c.ret();
    }
    caption_box(c.m, 0x5f25)
}

/// `loc_060ac`: the location's panel line at (DX = [1668h] + 4, BX + 0Ch)
/// in colour 9Ah: a location to show (`location_to_show`) its string 6Eh
/// and the equipment bars of its record (DI + 14h, [166Eh]); else the string
/// 4Ch and the balance gauge sprite (8Eh + (balance + 0Fh) / 32).
pub fn location_panel_line(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x60ac)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x60af)?;
    c.run(0x60af, 1)?;
    c.call(entry::FONT_SELECT_TALL_FONT, 0x60b2)?;
    c.run(0x60b2, 5)?;
    c.set_reg8(r8::CL, 0x9a);
    let y = c.reg(BX).wrapping_add(0x0c);
    c.set_reg(BX, y);
    let x = c.word(g::CAPTION_FRAME).wrapping_add(4);
    c.set_reg(DX, x);
    if !location_shown(&mut c, 0x60c1)? {
        c.run(0x60c1, 3)?;
        c.set_reg(AX, 0x6e);
        c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x60c9)?;
        c.run(0x60c9, 4)?;
        let y = c.reg(BX).wrapping_add(0x0a);
        c.set_reg(BX, y);
        let di = c.reg(DI);
        c.set_reg(SI, di.wrapping_add(0x14));
        let bp = c.word(g::CAPTION_FRAME_Y1);
        c.set_reg(BP, bp);
        return equipment_bars(c.m, 0x7e3d);
    }
    c.run(0x60c1, 3)?;
    c.set_reg(AX, 0x4c);
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x60dc)?;
    c.run(0x60dc, 5)?;
    let y = c.reg(BX).wrapping_add(6);
    c.set_reg(BX, y);
    let x = c.reg(DX).wrapping_add(0x2f);
    c.set_reg(DX, x);
    c.push(y);
    c.push(x);
    c.call(entry::LOCATION_BALANCE, 0x60e7)?;
    // The balance gauge's sprite: 8Eh + (balance + 0Fh) / 32.
    c.run(0x60e7, 8)?;
    let balance = c.reg8(r8::AL) as u16;
    c.set_reg8(r8::CL, 5);
    c.set_reg(AX, ((balance + 0x0f) >> 5) + 0x8e);
    let d = c.pop();
    c.set_reg(DX, d);
    let b = c.pop();
    c.set_reg(BX, b);
    super::draw::draw_sprite_clobbering_bx_dx(c.m, 0xc22f)
}

/// `loc_0541f`: the zoomed map view opened on the point [197Ch]: the
/// point kept in [1980h], the message subject and [479Eh] cleared; the
/// view's frame (46E3h) and its inner box (4710h) placed around the map
/// position ([`place_box_origin`]), the frame sprite 8Dh, the zoomed globe
/// drawn into the back buffer from resource 3Ah ([46EBh] 40h), the map
/// layers, a rect FBh around the point's screen place (40h by 28h,
/// clamped to the box; none when flat); the place [0DBE0h] / [0DBE2h]
/// noted, the previous box [4720h] redrawn, as the second place the
/// troop marker and its route lines, else the marker at DX, BX,
/// the screen updated, [46EBh] C0h, the clip rect, `loc_05b8d`; then
/// the mouse rect 4710h.
pub fn open_place_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x541f)?;
    let mut c = Ctx::new(m);
    place_view_at(&mut c, false)
}

/// `loc_0542f`: [`open_place_view`] on the point [1980h] as it is.
pub fn reopen_place_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x542f)?;
    let mut c = Ctx::new(m);
    place_view_at(&mut c, true)
}

/// [`open_place_view`], or from 542Fh (`from_542f`: the point [1980h]
/// as it is).
pub(super) fn place_view_at(c: &mut Ctx, from_542f: bool) -> Result<(), Bail> {
    if !from_542f {
        c.run(0x541f, 4)?;
        let (p0, p1) = (c.word(g::MAP_MARK), c.word(g::MAP_MARK_Y));
        c.push(p0);
        c.push(p1);
        let v = c.pop();
        c.set_word(g::OTHER_MARK_Y, v);
        let v = c.pop();
        c.set_word(g::OTHER_MARK, v);
    }
    c.run(0x542f, 3)?;
    c.update_map_selection(|t| t.subject = 0);
    c.update_text_box(|t| t.shown = 0);
    c.call(entry::PLACE_BOX_ORIGIN, 0x543e)?;
    c.run(0x543e, 15)?;
    c.set_reg(DI, 0x46e3);
    let dx = c.reg(DX);
    let dx = c.add(W, dx, 5);
    let bx = c.reg(BX);
    let bx = c.add(W, bx, 7);
    let (right, bottom) = (c.add(W, dx, 0xa0), c.add(W, bx, 0x59));
    c.update_map_view(|t| t.rect = [dx, bx, right, bottom]);
    let (dx, bx) = (right, bottom);
    c.set_reg(SI, 0x4710);
    let dx = c.add(W, dx, 5);
    c.set_word(g::PLACE_BOX_RIGHT, dx);
    let bx = c.add(W, bx, 0x0c);
    c.set_word(g::PLACE_BOX_BOTTOM, bx);
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x546b)?;
    c.run(0x546b, 1)?;
    c.call(entry::PLACE_BOX_ORIGIN, 0x546e)?;
    c.run(0x546e, 2)?;
    c.set_reg(AX, 0x8d);
    c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x5474)?;
    c.run(0x5474, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x5477)?;
    c.run(0x5477, 1)?;
    c.call(entry::COPY_VIEW_TO_BOTH_RECTS, 0x547a)?;
    c.run(0x547a, 3)?;
    let v = c.word(g::MAP_GFX_SEGMENT);
    c.push(v);
    resources::open_resource(c, 0x3a, 0x5484)?;
    c.run(0x5484, 1)?;
    c.call(entry::UNMARK_PENDING_REGIONS, 0x5487)?;
    c.run(0x5487, 4)?;
    let v = c.word(g::SPRITE_SHEET + 2);
    c.set_word(g::MAP_GFX_SEGMENT, v);
    c.update_map_view(|t| t.mode = 0x40);
    c.call(entry::SWAP_PROJECTION, 0x5497)?;
    c.run(0x5497, 1)?;
    c.call(entry::DRAW_ZOOMED_GLOBE, 0x549a)?;
    c.run(0x549a, 2)?;
    let v = c.pop();
    c.set_word(g::MAP_GFX_SEGMENT, v);
    c.call(entry::RECOLOUR_MAP_REGIONS, 0x54a1)?;
    for (at, to) in [(0x54a1u16, 0xc137u16), (0x54a4, 0x5dce), (0x54a7, 0x5605), (0x54aa, 0x563e)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    c.run(0x54ad, 4)?;
    c.set_word(g::OUTLINE_PATTERN, 0x5555);
    let (dx, bx) = (c.word(g::OTHER_MARK), c.word(g::OTHER_MARK_Y));
    globe::screen_point(c, dx, bx, 0x54be)?;
    // The rect around the point, clamped to the box (counted first, its
    // registers and flags undone).
    let regs = c.m.cpu.regs;
    let flags = c.m.cpu.flags();
    let (n, _) = point_rect_walk(c);
    c.m.cpu.regs = regs;
    c.m.cpu.set_flags(flags);
    c.run(0x54be, n)?;
    let (_, draw) = point_rect_walk(c);
    if draw {
        c.call(entry::DRAW_RECT_OUTLINE, 0x551d)?;
    }
    let si = 0x4710u16;
    let a = c.word(g::SPRITE_LIST);
    let second = a != 0 && a != si;
    let prev = c.word(g::PLACE_VIEW_LAST_BOX);
    c.run(0x551d, 5 + if a == 0 { 0 } else if a == si { 2 } else { 3 } + 7 + if prev != 0 { 3 } else { 0 })?;
    c.set_word(g::OUTLINE_PATTERN, 0xffff);
    c.set_reg(SI, si);
    c.set_reg(DI, 0xdbe0);
    c.cmp(W, a, 0);
    if a != 0 {
        c.cmp(W, a, si);
    }
    let di = if second { 0xdbe2 } else { 0xdbe0 };
    c.set_reg(DI, di);
    c.set_word(di, si);
    c.cmp(W, di, 0xdbe2);
    let f = c.m.cpu.flags();
    c.push(f);
    c.xor(W, 0, 0);
    c.set_word(g::PLACE_VIEW_LAST_BOX, 0);
    c.set_reg(DI, prev);
    c.or(W, prev, prev);
    if prev != 0 {
        c.set_reg(SI, prev);
        c.set_reg(DI, si);
        c.set_reg8(r8::AL, 6);
        c.call(entry::GFX_CALL_30, 0x554d)?;
    }
    let f = c.word_in(SS, c.reg(SP));
    let zf = f & 0x40 != 0;
    c.run(0x554d, 3)?;
    let f = c.pop();
    c.m.cpu.set_flags(f);
    if zf {
        c.call(entry::TROOP_MARKER, 0x5553)?;
        c.run(0x5553, 1)?;
        c.call(entry::ROUTE_LINES, 0x5556)?;
        c.run(0x5556, 1)?;
    } else {
        c.call(entry::MARKER_AT_DX_BX, 0x555b)?;
    }
    c.run(0x555b, 2)?;
    draw::draw_head_and_update_rect(c, 0x4710, 0x5561)?;
    c.run(0x5561, 1)?;
    c.call(entry::SWAP_PROJECTION, 0x5564)?;
    c.run(0x5564, 4)?;
    c.update_map_view(|t| t.mode = 0xc0);
    video::copy_rect_to(c, 0x1482, 0x46e3, 0x5572)?;
    c.run(0x5572, 1)?;
    c.call(entry::COPY_VIEW_TO_BOTH_RECTS, 0x5575)?;
    mouse_rect_4710(c)
}

/// From 54BEh: the point's rect (BX - 14h..+13h, DX - 28h..+27h)
/// clamped to the box [4710h] + 5..+A4h, [4712h] + 7..+5Fh; its count,
/// and whether it is drawn (`draw_rect_outline`, AL FBh).
fn point_rect_walk(c: &mut Ctx) -> (u32, bool) {
    let (dx0, bx0) = (c.reg(DX), c.reg(BX));
    let mut n = 8u32;
    let mut cx = bx0;
    let mut di = dx0;
    let mut bx = c.sub(W, bx0, 0x14);
    cx = c.add(W, cx, 0x13);
    let mut dx = c.sub(W, dx0, 0x28);
    di = c.add(W, di, 0x27);
    let x = c.word(g::PLACE_BOX);
    let mut ax = c.add(W, x, 5);
    // `cmp r, ax`, then `jge` (signed) or `jbe` over `mov r, ax`.
    let clamp = |c: &mut Ctx, r: &mut u16, ax: u16, low: bool, n: &mut u32| {
        c.cmp(W, *r, ax);
        *n += 2;
        let keep = if low { (*r as i16) >= (ax as i16) } else { *r <= ax };
        if !keep {
            *r = ax;
            *n += 1;
        }
    };
    clamp(c, &mut dx, ax, true, &mut n);
    clamp(c, &mut di, ax, true, &mut n);
    ax = c.add(W, ax, 0x9f);
    n += 1;
    clamp(c, &mut dx, ax, false, &mut n);
    clamp(c, &mut di, ax, false, &mut n);
    let y = c.word(g::PLACE_BOX_TOP);
    ax = c.add(W, y, 7);
    n += 2;
    clamp(c, &mut bx, ax, true, &mut n);
    clamp(c, &mut cx, ax, true, &mut n);
    ax = c.add(W, ax, 0x58);
    n += 1;
    clamp(c, &mut bx, ax, false, &mut n);
    clamp(c, &mut cx, ax, false, &mut n);
    c.set_reg(AX, ax);
    c.set_reg(BX, bx);
    c.set_reg(CX, cx);
    c.set_reg(DX, dx);
    c.set_reg(DI, di);
    c.cmp(W, bx, cx);
    n += 2;
    if bx == cx {
        return (n, false);
    }
    c.cmp(W, dx, di);
    n += 2;
    if dx == di {
        return (n, false);
    }
    c.set_reg8(r8::AL, 0xfb);
    (n + 2, true)
}

/// `loc_05575` (after the jump there): the mouse rect 4710h.
fn mouse_rect_4710(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x5575, 2)?;
    c.set_reg(SI, 0x4710);
    super::input::set_some_mouse_rect(c.m, 0xdaaa)
}

/// `loc_05575`: the mouse rect set to the zoomed map's box 4710h.
pub fn mouse_to_zoom_box(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5575)?;
    let mut c = Ctx::new(m);
    mouse_rect_4710(&mut c)
}

/// `sub_5b05`: the map list (`map_list_without_40`): empty (ZF) opens
/// the place view ([`open_place_view`]); else the mark at the map
/// position, `redraw_and_handle`, and in the zoomed view (bit 40h of
/// [46EBh]) the mouse rect back on its box.
pub fn map_list_or_zoom(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5b05)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    if map_list_with_40(&mut c, 0x5b08)? {
        c.run(0x5b08, 2)?;
        return open_place_view(c.m, 0x541f);
    }
    c.run(0x5b08, 2)?;
    c.call(entry::SET_MARK_AT_MAP_POSITION, 0x5b10)?;
    c.run(0x5b10, 1)?;
    c.call(entry::REDRAW_AND_HANDLE, 0x5b13)?;
    let v = c.map_view().mode;
    c.run(0x5b13, 3)?;
    if v & 0x40 != 0 {
        return mouse_rect_4710(&mut c);
    }
    c.ret()
}

/// `loc_0563e`: the zoomed map's legend under (DX + 6, BX + 62h) in the
/// colour F5FEh ([4725h] FEh): with no place picked ([4722h] 0) the
/// string 65h, a "-" and a "+" 41h apart from x + 53h, and the zoom
/// buttons (sprites 80h, 81h) at the box's corner; else the string 68h.
pub fn zoom_legend(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x563e)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::PLACE_VIEW_STRENGTH);
    c.run(start, 6 + if k != 0 { 2 } else { 3 })?;
    let y = c.reg(BX).wrapping_add(0x62);
    c.set_reg(BX, y);
    let dx = c.reg(DX).wrapping_add(6);
    c.set_reg(DX, dx);
    c.set_reg(CX, 0xf5fe);
    c.set_byte(g::MAP_HEADER_COLOUR, 0xfe);
    if k != 0 {
        c.set_reg(AX, 0x68);
        return super::text::font_draw_string_with_color_at_pos(c.m, 0xd194);
    }
    c.push(dx);
    c.set_reg(AX, 0x65);
    c.call(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS, 0x5659)?;
    c.run(0x5659, 5)?;
    let a = c.pop();
    let a = c.add(W, a, 0x53); // the character writer sees these flags
    c.set_reg(AX, a);
    c.update_font_pen(|t| t.at[0] = a);
    c.set_reg8(r8::AL, 0x2d);
    let to = c.word(g::FONT_DRAW);
    c.call(to, 0x5666)?;
    c.run(0x5666, 3)?;
    let v = c.font_pen().at[0];
    let v = c.add(W, v, 0x41); // the character writer sees these flags
    c.update_font_pen(|t| t.at[0] = v);
    c.set_reg8(r8::AL, 0x2b);
    let to = c.word(g::FONT_DRAW);
    c.call(to, 0x5671)?;
    c.run(0x5671, 1)?;
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x5674)?;
    c.run(0x5674, 1)?;
    c.call(entry::PLACE_BOX_ORIGIN, 0x5677)?;
    c.run(0x5677, 4)?;
    let x = c.reg(DX).wrapping_add(0x5f);
    c.set_reg(DX, x);
    let y = c.reg(BX).wrapping_add(0x63);
    c.set_reg(BX, y);
    c.set_reg(AX, 0x80);
    c.call(entry::DRAW_SPRITE, 0x5683)?;
    c.run(0x5683, 3)?;
    let x = c.reg(DX).wrapping_add(0x3c);
    c.set_reg(DX, x);
    c.set_reg(AX, 0x81);
    super::draw::draw_sprite_clobbering_bx_dx(c.m, 0xc22f)
}

/// `loc_0878c`: the map panel's buttons (UI list 20F2h, on the stack
/// segment): [47BAh] 0; its action button 40A7h, or A7h (enabled unless
/// [46FFh]) when the troop [8] is a plain one (below 20h, or [0Bh] below
/// 3, after `spare_equipment` for the place [114Eh]); bit 40h of +0Bh and
/// +12h 0 before phase 5, else cleared and 67h; the second button 62h
/// (enabled without [3CBEh]) from [1176h] 2, else 4093h, disabled for a
/// place with a troop +9 whose `loc_06906` sets CF; then installed
/// (`loc_0d338`, BX F66h) and the map resource opened.
pub fn map_panel_buttons(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x878c)?;
    let mut c = Ctx::new(m);
    let t = c.progress().place_kind;
    let b = c.progress().room;
    let plain = t != 0xff && (t < 0x20 || b < 3);
    let mut ax = 0x40a7u16;
    c.run(start, match (plain, t) { (true, ..0x20) => 9, (true, _) => 11, (false, 0xff) => 4, (false, _) => 8 })?;
    if plain {
        c.update_conversation(|t| t.pending = 0);
        c.set_reg(AX, ax);
        let di = c.reg(DI);
        c.push(di);
        let p = c.word(g::PLACE);
        troops::note_spare_equipment(&mut c, p, 0x87b2)?;
        let k = c.byte(g::LOCATION_SPARE_EQUIPMENT_1);
        c.run(0x87b2, 4 + if k == 0 { 1 } else { 0 })?;
        let d = c.pop();
        c.set_reg(DI, d);
        ax = 0xa7;
        if k == 0 {
            let h = pure::or(B, 0, 0x40);
            ax = h << 8 | 0xa7;
        }
        c.set_reg(AX, ax);
    } else {
        c.update_conversation(|t| t.pending = 0);
        c.set_reg(AX, ax);
    }
    let ph = c.progress().phase;
    let n2 = c.word(g::REACH);
    let late = ph >= 5;
    let mut n = 6 + if late { 2 } else { 0 } + 2;
    let mut chk = None;
    if n2 >= 2 {
        let e = c.word(g::PARTICLES);
        n += 4 + if e == 0 { 1 } else { 0 };
    } else {
        let di = c.word(g::PLACE);
        n += 4;
        if di != 0 {
            let tr = Location(di).first_troop(&mut c);
            n += 3;
            if tr != 0 {
                n += 1;
                chk = Some(tr);
            }
        }
    }
    c.run(0x87c0, n)?;
    c.set_reg(BP, 0x20f2);
    c.set_word_in(SS, 0x2100, ax);
    let f = c.byte_in(SS, 0x20fd);
    let f = pure::or(B, f as u16, 0x40);
    c.m.cpu.write8(&mut c.m.hw, SS, 0x20fd, f as u8);
    c.set_word_in(SS, 0x2104, 0);
    if late {
        let f = pure::and(B, f, 0xbf);
        c.m.cpu.write8(&mut c.m.hw, SS, 0x20fd, f as u8);
        c.set_word_in(SS, 0x2104, 0x67);
    }
    if n2 >= 2 {
        let e = c.word(g::PARTICLES);
        let mut a = 0x62u16;
        if e == 0 {
            let h = pure::or(B, 0, 0x40);
            a |= h << 8;
        }
        c.set_reg(AX, a);
        c.set_word_in(SS, 0x20f8, a);
    } else {
        c.set_word_in(SS, 0x20f8, 0x4093);
        let di = c.word(g::PLACE);
        c.set_reg(DI, di);
        if di != 0 {
            let tr = Location(di).first_troop(&mut c);
            c.set_reg8(r8::AL, tr);
        }
        if chk.is_some() {
            let troop_is_yours = troops::troop_is_yours(&mut c, 0x87fd)?;
            c.run(0x87fd, if troop_is_yours { 3 } else { 1 })?;
            if troop_is_yours {
                let v = c.word_in(SS, 0x20f8);
                let v = pure::and(W, v, 0xbfff);
                c.set_word_in(SS, 0x20f8, v);
            }
        }
    }
    c.run(0x8816, 2)?;
    c.set_reg(BX, 0x0f66);
    c.call(entry::INSTALL_UI_LIST_UNHIGHLIGHTED, 0x881c)?;
    c.run(0x881c, 1)?;
    super::resources::open_onmap_resource(c.m, 0xc13b)
}

/// `sub_6b34`: the animated map sprites' step, frame [46F6h] up: every
/// fourth frame all of the list [3CBEh] (count, then 11h-byte entries),
/// else just the entry [4752h]. An entry with bit 0 of +0Ch takes its
/// next frame from the script +0Dh (back at +0Fh after a 0, unless bit
/// 1 stops it there): the sprite in +8, the offset (DX, BX) by the next
/// two signed bytes, drawn by `loc_0c661`. Bails with DF set.
pub fn animate_map_sprites(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6b34)?;
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    let frame = c.map_selection().sprite_frame.wrapping_add(1);
    if frame & 3 != 0 {
        // Just the one entry.
        let di = c.word(g::TROOP_MARKER_PARTICLE);
        c.run(start, if di == 0 { 9 } else { 8 })?;
        c.update_map_selection(|t| t.sprite_frame = frame);
        c.set_reg8(r8::AL, frame & 3);
        c.set_reg(CX, 1);
        c.set_reg(DI, di);
        if di == 0 {
            return c.ret();
        }
    } else {
        // All of the list.
        let n = c.word(g::PARTICLES);
        c.run(start, 9)?;
        c.update_map_selection(|t| t.sprite_frame = frame);
        c.set_reg8(r8::AL, 0);
        c.set_reg(SI, 0x3cbe);
        c.lods(W, DS);
        c.set_reg(CX, n);
        if n == 0 {
            return c.ret();
        }
        c.set_reg(DI, 0x3cc0);
    }
    loop {
        let di = c.reg(DI);
        let fl = Particle(di).flags(&mut c);
        let mut draw = false;
        if fl & particle_flag::ANIMATED == 0 {
            c.run(0x6b55, 2)?;
        } else {
            let mut si = Particle(di).script(&mut c);
            let b = c.byte(si);
            let restart = b == 0;
            let b = if restart {
                si = Particle(di).script_start(&mut c);
                c.byte(si)
            } else {
                b
            };
            let stop = restart && fl & particle_flag::ONCE != 0;
            c.run(0x6b55, 6 + if restart { 4 } else { 0 } + if stop { 0 } else { 12 })?;
            let s0 = Particle(di).script(&mut c);
            c.set_reg(SI, s0);
            c.lods(B, DS);
            if restart {
                let s1 = Particle(di).script_start(&mut c);
                c.set_reg(SI, s1);
                c.lods(B, DS);
            }
            if !stop {
                c.set_reg(AX, b as u16);
                Particle(di).set_sprite(&mut c, b as u16);
                let d = c.lods(B, DS) as u8 as i8 as i16 as u16;
                c.set_reg(AX, d);
                c.set_reg(DX, d);
                let y = c.lods(B, DS) as u8 as i8 as i16 as u16;
                c.set_reg(AX, y);
                c.set_reg(BX, y);
                let si = c.reg(SI);
                Particle(di).set_script(&mut c, si);
                let cx = c.reg(CX);
                c.push(cx);
                c.push(di);
                draw = true;
            }
        }
        if draw {
            c.call(entry::PARTICLES_MOVE_PARTICLE, 0x6b82)?;
            c.run(0x6b82, 2)?;
            let d = c.pop();
            c.set_reg(DI, d);
            let x = c.pop();
            c.set_reg(CX, x);
        }
        let cx = c.reg(CX).wrapping_sub(1);
        c.run(0x6b84, if cx == 0 { 3 } else { 2 })?;
        let di = c.reg(DI).wrapping_add(0x11);
        c.set_reg(DI, di);
        c.set_reg(CX, cx);
        if cx == 0 {
            return c.ret();
        }
    }
}

/// `ui_click_map_buttons` (and its entries `ui_click_map_left` / right /
/// up / down with SI 146Ah, 1462h, 145Eh, 1466h): on a press (bit 0 of
/// AL), the map point moved by the step at SI: in the place view (bit 6
/// of [46EBh]) [1980h] and the view reopened from 542Fh; else [197Ch]
/// (in the map view proper its sprite list dropped first), then
/// `redraw_and_handle`.
pub fn ui_click_map_buttons(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let pre = match start {
        0x881f => Some(0x146a),
        0x8824 => Some(0x1462),
        0x8829 => Some(0x145e),
        0x882e => Some(0x1466),
        _ => None,
    };
    if pre.is_none() {
        entered(start, 0x8831)?;
    }
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    let n0 = match (start, pre) {
        (0x882e, Some(_)) => 1,
        (_, Some(_)) => 2,
        _ => 0,
    };
    if let Some(si) = pre {
        c.run(start, n0)?;
        c.set_reg(SI, si);
    }
    let al = c.reg8(r8::AL);
    if al & 1 == 0 {
        c.run(0x8831, 3)?;
        return c.ret();
    }
    // The point moved by the step at SI: the place view's or the map's.
    let mode = c.map_view().mode;
    let place_view = mode & 0x80 != 0 && mode & 0x40 != 0;
    if place_view {
        c.run(0x8831, 6 + 5)?;
    } else if mode & 0x80 != 0 {
        c.run(0x8831, 7)?;
        c.call(entry::DROP_MAP_SPRITE_LIST, 0x8846)?;
        c.run(0x8846, 4)?;
    } else {
        c.run(0x8831, 8)?;
    }
    let point = if place_view { g::OTHER_MARK } else { g::MAP_MARK };
    for at in [point, point + 2] {
        let step = c.lods(W, DS);
        let v = c.word(at).wrapping_add(step);
        c.set_word(at, v);
    }
    if place_view {
        return place_view_at(&mut c, true);
    }
    redraw_and_handle(c.m, 0x8850)
}

/// `loc_05944`: a click at (DX, BX) around the place view's box 4710h:
/// below its top band (y from [4712h] + 7, under 59h more) nothing; past
/// it the zoom toggled ([4722h]) and the view reopened from 542Fh; above
/// it (the caller's frame dropped) left of the box's x + 0Ah the map list
/// (`map_list_without_40`: none leaves and fades, else the point list
/// dropped), right of it, with a list, the map point [11C1h] redrawn by
/// the driver (far [3961h], 6Ch wide sprite AAh) and [4723h] 1.
pub fn place_view_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5944)?;
    let mut c = Ctx::new(m);
    let (bx, dx) = (c.reg(BX), c.reg(DX));
    let top = c.word(g::PLACE_BOX_TOP);
    let a = bx.wrapping_sub(top);
    let above = a < 7;
    if !above {
        let a2 = a.wrapping_sub(7);
        let past = a2 >= 0x59;
        c.run(start, if past { 9 } else { 7 })?;
        c.set_reg(AX, a2.wrapping_sub(0x59));
        if !past {
            return c.ret();
        }
        // The caller's frame dropped, the zoom toggled.
        let sp = c.reg(SP).wrapping_add(2);
        c.set_reg(SP, sp);
        let zoom = c.byte(g::PLACE_VIEW_STRENGTH);
        c.set_byte(g::PLACE_VIEW_STRENGTH, !zoom);
        return place_view_at(&mut c, true);
    }
    let left = c.word(g::PLACE_BOX);
    let right = dx.wrapping_sub(left) >= 0x0a;
    c.run(start, 10)?;
    let sp = c.reg(SP).wrapping_add(2);
    c.set_reg(SP, sp);
    c.set_reg(AX, dx.wrapping_sub(left).wrapping_sub(0x0a));
    if !right {
        let none = map_list_with_40(&mut c, 0x5966)?;
        c.run(0x5966, 2)?;
        if none {
            return super::screens::leave_and_fade(c.m, 0xd2e2);
        }
        return drop_point_list(c.m, 0x58fa);
    }
    if map_list_with_40(&mut c, 0x597b)? {
        c.run(0x597b, 2)?;
        return c.ret();
    }
    c.run(0x597b, 3)?;
    c.set_byte(g::CURSOR_PLAIN, 1);
    c.call(entry::SAVE_REGS, 0x5985)?;
    c.run(0x5985, 5)?;
    let (x, y) = (c.travel().kept[0], c.travel().kept[1]);
    c.set_reg(DX, x);
    c.set_reg(BX, y);
    c.set_reg(SI, 0xaa);
    c.set_reg(CX, 0x6c);
    let es = c.screen_buffers().screen;
    c.set_sreg(ES, es);
    c.interp(0x5997, 0x599b)?;
    c.run(0x599b, 1)?;
    c.call(entry::RESTORE_REGS, 0x599e)?;
    c.run(0x599e, 1)?;
    c.ret()
}

/// `sub_5c76`: a click on the map view: the sprite list dropped, the map
/// resource opened; clicks in the first or second box ([0DBE0h],
/// [0DBE2h]), with [46F5h], on a troop (`particle_at`) or near another
/// location go on elsewhere (not ported: bails at their jumps); else the
/// caption and the troop panel dropped, the point list dropped, and with
/// [1954h] a redraw asked, the map toggled and the panel faded.
pub fn map_view_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5c76)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::DROP_MAP_SPRITE_LIST, 0x5c79)?;
    c.run(0x5c79, 1)?;
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x5c7c)?;
    let b1 = c.word(g::SPRITE_LIST);
    c.run(0x5c7c, if b1 != 0 { 4 } else { 3 })?;
    if b1 != 0 {
        c.set_reg(DI, b1);
        if cursor::inside_rect(&mut c, 0x5c87)? {
            // The mouse over the first list: on at 5923h for the map
            // point (4710h), else at 7E97h.
            c.run(0x5c87, 4)?; // jnb; cmp; jne; jmp
            c.cmp(W, b1, 0x4710);
            return c.jump(if b1 == 0x4710 { 0x5923 } else { 0x7e97 });
        }
        c.run(0x5c87, 1)?;
    } else {
        c.set_reg(DI, 0);
    }
    let b2 = c.word(g::SPRITE_LIST_2);
    c.run(0x5c95, if b2 != 0 { 4 } else { 3 })?;
    if b2 != 0 {
        c.set_reg(DI, b2);
        if cursor::inside_rect(&mut c, 0x5ca0)? {
            c.run(0x5ca0, 2)?; // jnb; jmp
            return c.jump(0x7eb8);
        }
        c.run(0x5ca0, 1)?;
    } else {
        c.set_reg(DI, 0);
    }
    let f = c.map_selection().equipment_panel;
    if f != 0 {
        c.run(0x5ca5, 3)?;
        return super::screens::leave_and_fade(c.m, 0xd2e2);
    }
    c.run(0x5ca5, 3)?;
    if troops::your_particle_at(&mut c, 0x5cb2)? {
        c.run(0x5cb2, 2)?; // jnb; jmp
        return c.jump(entry::TROOP_CLICK);
    }
    c.run(0x5cb2, 3)?;
    let (nearest, distance) = nearest_shown(&mut c, 0x31, 0x5cbc)?;
    let cur = c.map_selection().caption;
    if distance < 0x14 && nearest != cur {
        // Near and another place than the caption's: on at 5FB0h.
        c.run(0x5cbc, 5)?; // cmp; jnb; cmp; je; jmp
        return c.jump(entry::PLACE_CLICK);
    }
    c.run(0x5cbc, if distance < 0x14 { 5 } else { 3 })?;
    c.call(entry::DROP_CAPTION, 0x5ccd)?;
    c.run(0x5ccd, 1)?;
    c.call(entry::REDRAW_DIRTY_PANEL, 0x5cd0)?;
    c.run(0x5cd0, 1)?;
    c.call(entry::DROP_POINT_LIST, 0x5cd3)?;
    let k = c.byte(g::SHOWN_TROOP);
    c.run(0x5cd3, if k != 0 { 3 } else { 3 })?;
    if k == 0 {
        return c.ret();
    }
    c.call(entry::ASK_REDRAW, 0x5cdd)?;
    c.run(0x5cdd, 1)?;
    c.call(entry::REDRAW_AND_TOGGLE, 0x5ce0)?;
    c.run(0x5ce0, 1)?;
    c.call(entry::FADE_PANEL, 0x5ce3)?;
    c.run(0x5ce3, 1)?;
    c.ret()
}

/// `sub_4f09` / `loc_04f0c`: the flight's step (from `sub_4f09` [11CAh]
/// cleared first): flying ([4727h]) and not stopped ([11CAh]), with the
/// mouse redrawn after it ([1C06h] 80h, `loc_0ca60`), every 300h ticks
/// ([4729h]) the ring of points moves (`loc_04b3b`, `loc_04a1a`,
/// `get_map_position`, `loc_04a00`, `loc_0b58b`). Not yet at the target
/// ([11C5h] +6, DI): the scene refreshed; unless it took over, the
/// marker shown ([4728h]: 1 hides it, `loc_05b5d` / `loc_049d9` when
/// set) at the position (`loc_062d6`) within D6h-131h x 0Ah-35h
/// (`loc_0c137`, `loc_0c085` 30h, `loc_0c22f`, `loc_0c07c`), and the
/// speed set (`loc_04e8e`). The landing (at the target) is not ported:
/// bails there.
pub fn flight_step(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let mut c = Ctx::new(m);
    match start {
        0x4f09 => {
            c.run(0x4f09, 1)?;
            c.call(entry::RELEASE_TRAVEL, 0x4f0c)?;
        }
        0x4f0c => {}
        _ => return Err(Bail),
    }
    let f = c.flight().flying;
    let stop = c.travel().held;
    if f == 0 || stop != 0 {
        c.run(0x4f0c, if f == 0 { 3 } else { 5 })?;
        return c.ret();
    }
    c.run(0x4f0c, 8)?;
    c.set_word(g::PICTURE_FLAGS, 0x80);
    c.set_reg(AX, 0xdbec);
    c.push(0xdbec);
    c.call(entry::HNM_DO_FRAME, 0x4f27)?;
    c.run(0x4f27, 1)?;
    let t = c.timer();
    c.set_reg(AX, t);
    let last = c.flight().last_move;
    let d = t.wrapping_sub(last);
    c.run(0x4f2a, if d < 0x300 { 4 } else { 3 })?;
    c.set_reg(AX, d);
    if d < 0x300 {
        return ret_mouse(&mut c);
    }
    c.run(0x4f34, 1)?;
    let t = c.timer();
    c.set_reg(AX, t);
    c.run(0x4f37, 2)?;
    c.update_flight(|f| f.last_move = t);
    c.call(entry::ADVANCE_FLIGHT_STEP, 0x4f3d)?;
    for (at, to) in [(0x4f3du16, 0x4a1au16), (0x4f40, 0x407e), (0x4f43, 0x4a00), (0x4f46, 0xb58b)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    let si = c.travel().target;
    let di = c.reg(DI);
    let w = c.word(si.wrapping_add(6));
    if di == w {
        c.run(0x4f49, 3)?;
        c.set_reg(SI, si);
        return super::story::flight_arrives(c.m, 0x4fb0);
    }
    c.run(0x4f49, 4)?;
    c.set_reg(SI, si);
    c.call(entry::SCENE_REFRESH, 0x4f55)?;
    let k = c.conversation().scene_count;
    if k != 0 {
        c.run(0x4f55, 3)?;
        return ret_mouse(&mut c);
    }
    let mk = c.flight().marker;
    if mk & 0x80 != 0 {
        c.run(0x4f55, 5)?;
        return flight_video_4e8e(&mut c);
    }
    c.run(0x4f55, if mk != 0 { 7 } else { 5 })?;
    if mk != 0 {
        c.update_flight(|t| t.marker = 0);
        c.call(entry::SET_MARK_AT_MAP_POSITION, 0x4f6d)?;
        c.run(0x4f6d, 1)?;
        c.call(entry::REDRAW_MAP_VIEW, 0x4f70)?;
    }
    c.run(0x4f70, 1)?;
    c.call(entry::GET_MAP_POSITION, 0x4f73)?;
    c.run(0x4f73, 1)?;
    if outside_view(&mut c, 0x4f76)? {
        c.run(0x4f76, 2)?;
        return flight_video_4e8e(&mut c);
    }
    let dx = c.reg(DX) as i16;
    let bx = c.reg(BX) as i16;
    // The checks in order, each one ending the test when it fails.
    let mut n = 1u32;
    let inside = {
        n += 2;
        if dx < 0xd6 {
            false
        } else {
            n += 2;
            if bx < 0x0a {
                false
            } else {
                n += 2;
                if dx >= 0x132 {
                    false
                } else {
                    n += 2;
                    bx < 0x36
                }
            }
        }
    };
    if !inside {
        c.run(0x4f76, n + 3)?;
        test_box(&mut c, dx, bx);
        c.update_flight(|t| t.marker = 1);
        return flight_video_4e8e(&mut c);
    }
    let stop = c.travel().held;
    if stop != 0 {
        c.run(0x4f76, n + 3)?;
        test_box(&mut c, dx, bx);
        return flight_video_4e8e(&mut c);
    }
    c.run(0x4f76, n + 5)?;
    test_box(&mut c, dx, bx);
    let b = pure::dec(W, bx as u16);
    c.set_reg(BX, b);
    let d = pure::dec(W, dx as u16);
    c.set_reg(DX, d);
    c.call(entry::LOAD_ICONES_SPRITES, 0x4fa1)?;
    c.run(0x4fa1, 2)?;
    c.set_reg(AX, 0x30);
    c.call(entry::SET_BACKBUFFER_AS_FRAME_BUFFER, 0x4fa7)?;
    c.run(0x4fa7, 1)?;
    c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x4faa)?;
    c.run(0x4faa, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x4fad)?;
    c.run(0x4fad, 1)?;
    flight_video_4e8e(&mut c)
}

/// `loc_04f78`'s compares of the marker's position DX / BX.
fn test_box(c: &mut Ctx, dx: i16, bx: i16) {
    c.cmp(W, dx as u16, 0xd6);
    if dx < 0xd6 {
        return;
    }
    c.cmp(W, bx as u16, 0x0a);
    if bx < 0x0a {
        return;
    }
    c.cmp(W, dx as u16, 0x132);
    if dx >= 0x132 {
        return;
    }
    c.cmp(W, bx as u16, 0x36);
}

/// A `ret` that may land on `draw_mouse` (DBECh, pushed by
/// `flight_step` so the mouse is redrawn on the way out).
fn ret_mouse(c: &mut Ctx) -> Result<(), Bail> {
    c.ret()?;
    if c.m.cpu.ip == 0xdbec {
        return super::mouse::draw_mouse(c.m, 0xdbec);
    }
    Ok(())
}

/// `loc_04e8e`: the flight's next video ([DC02h], `video_open`) from
/// the terrain ahead: the cells along the heading (`heading_step` six
/// times, then `loc_0b532` against one more step's, [11CCh] kept)
/// averaged, its low nibble against 8, and the video asked for
/// ([`g::HNM_VIDEO`]): with [`g::FLIGHT_VIDEO`] from 2, over flat ground
/// it is kept up to video 2, then 5, past 4 2 (also into
/// [`g::FLIGHT_VIDEO`]); over rough ground 3, past 2 4 (3 at 5). Below
/// 2, [`g::FLIGHT_VIDEO`] itself.
fn flight_video_4e8e(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x4e8e, 4)?;
    let dx = c.player().x;
    let bx = c.player().y;
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    let h = c.travel().carry;
    c.push(h);
    c.call(entry::HEADING_STEP, 0x4e9d)?;
    for at in [0x4e9du16, 0x4ea0, 0x4ea3, 0x4ea6, 0x4ea9] {
        c.run(at, 1)?;
        c.call(entry::HEADING_STEP, at + 3)?;
    }
    c.run(0x4eac, 1)?;
    c.call(entry::MAP_BYTE_AT, 0x4eaf)?;
    c.run(0x4eaf, 2)?;
    let a = c.reg(AX);
    c.push(a);
    c.call(entry::HEADING_STEP, 0x4eb3)?;
    c.run(0x4eb3, 4)?;
    let a = c.pop();
    c.set_reg(AX, a);
    let h = c.pop();
    c.update_travel(|t| t.carry = h);
    c.push(a);
    c.call(entry::MAP_BYTE_AT, 0x4ebc)?;
    c.run(0x4ebc, 2)?;
    let a = c.reg(AX);
    c.push(a);
    c.call(entry::LOCATION_AHEAD, 0x4ec0)?;
    let sp = c.reg(SP);
    let ax = c.word_in(SS, sp);
    let b1 = c.word_in(SS, sp.wrapping_add(2));
    let al = ((ax as u8).wrapping_add(b1 as u8)) >> 1;
    let flight = c.word(g::FLIGHT_VIDEO);
    let asked = c.video_state().video;
    let rough = al & 0x0f >= 8;
    let n = 8 + if flight < 2 {
        0
    } else if rough {
        4 + 3 + if asked <= 2 { 0 } else { 2 + (asked != 5) as u32 }
    } else {
        4 + 2 + if asked <= 2 { 0 } else { 3 + if asked <= 4 { 0 } else { 2 } }
    } + 3;
    c.run(0x4ec0, n)?;
    let ax = c.pop();
    let bx = c.pop();
    let s = c.add(B, ax & 0xff, bx & 0xff);
    let s = c.shr1(B, s, 1);
    c.set_reg(AX, (ax & 0xff00) | s);
    c.push(bx);
    c.set_reg(BX, flight);
    c.cmp(W, flight, 2);
    let mut out = flight;
    if flight >= 2 {
        let v = c.and(B, s, 0x0f);
        c.cmp(B, v, 8);
        c.set_reg(AX, asked);
        if rough {
            out = 3;
            c.cmp(W, asked, 2);
            if asked > 2 {
                c.cmp(W, asked, 5);
                if asked != 5 {
                    out = 4;
                }
            }
        } else {
            c.cmp(W, asked, 2);
            if asked > 2 {
                out = 5;
                c.cmp(W, asked, 4);
                if asked > 4 {
                    out = 2;
                    c.set_word(g::FLIGHT_VIDEO, 2);
                }
            }
        }
    }
    c.set_reg(BX, out);
    c.update_video_state(|t| t.video_open = out);
    let bx = c.pop();
    c.set_reg(BX, bx);
    ret_mouse(c)
}

/// `loc_064b2`: the midpoint walk of radius CX, its spans drawn by
/// `loc_064ef` (the handler at CS:64EDh); see [`circle_sim`].
pub fn circle_walk(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x64b2)?;
    let mut c = Ctx::new(m);
    let mut r = [c.reg(AX), c.reg(BX), c.reg(CX), c.reg(DX), c.reg(SI), c.reg(DI), c.reg(BP)];
    let mut label = 0x64b2u16;
    loop {
        let Ok((n, end, out, fl)) = circle_sim(label, r) else {
            c.m.cpu.ip = label;
            return Err(Bail);
        };
        c.run(label, n)?;
        let [ax, bx, cx, dx, si, di, bp] = out;
        for (reg, v) in [(AX, ax), (BX, bx), (CX, cx), (DX, dx), (SI, si), (DI, di), (BP, bp)] {
            c.set_reg(reg, v);
        }
        circle_flags(&mut c, fl);
        match end {
            Some(back) => {
                c.call(entry::SPAN_HANDLER_TWICE, back)?;
                r = [c.reg(AX), c.reg(BX), c.reg(CX), c.reg(DX), c.reg(SI), c.reg(DI), c.reg(BP)];
                label = back;
            }
            None => return c.ret(),
        }
    }
}

/// `loc_05274`: the places nearest to the place DI, by the distance
/// max(|dx| / 100h, |dy| low byte; |dy| when larger): the nearest of all
/// in [0CAh] (place [0CCh]) and per kind (distance, place): sietches
/// from 28h ([si+8]) in E2h when found (bit 7 of +0Ah), else DCh;
/// others in D0h unseen, D6h seen when the hour [2Ah] has reached their
/// +0Bh (else skipped). Then each slot's direction (`loc_05323` for DEh,
/// E4h, D8h; [11FDh] that result + DAh; then CCh, D2h).
pub fn nearest_places(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5274)?;
    let mut c = Ctx::new(m);
    c.run(0x5274, 10)?;
    let di = c.reg(DI);
    let dx = Location(di).x(&mut c);
    let bx = Location(di).y(&mut c);
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    let si = c.reg(SI);
    c.push(si);
    c.set_reg(AX, 0xffff);
    for a in [g::NEAREST_PLACE, g::NEAREST_LOW_MAPPED, g::NEAREST_LOW_UNMAPPED, g::NEAREST_HIGH_MAPPED, g::NEAREST_HIGH_UNMAPPED] {
        c.set_word(a, 0xffff);
    }
    c.set_reg(SI, 0x100);
    loop {
        let si = c.reg(SI);
        let w = c.word(si);
        if w == 0xffff {
            c.run(0x5290, 2)?;
            break;
        }
        if si == di {
            c.run(0x5290, 6)?;
            let s = pure::add(W, si, 0x1c);
            c.set_reg(SI, s);
            continue;
        }
        let px = Location(si).x(&mut c);
        let py = Location(si).y(&mut c);
        let x = px.wrapping_sub(dx);
        let y = py.wrapping_sub(bx);
        let (xneg, yneg) = (x & 0x8000 != 0, y & 0x8000 != 0);
        let xa = if xneg { x.wrapping_neg() } else { x };
        let ya = if yneg { y.wrapping_neg() } else { y };
        let cl = (xa >> 8) as u8;
        let al = ya as u8;
        let take_y = cl < al;
        let d = if take_y { ya } else { cl as u16 };
        let k8 = Location(si).kind(&mut c);
        let f = Location(si).flags(&mut c);
        let phase = c.progress().phase;
        let due = Location(si).found_from(&mut c);
        let (bp, skip, nsel) = if k8 >= 0x28 {
            if f & location_flag::UNDISCOVERED != 0 { (g::NEAREST_HIGH_UNMAPPED, false, 5u32) } else { (g::NEAREST_HIGH_MAPPED, false, 7) }
        } else if f & location_flag::UNDISCOVERED == 0 {
            (g::NEAREST_LOW_MAPPED, false, 5)
        } else if phase < due {
            (g::NEAREST_LOW_MAPPED, true, 8)
        } else {
            (g::NEAREST_LOW_UNMAPPED, false, 9)
        };
        let slot = if skip { 0 } else { c.word_in(SS, bp) };
        let better = !skip && d < slot;
        let best = c.situation().nearest.distance;
        let better2 = !skip && d < best;
        let n = 4 + 3 + xneg as u32 + 3 + yneg as u32 + 4 + take_y as u32 + nsel
            + if skip { 0 } else { 2 + 2 * better as u32 + 2 + 2 * better2 as u32 }
            + 2;
        c.run(0x5290, n)?;
        c.set_reg(CX, px);
        let mut cx = pure::sub(W, px, dx);
        if xneg {
            cx = pure::neg(W, cx);
        }
        c.set_reg(AX, py);
        let mut ax = pure::sub(W, py, bx);
        if yneg {
            ax = pure::neg(W, ax);
        }
        c.set_reg(AX, ax);
        c.set_reg(CX, (cx & 0xff00) | (cx >> 8));
        c.set_reg(CX, cx >> 8);
        if take_y {
            c.set_reg(CX, ax);
        }
        if k8 >= 0x28 {
            c.set_reg(BP, g::NEAREST_HIGH_UNMAPPED);
            if f & location_flag::UNDISCOVERED == 0 {
                c.set_reg(BP, g::NEAREST_HIGH_MAPPED);
            }
        } else {
            c.set_reg(BP, g::NEAREST_LOW_MAPPED);
            if f & location_flag::UNDISCOVERED != 0 {
                c.set_reg8(r8::AL, phase);
                if !skip {
                    c.set_reg(BP, g::NEAREST_LOW_UNMAPPED);
                }
            }
        }
        if !skip {
            if better {
                c.set_word_in(SS, bp, d);
                c.set_word_in(SS, bp.wrapping_add(2), si);
            }
            if better2 {
                c.update_situation(|t| t.nearest.distance = d);
                c.update_situation(|t| t.nearest.record = si);
            }
        }
        let s = pure::add(W, si, 0x1c);
        c.set_reg(SI, s);
    }
    c.run(0x52fb, 3)?;
    let di = c.reg(DI);
    c.push(di);
    for (bp, at, ret) in [(0xdeu16, 0x52ffu16, 0x5302u16), (0xe4, 0x5305, 0x5308), (0xd8, 0x530b, 0x530e)] {
        if at != 0x52ff {
            c.run(at - 3, 2)?;
        }
        octant_of_place(&mut c, bp, ret)?;
    }
    c.run(0x530e, 4)?;
    let ax = c.reg(AX);
    let ax = pure::add(W, ax, 0xda);
    c.set_reg(AX, ax);
    c.update_phrase_args(|t| t.slots[super::phrase_args::DIRECTION] = ax);
    octant_of_place(&mut c, 0xcc, 0x531a)?;
    c.run(0x531a, 2)?;
    octant_of_place(&mut c, 0xd2, 0x5320)?;
    c.run(0x5320, 3)?;
    let di = c.pop();
    c.set_reg(DI, di);
    let si = c.pop();
    c.set_reg(SI, si);
    c.ret()
}

/// `loc_0646f`, the circle's span handler (CS:64EDh from `loc_06447`):
/// the row BX + [0D818h] (from -5Dh to 5Dh, else nothing) of the map
/// around [0D81Ch], from `map_func` (DI, DX); the span starts DX (pushed
/// by the caller's `loc_064ef`) further, wrapped into 0..BP; then CX
/// bytes at ES:DI, each wrapping at BP: a byte whose bits 30h are 10h
/// stays, others get those bits flipped and [4739h] ORed in.
pub fn location_circle_span(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x646f)?;
    let mut c = Ctx::new(m);
    if !span_row(&mut c, 0x646f, 0x5d)? {
        return c.ret();
    }
    // The path first, from pure reads (the bytes it writes kept aside),
    // for the instruction count.
    let sp = c.reg(SP);
    let start_dx = c.word_in(SS, sp);
    let (bp, es) = (c.reg(BP), c.sreg(ES));
    let step = c.string_step(B);
    let colour = c.byte(g::CIRCLE_COLOUR);
    let count = c.reg(CX);
    if count == 0 {
        c.m.cpu.ip = 0x6485;
        return Err(Bail);
    }
    let mut di = c.reg(DI).wrapping_add(start_dx);
    let mut dx = c.reg(DX).wrapping_add(start_dx);
    let mut n = 4u32;
    let mut guard = 0;
    while dx & 0x8000 != 0 {
        di = di.wrapping_add(bp);
        dx = dx.wrapping_add(bp);
        n += 3;
        guard += 1;
        if guard > 10_000 {
            c.m.cpu.ip = 0x6485;
            return Err(Bail);
        }
    }
    let mut written: Vec<(u16, u8)> = Vec::new();
    for _ in 0..count {
        let old = match written.iter().rev().find(|&&(a, _)| a == di) {
            Some(&(_, v)) => v,
            None => c.byte_at_seg(es, di),
        };
        let bits = old & 0x30;
        let new = if bits == 0x10 { old } else { (old ^ bits) | colour };
        n += if bits == 0x10 { 5 } else { 7 };
        written.push((di, new));
        di = di.wrapping_add(step);
        dx = dx.wrapping_add(1);
        n += 4;
        if dx >= bp {
            dx = dx.wrapping_sub(bp);
            di = di.wrapping_sub(bp);
            n += 2;
        }
        n += 1;
    }
    c.run(0x6485, n + 1)?;
    // Then the work, flag-exact.
    let ax = c.pop();
    c.set_reg(AX, ax);
    let di = c.reg(DI);
    let di = pure::add(W, di, ax);
    c.set_reg(DI, di);
    let dx = c.reg(DX);
    let mut dx = pure::add(W, dx, ax);
    c.set_reg(DX, dx);
    while dx & 0x8000 != 0 {
        let di = c.reg(DI);
        let di = pure::add(W, di, bp);
        c.set_reg(DI, di);
        dx = pure::add(W, dx, bp);
        c.set_reg(DX, dx);
    }
    let mut cx = count;
    loop {
        let di = c.reg(DI);
        let al = c.byte_in(ES, di);
        let ah = pure::and(B, al as u16, 0x30);
        let mut al = al as u16;
        if ah != 0x10 {
            al = pure::xor(B, al, ah);
            al = pure::or(B, al, colour as u16);
        }
        c.set_reg(AX, (ah << 8) | al);
        c.stos(B);
        let di = c.reg(DI);
        dx = pure::inc(W, dx);
        c.set_reg(DX, dx);
        if dx >= bp {
            dx = pure::sub(W, dx, bp);
            c.set_reg(DX, dx);
            let di = pure::sub(W, di, bp);
            c.set_reg(DI, di);
        }
        cx = cx.wrapping_sub(1);
        c.set_reg(CX, cx);
        if cx == 0 {
            break;
        }
    }
    c.ret()
}

/// The start of the span handlers `loc_0646f` and `loc_0653a` (at
/// `entry`): the row BX + [0D818h] into BX; from -`limit` to `limit`,
/// DX pushed and `map_func` (at 0B58Bh) called for that row of the map
/// around [0D81Ch] (true); else nothing (false: the handler returns).
fn span_row(c: &mut Ctx, entry: u16, limit: u16) -> Result<bool, Bail> {
    let bx = c.reg(BX);
    let row = bx.wrapping_add(c.word(g::SPAN_ROW));
    let above = (row as i16) > limit as i16;
    let below = !above && (row as i16) < -(limit as i16);
    c.run(entry, if above { 4 } else if below { 6 } else { 8 })?;
    let v = c.word(g::SPAN_ROW);
    let row = c.add(W, bx, v);
    c.set_reg(BX, row);
    c.cmp(W, row, limit);
    if above {
        return Ok(false);
    }
    c.cmp(W, row, limit.wrapping_neg());
    if below {
        return Ok(false);
    }
    let dx = c.reg(DX);
    c.push(dx);
    let at = c.word(g::SPAN_CENTRE_X);
    c.set_reg(DX, at);
    c.call(entry::MAP_FUNC, entry + 0x16)?;
    Ok(true)
}

/// After `map_func` in a span handler (at `at`): the start DX the caller
/// pushed (AX) added to DI and DX, then BP added until DX is not
/// negative.
fn span_start(c: &mut Ctx, at: u16) -> Result<(), Bail> {
    let sp = c.reg(SP);
    let ax = c.word_in(SS, sp);
    let (di, dx, bp) = (c.reg(DI), c.reg(DX), c.reg(BP));
    let mut d = dx.wrapping_add(ax);
    let mut n = 4u32;
    while d & 0x8000 != 0 {
        d = d.wrapping_add(bp);
        n += 3;
        if n > 30_000 {
            c.m.cpu.ip = at;
            return Err(Bail);
        }
    }
    c.run(at, n)?;
    let ax = c.pop();
    c.set_reg(AX, ax);
    let mut di = c.add(W, di, ax);
    c.set_reg(DI, di);
    let mut dx = c.add(W, dx, ax);
    c.set_reg(DX, dx);
    while dx & 0x8000 != 0 {
        di = c.add(W, di, bp);
        c.set_reg(DI, di);
        dx = c.add(W, dx, bp);
        c.set_reg(DX, dx);
    }
    Ok(())
}

/// `loc_0653a`, the span handler of a moving record's circle (CS:64EDh
/// from `loc_06515`): as [`location_circle_span`] for rows -56h to 56h, each byte
/// at ES:DI (bits 30h not 10h) made a trail: a byte with bit 40h that
/// `loc_0409a` finds a location for (ZF) has the record SI's byte 12h
/// cleared and, for a location from 138h that `loc_05d36` accepts, bit
/// 80h of its byte 0Ah cleared and `location_raided` (registers kept by
/// `save_regs`/`restore_regs`, ES kept); then AX AND 0ECFh, AL OR 20h, and
/// for AH below 8, when [4736h] rotated left gives CF, bits 30h of AL 10h.
pub fn move_trail_span(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x653a)?;
    let mut c = Ctx::new(m);
    if !span_row(&mut c, 0x653a, 0x56)? {
        return c.ret();
    }
    if c.reg(CX) == 0 {
        c.m.cpu.ip = 0x6550;
        return Err(Bail);
    }
    span_start(&mut c, 0x6550)?;
    loop {
        let di = c.reg(DI);
        let b = c.byte_in(ES, di);
        let ab = ((b as u16) << 8) | b as u16;
        if b & 0x30 == 0x10 {
            let t = trail_count(&mut c, false, ab);
            c.run(0x655d, 6 + t)?;
            trail_test(&mut c, b, false);
            if trail_end(&mut c, false) {
                return c.ret();
            }
            continue;
        }
        if b & 0x40 == 0 {
            let t = trail_count(&mut c, true, ab);
            c.run(0x655d, 8 + t)?;
            trail_test(&mut c, b, true);
            if trail_end(&mut c, true) {
                return c.ret();
            }
            continue;
        }
        c.run(0x655d, 9)?;
        trail_test(&mut c, b, true);
        if !records::location_found(&mut c, 0x6571)? {
            let ax = c.reg(AX);
            let t = trail_count(&mut c, true, ax);
            c.run(0x6571, 1 + t)?;
            if trail_end(&mut c, true) {
                return c.ret();
            }
            continue;
        }
        c.run(0x6571, 3)?;
        let si = c.reg(SI);
        c.set_byte(si.wrapping_add(0x12), 0);
        c.call(entry::SAVE_REGS, 0x657a)?;
        c.run(0x657a, 3)?;
        let es = c.sreg(ES);
        c.push(es);
        let si = c.reg(SI);
        c.set_reg(DI, si);
        let location_skipped = location_skipped(&mut c, 0x6580)?;
        let di = c.reg(DI);
        if location_skipped {
            c.run(0x6580, 3)?;
        } else if di < 0x138 {
            c.run(0x6580, 5)?;
            c.cmp(W, di, 0x138);
        } else {
            c.run(0x6580, 5)?;
            let v = Location(di).flags(&mut c);
            let v = pure::and(B, v as u16, 0x7f);
            Location(di).set_flags(&mut c, v as u8);
            c.call(entry::LOCATION_RAIDED, 0x658f)?;
            c.run(0x658f, 2)?;
        }
        let es = c.pop();
        c.set_sreg(ES, es);
        c.call(entry::RESTORE_REGS, 0x6593)?;
        let ax = c.reg(AX);
        let t = trail_count(&mut c, true, ax);
        c.run(0x6593, t)?;
        if trail_end(&mut c, true) {
            return c.ret();
        }
    }
}

/// 655Dh-656Ch of `loc_0653a` for the byte `b`: AX = `b`:`b`, the flags
/// of `cmp al, 10h` on its bits 30h, then (`more`) of `test al, 40h`.
fn trail_test(c: &mut Ctx, b: u8, more: bool) {
    let bits = c.and(B, b as u16, 0x30);
    c.cmp(B, bits, 0x10);
    c.set_reg(AX, ((b as u16) << 8) | b as u16);
    if more {
        c.test(B, b as u16, 0x40);
    }
}

/// The instructions of `loc_0653a` from 6593h (`recolour`) or 65A7h to
/// the end of the pass (its `ret` on the last), with AX `ax` there.
fn trail_count(c: &mut Ctx, recolour: bool, ax: u16) -> u32 {
    let mut n = 0;
    if recolour {
        n += 4;
        if (ax & 0x0e00) >> 8 < 8 {
            n += 2;
            if c.byte(g::MOVE_TRAIL_PATTERN) & 0x80 != 0 {
                n += 2;
            }
        }
    }
    n += 4;
    if c.reg(DX).wrapping_add(1) >= c.reg(BP) {
        n += 2;
    }
    n += 1;
    if c.reg(CX) == 1 {
        n += 1;
    }
    n
}

/// 6593h (`recolour`) or 65A7h to the `loop` of `loc_0653a`, done; true
/// when CX reached 0.
fn trail_end(c: &mut Ctx, recolour: bool) -> bool {
    if recolour {
        let ax = c.reg(AX);
        let ax = c.and(W, ax, 0x0ecf);
        let al = c.or(B, ax & 0xff, 0x20);
        let ah = ax >> 8;
        c.set_reg(AX, (ah << 8) | al);
        c.cmp(B, ah, 8);
        if ah < 8 {
            let v = c.byte(g::MOVE_TRAIL_PATTERN);
            let v = c.rol1(B, v as u16);
            c.set_byte(g::MOVE_TRAIL_PATTERN, v as u8);
            if c.flag(CF) {
                let al = c.and(B, al, 0xcf);
                let al = c.or(B, al, 0x10);
                c.set_reg8(r8::AL, al as u8);
            }
        }
    }
    c.stos(B);
    let (di, bp) = (c.reg(DI), c.reg(BP));
    let dx = c.reg(DX);
    let dx = c.inc(W, dx);
    c.set_reg(DX, dx);
    c.cmp(W, dx, bp);
    if dx >= bp {
        let dx = c.sub(W, dx, bp);
        c.set_reg(DX, dx);
        let di = c.sub(W, di, bp);
        c.set_reg(DI, di);
    }
    let cx = c.reg(CX).wrapping_sub(1);
    c.set_reg(CX, cx);
    cx == 0
}

/// `loc_0824d` (a map click handler, BX at 807Ch and 80C3h for
/// `loc_0d323`, called through a register): the map's marks redrawn
/// ([`redraw_map_marks`]), then on at `loc_08250`
/// ([`map_click_and_resource`]).
pub fn marks_then_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x824d)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::REDRAW_MAP_MARKS, 0x8250)?;
    c.jump(entry::MAP_CLICK_AND_RESOURCE)
}

/// `loc_081ec` (a map click handler, called through a register): with
/// the on-map resource open and the click in the map's rect ([DBE2h],
/// `point_in_rect`), the place view's click (`place_view_click`) and the
/// nearest shown location ([`g::MAP_MODE`] 40h meanwhile, C0h after); a
/// location (AX below 9) picked (`pick_map_location`, CF clear) gets the
/// marks redrawn and the shown troop (`shown_troop`); for the followed
/// troop (8E0h) its note's map point copied from 4718h to
/// [`g::FOLLOWED_TROOP_PLACE`], and with one there (or for any other
/// troop) and `loc_082da` giving ZF, the troop set out, the screen popped,
/// the click handler and the map panel's buttons. A click outside, no
/// note, or NZ from `loc_082da`: `leave_and_fade` and the resource opened
/// again. Flags exact (its callers are not known).
pub fn map_click_pick(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x81ec)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x81ef)?;
    c.run(0x81ef, 2)?; // mov di; call
    let rect = c.word(g::SPRITE_LIST_2);
    c.set_reg(DI, rect);
    if !cursor::inside_rect(&mut c, 0x81f6)? {
        return leave_81ec(&mut c, 0x81f6, 2); // jnb; call
    }
    c.run(0x81f6, 2)?; // jnb; call
    c.call(entry::PLACE_VIEW_CLICK, 0x81fb)?;
    c.run(0x81fb, 3)?; // mov [46EBh]; mov al; call
    c.update_map_view(|t| t.mode = 0x40);
    let (_, distance) = nearest_shown(&mut c, 0xff, 0x8205)?;
    c.run(0x8205, 4)?; // mov [46EBh]; cmp; jnb; ret | call
    c.update_map_view(|t| t.mode = 0xc0);
    if distance >= 9 {
        return c.ret();
    }
    if !picks_done(&mut c, 0x8212)? {
        c.run(0x8212, 2)?; // jb; ret
        return c.ret();
    }
    c.run(0x8212, 2)?; // jb; call
    c.call(entry::REDRAW_MAP_MARKS, 0x8217)?;
    c.run(0x8217, 1)?;
    let troop = troops::shown_troop_record(&mut c, 0x821a)?;
    if troop.0 == 0x08e0 {
        let place = c.word(g::PICKED_LOCATIONS);
        // cmp; jnz; push si; mov si; mov di; push ds; pop es; movsw x3;
        // pop si; mov di; or; jz
        c.run(0x821a, 14)?;
        c.save(&[SI]);
        c.set_reg(SI, 0x4718);
        c.set_reg(DI, g::FOLLOWED_TROOP_PLACE);
        let ds = c.sreg(DS);
        c.push(ds);
        let v = c.pop();
        c.set_sreg(ES, v);
        c.movs(W);
        c.movs(W);
        c.movs(W);
        c.restore(&[SI]);
        c.set_reg(DI, place);
        if place == 0 {
            return leave_81ec(&mut c, 0x8246, 0);
        }
        c.run(0x8235, 1)?;
    } else {
        c.run(0x821a, 3)?; // cmp; jnz; call
    }
    c.call(entry::MOVE_TROOP_TO, 0x8238)?;
    if !c.flag(ZF) {
        return leave_81ec(&mut c, 0x8238, 2); // jnz; call
    }
    c.run(0x8238, 2)?; // jnz; call
    c.call(entry::TROOP_SET_OUT, 0x823d)?;
    c.run(0x823d, 1)?;
    c.call(entry::POP_SCREEN, 0x8240)?;
    c.run(0x8240, 1)?;
    c.call(entry::MAP_CLICK_AND_RESOURCE, 0x8243)?;
    c.run(0x8243, 1)?; // jmp
    c.jump(entry::MAP_PANEL_BUTTONS)
}

/// `loc_081ec`'s way out at 8246h: `leave_and_fade`, then the on-map
/// resource opened again (a tail jump). `n` instructions from `at` up to
/// and with the call (0 when the stretch before counted it).
fn leave_81ec(c: &mut Ctx, at: u16, n: u32) -> Result<(), Bail> {
    if n > 0 {
        c.run(at, n)?;
    } else {
        c.run(0x8246, 1)?;
    }
    c.call(entry::LEAVE_AND_FADE, 0x8249)?;
    c.run(0x8249, 1)?; // jmp
    c.jump(entry::OPEN_ONMAP_RESOURCE)
}

/// `loc_042d1` and `loc_042e9`: the map put up to choose where to go: from
/// the worm (42D1h, the intro's script loaded, `load_intro_script`) or by
/// ornithopter (42E9h: the sky as now, the frame of resource 24h,
/// [`g::FLIGHT_VIDEO`] 2). The map's menu, clicks and buttons, its view
/// from 149Ch over the player's place, the places it shows, the frame's
/// icons ([`g::GAME_FRAME`]) and the pointer's mark.
pub fn open_travel_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let mut c = Ctx::new(m);
    match start {
        0x42d1 => {
            c.run(start, 1)?;
            c.call(entry::CLOSE_DIALOGUE_TEXT, 0x42d4)?;
            c.run(0x42d4, 1)?;
            c.call(entry::LOAD_INTRO_SCRIPT, 0x42d7)?;
            c.run(0x42d7, 1 + 2)?;
        }
        0x42e9 => {
            c.run(start, 1)?;
            c.call(entry::CLOSE_DIALOGUE_TEXT, 0x42ec)?;
            c.run(0x42ec, 1)?;
            c.call(entry::SKY_IF_CHANGED, 0x42ef)?;
            c.run(0x42ef, 2)?;
            resources::open_resource(&mut c, 0x24, 0x42f5)?;
            c.run(0x42f5, 3 + 2)?;
            c.set_byte(g::GAME_FRAME, 1);
            c.set_byte(g::HEAD_ANIMATION_BLOCKED, 4);
            c.set_word(g::FLIGHT_VIDEO, 2);
        }
        _ => return Err(Bail),
    }
    c.set_reg(BP, 0x212e);
    c.call(entry::CLEAR_POINTS_RING, 0x430b)?;
    c.run(0x430b, 2)?;
    c.set_reg(BX, 0x4415);
    c.call(entry::PUSH_SCREEN, 0x4311)?;
    c.run(0x4311, 2)?;
    c.set_reg(AX, 0x1ac8);
    c.call(entry::SET_CLICK_HANDLER, 0x4317)?;
    c.run(0x4317, 1)?;
    c.call(entry::HOLD_TRAVEL, 0x431a)?;
    c.run(0x431a, 2)?;
    c.update_map_selection(|t| t.subject = 0);
    c.call(entry::SET_MARK_AT_MAP_POSITION, 0x4323)?;
    c.run(0x4323, 3)?;
    c.update_map_view(|t| t.mode = 1);
    c.set_reg(SI, 0x1cca);
    c.call(entry::SET_BUTTONS_SI, 0x432e)?;
    c.run(0x432e, 3)?;
    c.set_reg(SI, 0x149c);
    c.set_reg(DI, 0x46e3);
    c.call(entry::SET_SOME_MOUSE_RECT, 0x4337)?;
    c.run(0x4337, 1)?;
    c.call(entry::COPY_RECT_AT_SI_TO_DI, 0x433a)?;
    c.run(0x433a, 1)?;
    c.call(entry::SCENE_24, 0x433d)?;
    c.run(0x433d, 2)?;
    c.set_reg(AX, 0x2bc);
    c.call(entry::PLAY_VOICE_19, 0x4343)?;
    c.run(0x4343, 1)?;
    c.call(entry::START_MESSAGE_57, 0x4346)?;
    c.run(0x4346, 2)?;
    c.update_map_view(|t| t.redraw = 0x4377);
    c.call(entry::COPY_VIEW_TO_CLIP_RECT, 0x434f)?;
    for (at, to) in [(0x434fu16, 0xb6c3u16), (0x4352, 0xc137), (0x4355, 0x5dce)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    let framed = c.byte(g::GAME_FRAME) != 0;
    c.run(0x4358, if framed { 4 } else { 2 })?;
    if framed {
        resources::open_resource(&mut c, 0x24, 0x4365)?;
        c.run(0x4365, 2)?;
        c.set_reg(SI, 0x14c0);
        c.call(entry::DRAW_ICONS_LIST_AT_SI, 0x436b)?;
        c.run(0x436b, 1)?;
        c.call(entry::UPDATE_SCREEN_PALETTE, 0x436e)?;
    }
    c.run(0x436e, 1)?;
    c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, 0x4371)?;
    c.run(0x4371, 1)?;
    c.call(entry::PLACE_MAP_POINTER, 0x4374)?;
    c.run(0x4374, 1)?;
    c.jump(entry::FADE_PANEL)
}
