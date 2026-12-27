//! Short entries: a few instructions that set up registers (or call a
//! helper first) and go on into another routine by a jump or by falling
//! into the next one. The routine they go on to runs as its own port
//! when it has one, else in the original from there.

use super::game::{Location, Troop};
use super::characters::{CharacterAt};
use super::video;
use super::text;
use super::mouse;
use super::files;
use super::time;
use super::tasks;
use super::sprites;
use super::screens;
use super::screen;
use super::resources;
use super::panels;
use super::gfx;
use super::frame;
use super::draw;
use super::audio;
use super::math;
use super::records;
use super::story;
use super::troops;
use super::dialogue;
use super::cursor;
use super::entry;
use super::globals as g;
use super::pure;
use super::{B, Ctx, W, entered, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CX, DI, DX, SI},
    rec::Bail,
};

/// `intro_part_2` (02DE): CX 0, then `draw_stars`.
pub fn intro_part_2(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x02de)?;
    let mut c = Ctx::new(m);
    c.run(0x02de, 1)?;
    c.set_reg(CX, 0);
    c.jump(entry::DRAW_STARS)
}

/// `draw_stars` (02E0): on at 0A44h.
pub fn draw_stars(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x02e0)?;
    let mut c = Ctx::new(m);
    c.run(0x02e0, 1)?;
    c.jump(entry::DRAW_SHIP_AMONG_STARS)
}

/// `intro_load_desert_flyover_video` (06CE) and
/// `intro_desert_flight_to_sietch` (06D3): video 10h / 11h opened at
/// 06F3h.
pub fn intro_open_desert_video(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let v = match start {
        0x06ce => 0x10,
        0x06d3 => 0x11,
        _ => return Err(Bail),
    };
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(AX, v);
    c.jump(entry::INTRO_OPEN_VIDEO_LOWER)
}

/// `intro_chani_in_sietch` (0788): scene AL 7 (099Dh).
pub fn intro_chani_in_sietch(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0788)?;
    let mut c = Ctx::new(m);
    c.run(0x0788, 2)?;
    c.set_reg8(r8::AL, 7);
    c.jump(entry::HEAD_AT_THE_LEFT)
}

/// `intro_lady_jessica_2` (0771): the background 2004h (`loc_00978`),
/// then scene AL 1 (099Dh).
pub fn intro_lady_jessica_2(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0771)?;
    let mut c = Ctx::new(m);
    c.run(0x0771, 2)?;
    c.set_reg(DX, 0x2004);
    c.call(entry::INTRO_SHOW_PLACE_EMPTY, 0x0777)?;
    c.run(0x0777, 2)?;
    c.set_reg8(r8::AL, 1);
    c.jump(entry::HEAD_AT_THE_LEFT)
}

/// `intro_duke_leto` (0995): the background 200Ah (`loc_00978`), then
/// scene 0 at DX 0 (`loc_009c7`) and on at 978Eh.
pub fn intro_duke_leto(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0995)?;
    let mut c = Ctx::new(m);
    c.run(0x0995, 2)?;
    c.set_reg(DX, 0x200a);
    c.call(entry::INTRO_SHOW_PLACE_EMPTY, 0x099b)?;
    c.run(0x099b, 3)?;
    c.set_reg8(r8::AL, 0);
    c.set_reg(DX, 0);
    c.call(entry::SETUP_INTRO_TALKING_HEAD, 0x09a2)?;
    c.run(0x09a2, 1)?;
    c.jump(entry::REDRAW_DIALOGUE_SCENE)
}

/// `intro_paul_on_red_background` (07EE): sheet 30h, the sprite list
/// 1526h drawn (`loc_0c21b`), on at 0960h.
pub fn intro_paul_on_red_background(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x07ee)?;
    let mut c = Ctx::new(m);
    c.run(0x07ee, 2)?;
    resources::open_resource(&mut c, 0x30, 0x07f4)?;
    c.run(0x07f4, 2)?;
    sprites::draw_icons(&mut c, 0x1526, 0x07fa)?;
    c.run(0x07fa, 1)?;
    c.jump(entry::PAULS_HEAD)
}

/// `ui_click_room_left` (3F24): BP 4 (left), then `ui_click_move_room`.
pub fn ui_click_room_left(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x3f24)?;
    let mut c = Ctx::new(m);
    c.run(0x3f24, 1)?;
    c.set_reg(BP, 4);
    c.jump(entry::UI_CLICK_MOVE_ROOM)
}

/// `loc_0d239`: CH 2, then (D23Fh) the UI element list 1AF4h nudged toward phase CH (its +0Ah mod 3), two steps of 1 with the date and time redrawn (`fade_panel`'s helper).
pub fn step_time_panel_to_phase_2(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xd239)?;
    let mut c = Ctx::new(m);
    c.run(0xd239, 2)?;
    c.set_reg8(r8::CH, 2);
    c.jump(entry::TURN_TIME_PANEL)
}

/// `loc_0b024`: DH FFh, `loc_0b1af`, then BP AF43h into `loc_0b02c`.
pub fn book_turn_page_back(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb024)?;
    let mut c = Ctx::new(m);
    c.run(0xb024, 2)?;
    c.set_reg8(r8::DH, 0xff);
    c.call(entry::UI_DRAW_BOOK_TURNING_PAGE, 0xb029)?;
    c.run(0xb029, 1)?;
    c.set_reg(BP, 0xaf43);
    c.jump(entry::VOICE_2_AND_TRANSITION)
}

/// `loc_0b2aa`: the clock stopped (`loc_0b2b9`), then the screen BP pushed with the return B2B3h (`loc_0d323`); the save and load menus (BP 207Ah, 208Ah) come here.
pub fn stop_clock_and_push_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb2aa)?;
    let mut c = Ctx::new(m);
    c.run(0xb2aa, 1)?;
    c.call(entry::STOP_CLOCK, 0xb2ad)?;
    c.run(0xb2ad, 2)?;
    c.set_reg(BX, 0xb2b3);
    c.jump(entry::PUSH_SCREEN)
}

/// `loc_01860`: unless [11C9h], `loc_01843` then `loc_0186b`.
pub fn blink_and_toggle_map_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1860)?;
    let mut c = Ctx::new(m);
    let f = c.travel().screen_kind;
    c.run(0x1860, 3)?;
    if f != 0 {
        return c.ret();
    }
    c.call(entry::HEAD_BLINK, 0x186b)?;
    c.jump(entry::TOGGLE_MAP_SCREEN)
}

/// `loc_06acb`: the troop SI takes the job CL (`set_troop_job`) unless it
/// has it already. AL its job.
pub fn give_troop_job_unless_same(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x6acb, "give job", |w, r| { let _ = &r; super::native_jobs::set_job_check(w, r.si, Some(r.cx as u8)); Some(()) }, give_troop_job_unless_same_frame)
}

fn give_troop_job_unless_same_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6acb)?;
    let mut c = Ctx::new(m);
    let job = Troop(c.reg(SI)).job(&mut c);
    let same = job == c.reg8(r8::CL);
    c.run(start, if same { 5 } else { 4 })?;
    c.set_reg8(r8::AL, job);
    if same {
        return c.ret();
    }
    super::troops::set_job_at_6ad4(&mut c)
}

/// `loc_06c15`: by the kind of the record at SI ([si+3] low nibble), DI
/// its +4 word, CF clear: on through the table at CS:6BF5h.
pub fn troop_job_check(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6c15)?;
    let mut c = Ctx::new(m);
    c.run(0x6c15, 6)?;
    let si = c.reg(SI);
    let di = Troop(si).location(&mut c);
    c.set_reg(DI, di);
    let k = Troop(si).state(&mut c);
    c.set_reg8(r8::BL, k);
    // The kind's handler (a table jump: it could see the flags of `shl`
    // and the `clc`).
    let bx = c.shl1(W, c.reg(BX) & 0xf, 1);
    c.set_reg(BX, bx);
    c.set_flag(CF, false);
    let to = c.code_word(0x6bf5u16.wrapping_add(bx));
    c.jump(to)
}

/// `intro_somebody_in_sietch` (07C6): the background 802h at BX 1080h
/// (`loc_00981`, [12h] 100h meanwhile), then scene AL 5 (099Dh).
pub fn intro_somebody_in_sietch(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x07c6)?;
    let mut c = Ctx::new(m);
    c.run(0x07c6, 4)?;
    c.set_reg(BX, 0x1080);
    c.set_reg(DX, 0x802);
    c.update_progress(|t| t.present = 0x100);
    c.call(entry::SET_PLACE_AND_DRAW_ROOM, 0x07d5)?;
    c.run(0x07d5, 3)?;
    c.update_progress(|t| t.present = 0);
    c.set_reg8(r8::AL, 5);
    c.jump(entry::HEAD_AT_THE_LEFT)
}

/// `loc_05406`: the map's centre [4710h]/[4712h] from [11C1h]/[11C3h];
/// `loc_05beb`, `loc_05f79`, `loc_079de`, then `loc_0541f`.
pub fn center_map_and_open_place_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5406)?;
    let mut c = Ctx::new(m);
    c.run(0x5406, 5)?;
    let dx = c.travel().kept[0];
    c.set_reg(DX, dx);
    let bx = c.travel().kept[1];
    c.set_reg(BX, bx);
    c.set_word(g::PLACE_BOX, dx);
    c.set_word(g::PLACE_BOX_TOP, bx);
    c.call(entry::DROP_MAP_SPRITE_LIST, 0x5419)?;
    c.run(0x5419, 1)?;
    c.call(entry::DROP_CAPTION, 0x541c)?;
    c.run(0x541c, 1)?;
    c.call(entry::REDRAW_DIRTY_PANEL, 0x541f)?;
    c.jump(entry::OPEN_PLACE_VIEW)
}

/// `loc_0d323`: `loc_0d316`, `loc_0d338`, `loc_0d280`, then D410h.
pub fn push_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xd323)?;
    let mut c = Ctx::new(m);
    c.run(0xd323, 1)?;
    c.call(entry::ASK_REDRAW, 0xd326)?;
    c.run(0xd326, 1)?;
    c.call(entry::INSTALL_UI_LIST_UNHIGHLIGHTED, 0xd329)?;
    c.run(0xd329, 1)?;
    c.call(entry::FADE_PANEL, 0xd32c)?;
    c.run(0xd32c, 1)?;
    c.jump(entry::HIGHLIGHT_UNDER_MOUSE)
}

/// `loc_0bc81`: `loc_0ba9e`, `loc_05b5d`, the mouse hidden over A0h,4Fh
/// (`loc_0dbb2`), `loc_0bc99`, `loc_0adbe`, then 5A3Dh.
pub fn leave_globe_to_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xbc81)?;
    let mut c = Ctx::new(m);
    c.run(0xbc81, 1)?;
    c.call(entry::GLOBE_TURN_TO, 0xbc84)?;
    c.run(0xbc84, 1)?;
    c.call(entry::SET_MARK_AT_MAP_POSITION, 0xbc87)?;
    c.run(0xbc87, 3)?;
    mouse::hide_mouse_at(&mut c, 0xa0, 0x4f, 0xbc90)?;
    c.run(0xbc90, 1)?;
    c.call(entry::OPEN_BOX, 0xbc93)?;
    c.run(0xbc93, 1)?;
    c.call(entry::FADE_OUT_MUSIC, 0xbc96)?;
    c.run(0xbc96, 1)?;
    c.jump(entry::UI_TRANSITION_TO_MAP_INTERFACE)
}

/// `sub_06d8`: the music stopped (`loc_0ac14`), [46DFh] 1, sound 12h
/// (`loc_038a2`), then video 12h into the buffer + 1E0h (`loc_0ca1b`).
pub fn intro_start_video_12(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x06d8)?;
    let mut c = Ctx::new(m);
    c.run(0x06d8, 1)?;
    c.call(entry::PCM_STOP_VOC, 0x06db)?;
    c.run(0x06db, 4)?;
    c.set_reg8(r8::AL, 1);
    c.set_byte(g::SKY_PALETTE_SET, 1);
    c.set_reg8(r8::BL, 0x12);
    c.call(entry::SKY_PALETTE_WITH_TASKS, 0x06e5)?;
    c.run(0x06e5, 4)?;
    c.set_reg(AX, 0x12);
    let v = c.screen_buffers().active;
    let v = pure::add(W, v, 0x1e0);
    c.update_screen_buffers(|t| t.active = v);
    c.jump(entry::HNM_LOAD_FIRST_FRAME)
}

/// `loc_00802`: `loc_00820`, the driver's far [38BDh] (CX F0h, BX 180h),
/// [46D7h] 0, sheet 2Eh, then the sprite list 1500h (`loc_0c21b`).
pub fn intro_show_desert_sky(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0802)?;
    let mut c = Ctx::new(m);
    c.run(0x0802, 1)?;
    c.call(entry::OPEN_SKYRS_PALETTE, 0x0805)?;
    c.run(0x0805, 2)?;
    c.set_reg(CX, 0xf0);
    c.set_reg(BX, 0x180);
    c.interp(0x080b, 0x080f)?;
    c.run(0x080f, 3)?;
    c.set_byte(g::FRAME_TASKS_ACTIVE, 0);
    resources::open_resource(&mut c, 0x2e, 0x081a)?;
    c.run(0x081a, 2)?;
    c.set_reg(SI, 0x1500);
    c.jump(entry::DRAW_ICONS_LIST_AT_SI)
}

/// `intro_26_baron` (09AD): sheet 30h, the sprite list 153Ah,
/// `loc_0c412`, scene 9 at DX 52h (`loc_009c7`), on at 978Eh.
pub fn intro_26_baron(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x09ad)?;
    let mut c = Ctx::new(m);
    c.run(0x09ad, 2)?;
    resources::open_resource(&mut c, 0x30, 0x09b3)?;
    c.run(0x09b3, 2)?;
    sprites::draw_icons(&mut c, 0x153a, 0x09b9)?;
    c.run(0x09b9, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x09bc)?;
    c.run(0x09bc, 3)?;
    c.set_reg8(r8::AL, 9);
    c.set_reg(DX, 0x52);
    c.call(entry::SETUP_INTRO_TALKING_HEAD, 0x09c4)?;
    c.run(0x09c4, 1)?;
    c.jump(entry::REDRAW_DIALOGUE_SCENE)
}

/// `loc_07ba3`: `loc_0c08e`; a new SI (not [46EFh]) becomes [46F1h]
/// and is set up (`loc_079ee`, `loc_09f40`). SI kept.
pub fn select_and_open_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7ba3)?;
    let mut c = Ctx::new(m);
    c.run(0x7ba3, 1)?;
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x7ba6)?;
    let si = c.reg(SI);
    let cur = c.map_selection().selected;
    if si == cur {
        c.run(0x7ba6, 3)?;
        return c.ret();
    }
    c.run(0x7ba6, 5)?;
    c.push(si);
    c.update_map_selection(|t| t.shown = si);
    c.call(entry::OPEN_PLACE_PANEL, 0x7bb4)?;
    c.run(0x7bb4, 1)?;
    c.call(entry::SPEAKER_TEXT_SETUP, 0x7bb7)?;
    c.run(0x7bb7, 2)?;
    let v = c.pop();
    c.set_reg(SI, v);
    c.ret()
}

/// `loc_013c8`: an intro script at CS:SI: [4] its first byte, [4778h]
/// its list, [477Ah] past the list (its length byte); `loc_01392`,
/// `draw_room_game_screen`, then 1707h.
pub fn start_script_at_si(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::CS;
    entered(start, 0x13c8)?;
    let mut c = Ctx::new(m);
    c.run(0x13c8, 8)?;
    let a = c.lods(B, CS);
    c.update_player(|p| p.x = p.x & 0xff00 | (a as u8) as u16);
    let si = c.reg(SI);
    c.update_sequence(|t| t.markers = si);
    let n = c.lods(B, CS);
    c.set_reg(AX, n);
    let si = c.reg(SI);
    let s = pure::add(W, si, n);
    c.set_reg(SI, s);
    c.update_sequence(|t| t.next = s);
    c.call(entry::SELECT_SCENE_UI_LIST, 0x13de)?;
    c.run(0x13de, 1)?;
    c.call(entry::ROOM_ARRIVE, 0x13e1)?;
    c.run(0x13e1, 1)?;
    c.jump(entry::RUN_SCRIPT_NEXT_STEP)
}

/// `sub_b18b`: the music stopped (`loc_0adbe`), [2788h], [0C6h], [1C30h]
/// cleared, `loc_0ca01`, `loc_00a3e`, `loc_09901`, sheet 26h, then
/// 1877h.
pub fn b18b(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb18b)?;
    let mut c = Ctx::new(m);
    c.run(0xb18b, 1)?;
    c.call(entry::FADE_OUT_MUSIC, 0xb18e)?;
    c.run(0xb18e, 4)?;
    c.update_clock(|k| k.start());
    c.update_economy(|t| t.book = 0);
    c.set_byte(g::BOOK_VIDEO_BUTTON_FLAGS, 0);
    c.call(entry::HNM_CLOSE_RESOURCE, 0xb1a0)?;
    c.run(0xb1a0, 1)?;
    c.call(entry::STOP_KEEP_FRAMEBUFFER_TASK, 0xb1a3)?;
    c.run(0xb1a3, 1)?;
    c.call(entry::HIDE_TEXT_BOX, 0xb1a6)?;
    c.run(0xb1a6, 2)?;
    resources::open_resource(&mut c, 0x26, 0xb1ac)?;
    c.run(0xb1ac, 1)?;
    c.jump(entry::LEAVE_TO_ROOM)
}

/// `loc_0189a`: the room redrawn: directly (`draw_room_game_screen`)
/// with [46D9h]; else by transition AL (DX 0), the screen copied
/// (`loc_0c07c`), `loc_0ae04`, [`g::LAST_ACTION_TIME`] the clock, then 17E6h.
pub fn redraw_room_by_transition(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x189a)?;
    let mut c = Ctx::new(m);
    let f = c.byte(g::GAME_ENDING);
    c.run(0x189a, 3 + if f != 0 { 1 } else { 2 })?;
    c.set_reg(BP, 0x2db1);
    if f != 0 {
        return c.jump(entry::ROOM_ARRIVE);
    }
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
    c.jump(entry::UI_HEAD_ANIMATE_UP)
}

/// [`redraw_room_by_transition`] called: the room redrawn, directly or by transition AL.
pub(super) fn redraw_room(c: &mut Ctx, transition: u8, ret: u16) -> Result<(), Bail> {
    c.set_reg8(r8::AL, transition);
    c.call(entry::REDRAW_ROOM_BY_TRANSITION, ret)
}

/// `intro_kynes` (07A3): sheet 2Eh, the sprite list 1500h, sprite 1 at
/// 54h,0Bh, `loc_0c412`, then scene 6 with BP 12h (099Dh).
pub fn intro_kynes(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x07a3)?;
    let mut c = Ctx::new(m);
    c.run(0x07a3, 2)?;
    resources::open_resource(&mut c, 0x2e, 0x07a9)?;
    c.run(0x07a9, 2)?;
    sprites::draw_icons(&mut c, 0x1500, 0x07af)?;
    c.run(0x07af, 4)?;
    draw::draw_sprite_clobbering(&mut c, 1, 0x54, 0xb, 0x07bb)?;
    c.run(0x07bb, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x07be)?;
    c.run(0x07be, 3)?;
    c.set_reg8(r8::AL, 6);
    c.set_reg(BP, 0x12);
    c.jump(entry::HEAD_AT_THE_LEFT)
}

/// `loc_009f5`: `loc_009ef`, `loc_0c0f4`, the music on (`loc_0ad50`)
/// unless the intro's voice has it ([227Dh] clear and [3810h] bit 0);
/// the frame task A16h added (`loc_0da25`, BP 0). CF clear.
pub fn play_credits_with_music(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x09f5)?;
    let mut c = Ctx::new(m);
    c.run(0x09f5, 1)?;
    c.call(entry::PLAY_CREDITS_HNM, 0x09f8)?;
    c.run(0x09f8, 1)?;
    c.call(entry::UPDATE_SCREEN_PALETTE, 0x09fb)?;
    let f = c.byte(g::CINEMATIC);
    let v = c.byte(g::MUSIC_SETTINGS);
    let skip = f == 0 && v & 1 != 0;
    c.run(0x09fb, 2 + if f == 0 { 2 } else { 0 } + (!skip) as u32)?;
    if !skip {
        c.call(entry::PLAY_MUSIC_WORMSUIT, 0x0a0c)?;
    }
    c.run(0x0a0c, 3)?;
    tasks::add_task(&mut c, entry::VIDEO_STEP_KEEP_FRAMEBUFFER, 0, 0x0a14)?;
    c.run(0x0a14, 2)?;
    c.set_flag(CF, false);
    c.ret()
}

/// `loc_0094a`: `loc_038b4`, sheet 2Dh, then its sprite 0 at 0,3Ch.
pub fn intro_draw_sky_and_sheet_2d(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x094a)?;
    let mut c = Ctx::new(m);
    c.run(0x094a, 1)?;
    c.call(entry::DRAW_SKY, 0x094d)?;
    c.run(0x094d, 2)?;
    resources::open_resource(&mut c, 0x2d, 0x0953)?;
    c.run(0x0953, 4)?;
    c.set_reg(AX, 0);
    c.set_reg(DX, 0);
    c.set_reg(BX, 0x3c);
    c.jump(entry::DRAW_SPRITE_CLOBBERING_BX_DX)
}

/// `loc_0586e`: on through the table at CS:588Bh by BL, CH, CL being
/// set (bits 0, 1, 2 of the index).
pub fn dispatch_by_troops_present(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x586e)?;
    let mut c = Ctx::new(m);
    let (bl, ch, cl) = (c.reg8(r8::BL), c.reg8(r8::CH), c.reg8(r8::CL));
    c.run(0x586e, 3 + (bl != 0) as u32 + 2 + (ch != 0) as u32 + 2 + (cl != 0) as u32 + 3)?;
    let index = (bl != 0) as u16 | (ch != 0) as u16 * 2 | (cl != 0) as u16 * 4;
    // The table's jump: its target could see the flags of `shl ax, 1`.
    let ax = c.shl1(W, index, 1);
    c.set_reg(AX, ax);
    c.set_reg(SI, ax);
    let to = c.code_word(0x588bu16.wrapping_add(ax));
    c.jump(to)
}

/// `loc_047fb`: the counter [4731h] stepped by CL each 14h ticks
/// (`loc_0e353`, BP 4821h) up to 21h; at 1Ah going up the sound
/// `loc_0ac30`; `loc_0ae04` each step.
pub fn step_orni_rotor(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x47fb)?;
    let mut c = Ctx::new(m);
    loop {
        c.run(0x47fb, 3)?;
        frame::draw_then_wait(&mut c, entry::SCENE_2A, 0x14, 0x4804)?;
        let cl = c.reg8(r8::CL);
        let v = c.byte(g::ORNI_SPEED).wrapping_add(cl);
        let sound = v == 0x1a && cl & 0x80 == 0;
        c.run(0x4804, 4 + if v == 0x1a { 2 } else { 0 } + 1)?;
        let old = c.byte(g::ORNI_SPEED);
        let v = pure::add(B, old as u16, cl as u16);
        c.set_byte(g::ORNI_SPEED, v as u8);
        c.set_reg8(r8::AL, v as u8);
        if v == 0x1a {
            if sound {
                c.call(entry::CALL_PCM_AUDIO_VTABLE_FUNC_5, 0x4816)?;
            }
        }
        if v == 0x1a && sound {
            c.run(0x4816, 1)?;
        }
        c.call(entry::MUSIC_STEP_IF_ENABLED, 0x4819)?;
        let k = c.byte(g::ORNI_SPEED);
        c.run(0x4819, 2 + (k >= 0x21) as u32)?;
        if k >= 0x21 {
            return c.ret();
        }
    }
}

/// `loc_0aed6`: unless [11C9h], the book opened: `loc_018ba`,
/// `loc_0181e`, `clear_some_mouse_rect`, [0C6h] 1, `loc_0b2b9`,
/// `loc_0d95b`, the music stopped, transition 34h with BP AF26h, then
/// `loc_0ae04`.
pub fn open_book(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xaed6)?;
    let mut c = Ctx::new(m);
    let f = c.travel().screen_kind;
    c.run(0xaed6, 3)?;
    if f != 0 {
        return c.ret();
    }
    for (at, to, ret) in [(0xaede, 0x18ba, 0xaee1), (0xaee1, 0x181e, 0xaee4), (0xaee4, 0xdaa3, 0xaee7)] {
        if at != 0xaede {
            c.run(at, 1)?;
        }
        c.call(to, ret)?;
    }
    c.run(0xaee7, 2)?;
    c.update_economy(|t| t.book = 1);
    c.call(entry::STOP_CLOCK, 0xaeef)?;
    c.run(0xaeef, 1)?;
    c.call(entry::SET_MAP_CLICK_HANDLER, 0xaef2)?;
    c.run(0xaef2, 1)?;
    c.call(entry::PICK_MUSIC, 0xaef5)?;
    c.run(0xaef5, 3)?;
    screen::transition_drawn(&mut c, entry::OPEN_DIALOGUE_PANEL, 0x34, 0xaefd)?;
    c.run(0xaefd, 1)?;
    c.jump(entry::MUSIC_STEP_IF_ENABLED)
}

/// `loc_009c7`: talking head AL ([47C4h]) set up (`loc_091a0`),
/// [478Ch] 1Eh; DX (when not past the head's x [1BF0h]) moves the head
/// right, its right edge [1BF4h] kept within 140h.
pub fn setup_intro_talking_head(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x09c7)?;
    let mut c = Ctx::new(m);
    c.run(0x09c7, 4)?;
    let dx = c.reg(DX);
    c.push(dx);
    c.set_reg8(r8::AH, 0);
    let ax = c.reg(AX);
    c.update_conversation(|t| t.talker = ax);
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x09d0)?;
    let sp = c.reg(pc::cpu::SP);
    let d = c.word_in(pc::cpu::SS, sp);
    let x = c.word(g::HEAD_ORIGIN_X);
    if x >= d {
        c.run(0x09d0, 5 + 1)?;
    } else {
        let r = c.word(g::HEAD_BOX_X1).wrapping_add(d);
        let clip = (r as i16) > 0x140;
        c.run(0x09d0, 5 + 4 + clip as u32 + 1)?;
    }
    c.update_text_box(|t| t.words = 0x1e);
    c.set_reg(DI, 0x1bf0);
    let d = c.pop();
    c.set_reg(AX, d);
    if x >= d {
        return c.ret();
    }
    let v = pure::add(W, x, d);
    c.set_word(g::HEAD_ORIGIN_X, v);
    let r = c.word(g::HEAD_BOX_X1);
    let r = pure::add(W, r, d);
    c.set_word(g::HEAD_BOX_X1, r);
    if (r as i16) > 0x140 {
        c.set_word(g::HEAD_BOX_X1, 0x140);
    }
    c.ret()
}

/// `intro_25_sting_start` (0886): sheet 30h, the frame (far [38DDh],
/// colour DEh, 1470h), the sprite lists 154Eh and 155Ch (`loc_0c21b`,
/// `loc_05ba8`, `loc_0c32f`), `loc_0c412`, scene 0Ah at DX 3Ah
/// (`loc_009c7`), on at 978Eh.
pub fn intro_25_sting_start(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x0886)?;
    let mut c = Ctx::new(m);
    c.run(0x0886, 2)?;
    resources::open_resource(&mut c, 0x30, 0x088c)?;
    c.run(0x088c, 3)?;
    c.set_reg(SI, 0x1470);
    c.set_reg8(r8::AL, 0xde);
    let es = c.screen_buffers().active;
    c.set_sreg(ES, es);
    c.interp(0x0895, 0x0899)?;
    c.run(0x0899, 2)?;
    sprites::draw_icons(&mut c, 0x154e, 0x089f)?;
    c.run(0x089f, 1)?;
    c.call(entry::COPY_GAME_AREA_RECT_TO_CLIP_RECT, 0x08a2)?;
    c.run(0x08a2, 2)?;
    c.set_reg(SI, 0x155c);
    c.call(entry::DRAW_SPRITE_LIST, 0x08a8)?;
    c.run(0x08a8, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x08ab)?;
    c.run(0x08ab, 3)?;
    c.set_reg8(r8::AL, 0xa);
    c.set_reg(DX, 0x3a);
    c.call(entry::SETUP_INTRO_TALKING_HEAD, 0x08b3)?;
    c.run(0x08b3, 1)?;
    c.jump(entry::REDRAW_DIALOGUE_SCENE)
}

/// `loc_028b5`: sheet 15h, sound 0Ah; the device's caller [47A9h]: its
/// position (225Dh table: x low byte, y high) kept at 47F8h + 4 * it,
/// then its sprite 1Eh + it drawn there (`loc_0c22f`).
pub fn comm_draw_caller(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x28b5)?;
    let mut c = Ctx::new(m);
    c.run(0x28b5, 2)?;
    resources::open_resource(&mut c, 0x15, 0x28bb)?;
    c.run(0x28bb, 2)?;
    audio::start_voc(&mut c, 0xa, 0x28c0)?;
    c.run(0x28c0, 12)?;
    let k = c.conversation().caller as u16;
    c.set_reg8(r8::AL, k as u8);
    c.set_reg(AX, k);
    let si = pure::shl1(W, k, 1);
    c.set_reg(SI, si);
    let p = c.word(si.wrapping_add(0x225d));
    let dx = p & 0xff;
    let bx = p >> 8;
    c.set_reg(DX, dx);
    c.set_reg(BX, bx);
    let a = pure::add(W, k, 0x1e);
    c.set_reg(AX, a);
    let si = pure::shl1(W, si, 1);
    c.set_reg(SI, si);
    c.set_word(si.wrapping_add(0x47f8), dx);
    c.set_word(si.wrapping_add(0x47fa), bx);
    c.jump(entry::DRAW_SPRITE_CLOBBERING_BX_DX)
}

/// `loc_0cfe4`: the sprites for the screen kind [0CEEBh]: BBh (C7h for
/// kind 6) read to CEECh, then C0h + kind into [47ACh] (far);
/// `loc_00098`, on at D01Ah.
pub fn load_language_phrases(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0xcfe4)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::LANGUAGE);
    c.run(0xcfe4, 4 + (k == 6) as u32 + 4)?;
    c.set_reg8(r8::AL, k);
    c.set_reg(SI, 0xbb);
    if k == 6 {
        c.set_reg(SI, 0xc7);
    }
    c.set_reg(DI, 0xceec);
    let ds = c.sreg(pc::cpu::DS);
    c.push(ds);
    let v = c.pop();
    c.set_sreg(ES, v);
    c.call(entry::OPEN_RESOURCE_BY_INDEX_SI_INTO_ESDI, 0xcff9)?;
    c.run(0xcff9, 6)?;
    let k = c.byte(g::LANGUAGE);
    let a = pure::add(B, 0xc0, k as u16);
    c.set_reg(AX, a);
    c.set_reg(SI, a);
    let (d, e) = (c.conversation().commands[0], c.conversation().commands[1]);
    c.set_reg(DI, d);
    c.set_sreg(ES, e);
    c.call(entry::OPEN_RESOURCE_BY_INDEX_SI_INTO_ESDI, 0xd00a)?;
    c.run(0xd00a, 1)?;
    c.call(entry::ADJUST_SUB_RESOURCE_POINTERS, 0xd00d)?;
    c.run(0xd00d, 1)?;
    c.jump(entry::LOAD_SECOND_PHRASES)
}

/// `sub_0ed0`: the palace's mirror (restart, load, save, exit, look
/// away): sheet 3Bh's palette
/// (`loc_0c2f2`) and sprite 1, `loc_00f08`, its sprite 2 at 0,0, the
/// frieze, the panel's buttons 1D1Eh (`loc_0d72b`), `loc_098f5`,
/// [1C06h] 80h; then the screen pushed (BP 20C2h, BX EB9h: D338h).
pub fn open_mirror(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0ed0)?;
    let mut c = Ctx::new(m);
    c.run(0x0ed0, 2)?;
    gfx::draw_resource_sprite_0(&mut c, 0x3b, 0x0ed5)?;
    c.run(0x0ed5, 2)?;
    c.set_reg(AX, 1);
    c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x0edb)?;
    c.run(0x0edb, 1)?;
    c.call(entry::DRAW_HEADS_IN_MIRROR, 0x0ede)?;
    c.run(0x0ede, 2)?;
    resources::open_resource(&mut c, 0x3b, 0x0ee4)?;
    c.run(0x0ee4, 4)?;
    draw::draw_sprite_clobbering(&mut c, 2, 0, 0, 0x0eee)?;
    c.run(0x0eee, 1)?;
    c.call(entry::UI_DRAW_HEAD_AND_SHOULDERS, 0x0ef1)?;
    c.run(0x0ef1, 2)?;
    screens::set_buttons_from(&mut c, 0x1d1e, 0x0ef7)?;
    c.run(0x0ef7, 1)?;
    c.call(entry::CLEAR_TEXT_STATE, 0x0efa)?;
    c.run(0x0efa, 4)?;
    c.set_byte(g::PICTURE_FLAGS, 0x80);
    c.set_reg(BP, 0x20c2);
    c.set_reg(BX, 0xeb9);
    c.jump(entry::INSTALL_UI_LIST_UNHIGHLIGHTED)
}

/// `loc_082da`: the troop at SI moved to DI: unless it is the player's
/// (8E0h) or already there (AL 10h), its place [si+4] set to DI for
/// `loc_031f6` and `loc_02e98` and put back (AL 0Bh); then
/// `loc_09f82`, `loc_0a1c4`, `loc_07bbe` (SI, DI kept), and A1E2h.
pub fn move_troop_to(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x82da)?;
    let mut c = Ctx::new(m);
    let (si, di) = (c.reg(SI), c.reg(DI));
    let bp = Troop(si).location(&mut c);
    let player = si == 0x8e0;
    let same = !player && di == bp;
    c.run(0x82da, 5 + if player { 0 } else { 3 } + if same { 1 } else { 3 })?;
    c.push(di);
    c.push(si);
    c.set_reg(BP, bp);
    if !player {
        c.set_reg8(r8::AL, 0x10);
    }
    if !same {
        c.push(bp);
        Troop(si).set_location(&mut c, di);
        c.call(entry::DESCRIBE_TROOP, 0x82f2)?;
        c.run(0x82f2, 1)?;
        c.call(entry::NOTE_POINT, 0x82f5)?;
        c.run(0x82f5, 3)?;
        let v = c.pop();
        let s = c.reg(SI);
        Troop(s).set_location(&mut c, v);
        c.set_reg8(r8::AL, 0xb);
    }
    c.call(entry::TALL_FONT_COLOUR_F0, 0x82fd)?;
    c.run(0x82fd, 1)?;
    c.call(entry::ALLOW_SCRIPTED_ACTION, 0x8300)?;
    c.run(0x8300, 1)?;
    c.call(entry::SHOW_MESSAGE_0F, 0x8303)?;
    c.run(0x8303, 3)?;
    let v = c.pop();
    c.set_reg(SI, v);
    let v = c.pop();
    c.set_reg(DI, v);
    c.jump(entry::IS_SCRIPTED_ACTION_ALLOWED)
}

/// `results_draw_text_and_icones` (BE1D): sheet 1, the sprite list
/// 2506h, `loc_0bed7`, `loc_0bdfa`; DD17h's three words cleared, [115Ch]
/// the day ([2] & FFF0h); `loc_0d075`, the text 2494h (`loc_0d1a6`), the
/// frame task BE57h every 0Ch (`loc_0da25`), then BE57h.
pub fn results_draw_text_and_icons(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xbe1d)?;
    let mut c = Ctx::new(m);
    c.run(0xbe1d, 2)?;
    resources::open_resource(&mut c, 1, 0xbe23)?;
    c.run(0xbe23, 2)?;
    sprites::draw_icons(&mut c, 0x2506, 0xbe29)?;
    c.run(0xbe29, 1)?;
    c.call(entry::RESULT_BARS, 0xbe2c)?;
    c.run(0xbe2c, 1)?;
    c.call(entry::UI_STATS_DRAW_INGAME_DAY_AND_CHARISMA, 0xbe2f)?;
    c.run(0xbe2f, 9)?;
    c.set_reg(SI, 0xdd17);
    c.set_reg(AX, 0);
    c.set_word(g::RESULT_BAR_HEIGHTS, 0);
    c.set_word(g::RESULT_BAR_HEIGHTS_2, 0);
    c.set_word(g::RESULT_BAR_HEIGHTS_4, 0);
    let d = c.game_time();
    let d = pure::and(W, d, 0xfff0);
    c.set_reg(AX, d);
    c.set_word(g::RESULTS_DATE, d);
    c.call(entry::FONT_SELECT_SMALL_FONT, 0xbe48)?;
    c.run(0xbe48, 2)?;
    text::draw_phrases(&mut c, 0x2494, 0xbe4e)?;
    c.run(0xbe4e, 3)?;
    tasks::add_task(&mut c, entry::ANIMATE_RESULT_BARS, 0xc, 0xbe57)?;
    c.jump(entry::ANIMATE_RESULT_BARS)
}

/// `sub_0826`: the intro's next picture once the last has shown
/// ([46D7h] counted down elsewhere): [46D6h] + 1; at 0Bh sheet 9
/// instead, at 0Eh on at 0867h; else shown for 0Ah (0Dh) or 1Eh
/// steps: `loc_00820`, the driver's far [394Dh] (CX F0h, BX 180h).
/// Then 391Dh.
pub fn intro_desert_sky_next_picture(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0826)?;
    let mut c = Ctx::new(m);
    let k = c.byte(g::FRAME_TASKS_ACTIVE);
    if k != 0 {
        c.run(0x0826, 3)?;
        return c.jump(entry::SKY_FADE_STEP);
    }
    let al = c.byte(g::PALETTE_SUB);
    let ax = (c.reg(AX) & 0xff00 | al as u16).wrapping_add(1);
    let n = ax as u8;
    if n == 0xb {
        c.run(0x0826, 2 + 4 + 2)?;
    } else if n == 0xe {
        c.run(0x0826, 2 + 4 + 2)?;
    } else {
        c.run(0x0826, 2 + 4 + 2 + 3 + (n != 0xd) as u32 + 3)?;
    }
    c.set_reg(AX, ax);
    if n == 0xb {
        c.set_reg(AX, 9);
        return c.jump(entry::OPEN_RESOURCE_BY_INDEX);
    }
    if n == 0xe {
        c.cmp(B, n as u16, 0xe); // 0867h reads these flags
        return c.jump(entry::JUST_RETURN);
    }
    let ah = if n == 0xd { 0x0a } else { 0x1e };
    c.set_reg8(r8::AH, ah);
    c.set_byte(g::FRAME_TASKS_ACTIVE, ah);
    sprites::open_sky_palette(&mut c, n, 0x084a)?;
    c.run(0x084a, 2)?;
    c.set_reg(CX, 0xf0);
    c.set_reg(BX, 0x180);
    c.interp(0x0850, 0x0854)?;
    c.run(0x0854, 1)?;
    c.jump(entry::SKY_FADE_STEP)
}

/// `loc_09719`: unless [4Ch] is negative, the speaker's place moved to
/// (`loc_02a51` AL 0Fh, DI [si+4] of [46EFh]); `loc_09f82`; the dialogue
/// set ([47C4h] 0Fh, [47A2h] 10C8h, `loc_0a1c4`); the next line from
/// [47BAh] (or [0AB6Ah] when 0 or FFFFh) with [47C2h] 20h
/// (`loc_09f9e`), kept in [47BAh] (0 when it is the last).
pub fn say_next_place_line(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9719)?;
    let mut c = Ctx::new(m);
    let f = c.topic_troop().out_of_reach;
    let neg = f & 0x80 != 0;
    c.run(0x9719, 2 + if neg { 1 } else { 4 })?;
    c.cmp(B, f as u16, 0);
    if !neg {
        let si = c.map_selection().selected;
        c.set_reg(SI, si);
        let di = c.word(si.wrapping_add(4));
        c.set_reg(DI, di);
        c.set_reg8(r8::AL, 0xf);
        c.call(entry::DROP_EVENTS, 0x972c)?;
        c.run(0x972c, 1)?;
    }
    c.call(entry::TALL_FONT_COLOUR_F0, 0x972f)?;
    c.run(0x972f, 3)?;
    c.update_conversation(|t| t.talker = 0xf);
    c.update_conversation(|t| t.speaker = 0x10c8);
    c.call(entry::ALLOW_SCRIPTED_ACTION, 0x973e)?;
    let v = c.conversation().pending;
    let n = if v == 0xffff { 3 + 1 } else if v != 0 { 3 + 2 } else { 3 + 2 + 1 };
    c.run(0x973e, n + 2)?;
    c.set_reg(SI, v);
    let s = pure::inc(W, v);
    c.set_reg(SI, s);
    if s != 0 {
        let s = pure::dec(W, s);
        c.set_reg(SI, s);
    }
    if v == 0 || v == 0xffff {
        let w = c.word(g::PHRASE_7A);
        c.set_reg(SI, w);
    }
    c.update_conversation(|t| t.mode = 0x20);
    let entry_said = dialogue::entry_said(&mut c, 0x9754)?;
    c.run(0x9754, 2 + if !entry_said { 1 } else { 0 } + 1)?;
    let si = c.reg(SI);
    c.update_conversation(|t| t.pending = si);
    if !entry_said {
        c.update_conversation(|t| t.pending = 0);
    }
    c.ret()
}

/// `loc_0b96b`: the globe's decorations slid open (`globe_slide_decorations_open`),
/// [0DD02h] down, `loc_0b98b`, then B941h.
pub fn globe_open_and_redraw(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb96b)?;
    let mut c = Ctx::new(m);
    c.run(0xb96b, 1)?;
    c.call(entry::GLOBE_SLIDE_DECORATIONS_OPEN, 0xb96e)?;
    c.run(0xb96e, 2)?;
    let v = c.byte(g::MAP_GFX_ARG);
    let v = pure::dec(B, v as u16);
    c.set_byte(g::MAP_GFX_ARG, v as u8);
    c.call(entry::GLOBE_FRAME, 0xb975)?;
    c.run(0xb975, 1)?;
    c.jump(entry::GLOBE_LIST)
}

/// `loc_0c02e`: `map_func`; the spice stock [0A6h] capped at [0A0h] +
/// [1172h] - [1170h] (0 below); the troop records from 8AAh (1Bh bytes
/// each, up to a 0) summed by their +1Ah byte: free ones (not bit 5 of
/// +3) into [0ACh] when working (+10h bit 7), else into [0AAh] unless
/// +3 bit 7.
pub fn update_totals(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xc02e)?;
    let mut c = Ctx::new(m);
    c.run(0xc02e, 1)?;
    c.call(0xbfe3, 0xc031)?;
    let (spice, shipped, at_start, gained) = (c.economy().spice, c.word(g::SPICE_PAID), c.word(g::SPICE_YESTERDAY), c.economy().income);
    let (now, borrow) = super::spice_accounts::day_income(spice, shipped, at_start);
    let below = super::spice_accounts::raised_income(gained, now).is_none();
    super::rule_paths::hit(c.m, "income: raised", !below);
    c.run(0xc031, 4 + borrow as u32 + 2 + (!below) as u32 + 4)?;
    c.set_reg(AX, spice);
    let v = now;
    c.set_reg(AX, v);
    if !below {
        c.update_economy(|t| t.income = v);
    }
    c.set_reg(AX, 0);
    c.update_economy(|t| t.army_size = 0);
    c.update_economy(|t| t.harkonnen_army_size = 0);
    let mut si = 0x8aau16;
    c.set_reg(SI, si);
    loop {
        let al = Troop(si).size(&mut c);
        let k3 = Troop(si).state(&mut c);
        let k10 = Troop(si).byte_10(&mut c);
        let next = c.byte(si.wrapping_add(0x1b));
        let mut n = 3;
        if k3 & 0x20 == 0 {
            n += 2;
            if k10 & 0x80 != 0 {
                n += 2;
            } else {
                n += 2 + (k3 & 0x80 == 0) as u32;
            }
        }
        n += 3 + (next == 0) as u32;
        c.run(0xc054, n)?;
        c.set_reg8(r8::AL, al);
        if k3 & 0x20 == 0 {
            if k10 & 0x80 != 0 {
                let v = c.economy().harkonnen_army_size;
                let v = pure::add(W, v, al as u16);
                c.update_economy(|t| t.harkonnen_army_size = v);
            } else {
                if k3 & 0x80 == 0 {
                    let v = c.economy().army_size;
                    let v = pure::add(W, v, al as u16);
                    c.update_economy(|t| t.army_size = v);
                }
            }
        }
        si = pure::add(W, si, 0x1b);
        c.set_reg(SI, si);
        if next == 0 {
            return c.ret();
        }
    }
}

/// `intro_28_night_attack_start` (0ACD): the particle sorter C827h, the
/// sheet byte at CS:C13Ch 2Bh (`open_onmap_resource`), the screen saved;
/// sprites 2 and 3 tiled over 1582h and 158Ah, the sprite list 11DDh,
/// `loc_05ba0`; 4856h's 8 bytes cleared; the frame task B45h replaced
/// (every 3), `loc_0c412`, then sound 3 (`loc_0ab15`).
pub fn intro_night_attack(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{CS, DS, ES};
    entered(start, 0x0acd)?;
    let mut c = Ctx::new(m);
    c.run(0x0acd, 3)?;
    c.set_word(g::DRAW_ORDER_PICKER, 0xc827);
    c.m.cpu.write8(&mut c.m.hw, CS, 0xc13c, 0x2b);
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x0adc)?;
    c.run(0x0adc, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x0adf)?;
    c.run(0x0adf, 4)?;
    c.set_reg(SI, 0x1582);
    let es = c.screen_buffers().active;
    c.set_sreg(ES, es);
    c.set_reg(AX, 2);
    c.call(entry::BLIT_REPEATED_X, 0x0aec)?;
    c.run(0x0aec, 3)?;
    draw::tile_sprite(&mut c, 3, 0x158a, 0x0af5)?;
    c.run(0x0af5, 2)?;
    sprites::draw_icons(&mut c, 0x11dd, 0x0afb)?;
    c.run(0x0afb, 1)?;
    c.call(entry::COPY_GAME_AREA_RECT_TO_UNKNOWN_RECT, 0x0afe)?;
    c.run(0x0afe, 6 + 8 + 2)?; // the `rep` iterations too
    c.set_reg(DI, 0x4856);
    c.set_reg(AX, 0);
    let ds = c.sreg(DS);
    c.push(ds);
    let v = c.pop();
    c.set_sreg(ES, v);
    c.set_reg(CX, 8);
    c.rep_counted(0xaa);
    tasks::remove_task(&mut c, entry::SCENE_PARTICLES_STEP, 0x0b10)?;
    c.run(0x0b10, 3)?;
    tasks::add_task(&mut c, entry::SCENE_PARTICLES_STEP, 3, 0x0b19)?;
    c.run(0x0b19, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x0b1c)?;
    c.run(0x0b1c, 2)?;
    c.set_reg8(r8::AL, 3);
    c.jump(entry::AUDIO_START_VOC)
}

/// `loc_06dbb`: the place BX's people (`loc_040ae`; the 0Ch records at
/// FD8h, 10h bytes, and the player's at [4]) given DH as their state,
/// their kind 2 unless it is 1 (the player's also in [0Bh], [8], and
/// [473Bh] bit 7); then `loc_06603` with BP 6E0Fh and on at 6E02h. SI
/// kept.
pub fn set_people_state_at_place(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6dbb)?;
    let mut c = Ctx::new(m);
    c.run(0x6dbb, 2)?;
    let si = c.reg(SI);
    c.push(si);
    c.call(entry::LOCATION_COORDS, 0x6dbf)?;
    c.run(0x6dbf, 2)?;
    c.set_reg(SI, 0xfd8);
    c.set_reg(CX, 0xc);
    let (bx, dh) = (c.reg(BX), c.reg8(r8::DH));
    for k in 0..0xcu16 {
        let s = 0xfd8 + 0x10 * k;
        let p = CharacterAt(s).y(&mut c);
        let hit = p == bx;
        let v = c.word(s);
        let one = v & 0xff == 1;
        c.run(0x6dc5, 2 + if hit { 4 + (!one) as u32 + 1 } else { 0 } + 2)?;
        if hit {
            c.set_reg(AX, v);
            c.set_reg8(r8::AH, dh);
            if !one {
                c.set_reg8(r8::AL, 2);
            }
            let ax = c.reg(AX);
            c.set_word(s, ax);
        }
        let s2 = pure::add(W, s, 0x10);
        c.set_reg(SI, s2);
        c.set_reg(CX, 0xb - k);
    }
    let p = c.player().y;
    let hit = p == bx;
    let v = c.player().x;
    let one = v & 0xff == 1;
    c.run(0x6ddb, 2 + if hit { 5 + (!one) as u32 + 3 } else { 0 } + 3)?;
    if hit {
        let f = c.byte(g::REDRAW);
        let f = pure::or(B, f as u16, 0x80);
        c.set_byte(g::REDRAW, f as u8);
        c.set_reg(AX, v);
        c.set_reg8(r8::AH, dh);
        if !one {
            c.set_reg8(r8::AL, 2);
        }
        let ax = c.reg(AX);
        c.update_player(|p| p.x = ax);
        c.update_progress(|t| t.room = ax as u8);
        c.update_progress(|t| t.place_kind = (ax >> 8) as u8);
    }
    let v = c.pop();
    c.set_reg(SI, v);
    troops::run_for_each_troop(&mut c, entry::MOVE_TROOP_BIT_20_TO_1000, 0x6e02)?;
    c.jump(entry::LOSE_ALL_HARKONNEN_TROOPS)
}

/// `sub_afc7`: the book's next page (unless [0C6h] bit 1 forbids it):
/// with bit 2 set, two pages on ([11BFh]) and the music back
/// (`loc_00a3e`, `loc_0ad5e`); the page found from [11BFh] (`loc_0b150`,
/// CX 1, DX FFFEh, BX [2406h]): shown (`ui_draw_book_turning_page`,
/// B02Ch with BP B039h, `loc_09901`, D397h); past the end, unless
/// already, bit 2 set and the book's frame drawn (`loc_009f5`,
/// B02Ch with BP 1797h); a step back is B024h's.
pub fn book_next_page(m: &mut Machine, start: u16) -> Result<(), Bail> {
    
    entered(start, 0xafc7)?;
    let mut c = Ctx::new(m);
    let f = c.economy().book;
    if f & 2 != 0 {
        c.run(0xafc7, 3)?;
        return c.ret();
    }
    c.run(0xafc7, 4 + if f & 4 != 0 { 2 } else { 5 })?;
    if f & 4 != 0 {
        let v = c.word(g::BOOK_POSITION);
        let v = pure::add(W, v, 2);
        c.set_word(g::BOOK_POSITION, v);
        c.call(entry::STOP_KEEP_FRAMEBUFFER_TASK, 0xafdd)?;
        c.run(0xafdd, 1)?;
        c.call(entry::PICK_MUSIC, 0xafe0)?;
        c.run(0xafe0, 5)?;
    }
    c.set_reg(CX, 1);
    c.set_reg(DX, 0xfffe);
    let bx = c.word(g::BOOK_PAGE_KINDS);
    c.set_reg(BX, bx);
    let si = c.word(g::BOOK_POSITION);
    c.set_reg(SI, si);
    if dialogue::dialogue_found(&mut c, 0xaff1)? {
        c.run(0xaff1, 3)?;
        let di = c.reg(DI);
        c.set_word(g::BOOK_POSITION, di);
        c.call(entry::UI_DRAW_BOOK_TURNING_PAGE, 0xaffa)?;
        c.run(0xaffa, 2)?;
        c.set_reg(BP, 0xb039);
        c.call(entry::VOICE_2_AND_TRANSITION, 0xb000)?;
        c.run(0xb000, 1)?;
        c.call(entry::HIDE_TEXT_BOX, 0xb003)?;
        c.run(0xb003, 1)?;
        return c.jump(entry::REDRAW_UI_SLOTS);
    }
    let dx = c.reg(DX);
    if dx & 0x8000 != 0 {
        c.run(0xaff1, 3)?;
        return c.jump(entry::BOOK_TURN_PAGE_BACK);
    }
    let f = c.economy().book;
    if f & 4 != 0 {
        c.run(0xaff1, 5 + 1)?;
        return c.ret();
    }
    c.run(0xaff1, 5 + 2)?;
    let f = pure::or(B, f as u16, 4);
    c.update_economy(|t| t.book = f as u8);
    c.call(entry::PLAY_CREDITS_WITH_MUSIC, 0xb019)?;
    c.run(0xb019, 2)?;
    c.set_reg(DX, 0);
    c.call(entry::UI_DRAW_BOOK_TURNING_PAGE, 0xb01e)?;
    c.run(0xb01e, 2)?;
    c.set_reg(BP, 0x1797);
    c.jump(entry::VOICE_2_AND_TRANSITION)
}

/// `sub_941d`: a click in the dialogue: with the communication device
/// active ([47A9h]) on at 2993h; else after `loc_0d41b`, by the screen
/// BP: the mirror's (20C2h) closed (`loc_0d2ea`, 0EB9h); the
/// book's (with [11C9h] & 3, unless [11CAh]) at 4AADh; with a dialogue
/// open ([479Eh]) `loc_0d2e2`; else the room redrawn (`draw_room_game_screen`,
/// BX and DX kept) and the click handled (`loc_09215`).
pub fn dialogue_area_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x941d)?;
    let mut c = Ctx::new(m);
    let comm = c.conversation().caller;
    if comm != 0 {
        c.run(0x941d, 3)?;
        return c.jump(0x2993);
    }
    c.run(0x941d, 3)?;
    let ui_list = cursor::current_ui_list(&mut c, 0x942a)?;
    if ui_list == 0x20c2 {
        c.run(0x942a, 3)?;
        c.call(entry::LEAVE_SCREEN, 0x9433)?;
        c.run(0x9433, 1)?;
        return c.jump(entry::LOOK_AWAY_FROM_MIRROR);
    }
    let f = c.travel().screen_kind;
    let g = c.travel().held;
    let book = f & 3 != 0 && g == 0;
    let open = c.text_box().shown;
    c.run(0x942a, 2 + 2 + if f & 3 != 0 { 2 } else { 0 } + if book { 1 } else { 2 + if open != 0 { 1 } else { 3 } })?;
    if book {
        return c.jump(entry::TOGGLE_FLIGHT_MAP);
    }
    if open != 0 {
        return c.jump(entry::LEAVE_AND_FADE);
    }
    let (bx, dx) = (c.reg(BX), c.reg(DX));
    c.push(bx);
    c.push(dx);
    c.call(entry::ROOM_ARRIVE, 0x9453)?;
    c.run(0x9453, 3)?;
    let v = c.pop();
    c.set_reg(DX, v);
    let v = c.pop();
    c.set_reg(BX, v);
    c.jump(entry::DIALOGUE_CLICK)
}

/// `loc_00f08`: the heads in the mirror. Paul's alone (0960h) without
/// [10h] bit 7, Chani in the party; else Chani's head
/// (7: `setup_lip_sync_data_from_current`, [478Ch] 0, 0Fh lower),
/// `loc_0978e`, `loc_0998e`, [22A6h] none, [47C3h] up, [47C6h] 1,
/// `loc_0c412`, then 0965h with DX 2Dh.
pub fn draw_heads_in_mirror(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0f08)?;
    let mut c = Ctx::new(m);
    let f = c.progress().party;
    if f & 0x80 == 0 {
        c.run(0x0f08, 3)?;
        return c.jump(entry::PAULS_HEAD);
    }
    c.run(0x0f08, 2)?;
    chani_beside_paul(c.m, 0x0f13)
}

/// `loc_00f13`: Chani's head (character 7) before the picture drawn,
/// lowered, as the second of two; then Paul's ([`pauls_head_at`]) beside her.
pub fn chani_beside_paul(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0f13)?;
    let mut c = Ctx::new(m);
    c.run(0x0f13, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x0f16)?;
    c.run(0x0f16, 2)?;
    c.update_conversation(|t| t.talker = 7);
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_CURRENT, 0x0f1f)?;
    c.run(0x0f1f, 3)?;
    c.update_text_box(|t| t.words = 0);
    let v = c.word(g::HEAD_ORIGIN_Y);
    let v = pure::add(W, v, 0xf);
    c.set_word(g::HEAD_ORIGIN_Y, v);
    c.call(entry::REDRAW_DIALOGUE_SCENE, 0x0f2c)?;
    c.run(0x0f2c, 1)?;
    c.call(entry::SWAP_GAME_STATE, 0x0f2f)?;
    c.run(0x0f2f, 4)?;
    c.set_word(g::LOADED_HEAD, 0xffff);
    let v = c.conversation().two_heads;
    let v = pure::inc(B, v as u16);
    c.update_conversation(|t| t.two_heads = v as u8);
    c.update_dialogue_text(|t| t.next = 1);
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x0f42)?;
    c.run(0x0f42, 2)?;
    c.set_reg(DX, 0x2d);
    c.jump(entry::PAULS_HEAD_AT)
}

/// `loc_01707`: the intro script's next step. On the screen 1FAEh a
/// click on 1B56h (`loc_0d6fe`) goes to 9ED5h. Else [0CE9Dh] 0 and the
/// next byte of the script at CS:[477Ah] runs its step (the table at
/// CS:1475h); at its end (FFh) the task 176Bh removed, the place and
/// state from [4776h], [4774h] 0, the music changed unless phase 48h,
/// `loc_0b2be`, and on at 0FA7h (or, with [0FBh] negative, the music
/// stopped, `loc_068eb`, `loc_0780a`).
pub fn run_script_next_step(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x1707, "sequence step", |w, r| { let _ = &r; super::native_seq::sequence_step(w) }, run_script_next_step_frame)
}

fn run_script_next_step_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::CS;
    entered(start, 0x1707)?;
    let mut c = Ctx::new(m);
    let scr = c.word(g::CURRENT_UI_LIST);
    c.run(0x1707, if scr == 0x1fae { 4 } else { 2 })?;
    if scr == 0x1fae {
        c.set_reg(DI, 0x1b56);
        if cursor::inside_rect(&mut c, 0x1715)? {
            c.run(0x1715, 2)?;
            return c.jump(entry::TALK_AGAIN);
        }
        c.run(0x1715, 1)?;
    }
    let si = c.sequence().next;
    let b = c.byte_in(CS, si);
    c.run(0x171a, 5 + if b == 0xff { 0 } else { 4 })?;
    c.set_byte(g::KEY_ENTER, 0);
    c.set_reg(SI, si);
    c.lods(B, CS);
    if b != 0xff {
        // The script's next step (a table jump: it could see the flags
        // of `xor ah, ah`).
        let si = c.reg(SI);
        c.update_sequence(|t| t.next = si);
        let ah = c.reg8(r8::AH);
        c.xor(B, ah as u16, ah as u16);
        c.set_reg(AX, b as u16);
        c.set_reg(BX, b as u16);
        let to = c.code_word(0x1475u16.wrapping_add(b as u16));
        return c.jump(to);
    }
    c.run(0x1736, 2)?;
    tasks::remove_task(&mut c, entry::BLINK, 0x173c)?;
    let ph = c.progress().phase;
    c.run(0x173c, 7 + (ph != 0x48) as u32)?;
    let ax = c.sequence().return_to;
    c.set_reg(AX, ax);
    c.update_player(|p| p.x = p.x & 0xff00 | (ax as u8) as u16);
    c.set_byte(g::SKY_PALETTE_SHOWN, (ax >> 8) as u8);
    c.set_reg8(r8::AL, 0);
    c.update_sequence(|t| t.playing = 0);
    if ph != 0x48 {
        c.call(entry::FADE_OUT_MUSIC, 0x1755)?;
    }
    c.run(0x1755, 1)?;
    c.call(entry::START_CLOCK, 0x1758)?;
    let f = c.situation().map_interface;
    if f & 0x80 == 0 {
        c.run(0x1758, 3)?;
        return c.jump(entry::REDRAW_ROOM_AND_GAUGES);
    }
    c.run(0x1758, 3)?;
    c.call(entry::PICK_MUSIC, 0x1765)?;
    c.run(0x1765, 1)?;
    c.call(entry::SHOWN_TROOP, 0x1768)?;
    c.run(0x1768, 1)?;
    c.jump(entry::OPEN_SELECTION_ORDERS_SCREEN)
}

/// `ui_draw_palace_plan` (18EE): after `loc_0d41b`, unless the plan is
/// shown (BP 2012h: `loc_0d2e2`), in the palace ([4] 20xxh but room 1):
/// the screen 1ABAh's buttons (`loc_0d95e`, `loc_0d2bd`), the screen
/// saved, the frame (far [38DDh] at 143Ch, colour F1h), `loc_05b6e`
/// (1444h, F7h), sheet 21h, the sprite list 120Bh, `loc_01948`, the
/// rect 143Ch shown (`loc_0c0d5` AL 10h), then the screen pushed (BP
/// 2012h, BX 19FCh).
pub fn ui_draw_palace_plan(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x18ee)?;
    let mut c = Ctx::new(m);
    c.run(0x18ee, 1)?;
    let ui_list = cursor::current_ui_list(&mut c, 0x18f1)?;
    if ui_list == 0x2012 {
        c.run(0x18f1, 3)?;
        return c.jump(entry::LEAVE_AND_FADE);
    }
    let ax = c.player().x;
    let (al, ah) = (ax as u8, (ax >> 8) as u8);
    let go = ah == 0x20 && al != 1;
    c.run(0x18f1, 2 + 3 + if ah == 0x20 { 2 } else { 0 } + if go { 2 } else { 1 })?;
    c.set_reg(AX, ax);
    if !go {
        return c.ret();
    }
    screens::set_click(&mut c, 0x1aba, 0x190c)?;
    c.run(0x190c, 1)?;
    c.call(entry::LEAVE_SCREENS, 0x190f)?;
    c.run(0x190f, 1)?;
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x1912)?;
    c.run(0x1912, 3)?;
    c.set_reg(SI, 0x143c);
    c.set_reg8(r8::AL, 0xf1);
    let es = c.screen_buffers().active;
    c.set_sreg(ES, es);
    c.interp(0x191b, 0x191f)?;
    c.run(0x191f, 3)?;
    c.set_reg(SI, 0x1444);
    c.set_reg8(r8::AL, 0xf7);
    c.call(entry::FRAME_RECT_SI, 0x1927)?;
    c.run(0x1927, 2)?;
    resources::open_resource(&mut c, 0x21, 0x192d)?;
    c.run(0x192d, 2)?;
    sprites::draw_icons(&mut c, 0x120b, 0x1933)?;
    c.run(0x1933, 1)?;
    c.call(entry::PEOPLE_PANEL, 0x1936)?;
    c.run(0x1936, 3)?;
    c.set_reg(SI, 0x143c);
    panels::transition_front_buffer(&mut c, 0x10, 0x193e)?;
    c.run(0x193e, 3)?;
    c.set_reg(BP, 0x2012);
    c.set_reg(BX, 0x19fc);
    c.jump(entry::PUSH_SCREEN)
}

/// `loc_07c02`: the place SI chosen (`loc_07ba3`, `loc_031f6`, the
/// travel to [si+4]: `loc_02e98`); past the shown count ([1176h])
/// [4Ch] FFh and the marker [4752h] reset (its +0Dh, +0Fh 1916h). Then
/// the place's lines told (`loc_09719` until CF clear, SI [46EFh]),
/// `loc_09efd`; [46F4h] 0, or for [47A5h] 80h 1 with `loc_07efb` and
/// `loc_07e1e`; `loc_09901` without a talking head; then `loc_0c07c`.
pub fn select_place_and_tell(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7c02)?;
    let mut c = Ctx::new(m);
    c.run(0x7c02, 1)?;
    c.call(entry::SELECT_AND_OPEN_PANEL, 0x7c05)?;
    c.run(0x7c05, 1)?;
    c.call(entry::DESCRIBE_TROOP, 0x7c08)?;
    c.run(0x7c08, 2)?;
    let si = c.reg(SI);
    let di = Troop(si).location(&mut c);
    records::note_place(&mut c, di, 0x7c0e)?;
    c.run(0x7c0e, 1)?;
    let distance = troops::distance_to_map_position(&mut c, 0x7c11)?;
    let shown = c.word(g::REACH);
    if distance <= shown {
        c.run(0x7c11, 2 + 1)?;
    } else {
        let d = c.word(g::TROOP_MARKER_PARTICLE);
        c.run(0x7c11, 2 + 4 + if d != 0 { 3 } else { 0 } + 1)?;
        c.update_topic_troop(|t| t.out_of_reach = 0xff);
        c.set_reg(DI, d);
        if d != 0 {
            c.set_reg(AX, 0x1916);
            c.set_word(d.wrapping_add(0xd), 0x1916);
            c.set_word(d.wrapping_add(0xf), 0x1916);
        }
    }
    loop {
        c.call(entry::SAY_NEXT_PLACE_LINE, 0x7c30)?;
        let cf = c.flag(CF);
        c.run(0x7c30, 2 + if cf { 1 } else { 0 })?;
        let si = c.map_selection().selected;
        c.set_reg(SI, si);
        if !cf {
            break;
        }
    }
    c.run(0x7c36, 2)?;
    let si = c.reg(SI);
    c.push(si);
    c.call(entry::START_TEXT_VOICE, 0x7c3a)?;
    let k = c.conversation().flag_47a5;
    c.run(0x7c3a, 4 + if k == 0x80 { 2 } else { 0 })?;
    let v = c.pop();
    c.set_reg(SI, v);
    c.update_map_selection(|t| t.panel = 0);
    if k == 0x80 {
        let v = c.map_selection().panel;
        let v = pure::inc(B, v as u16);
        c.update_map_selection(|t| t.panel = v as u8);
        c.call(entry::SPREAD_TROOP_EQUIPMENT, 0x7c4e)?;
        c.run(0x7c4e, 2)?;
        let si = c.reg(SI);
        c.push(si);
        c.call(entry::DRAW_PLACE_EQUIPMENT_BARS, 0x7c52)?;
        c.run(0x7c52, 2)?;
        let v = c.pop();
        c.set_reg(SI, v);
    }
    let f = c.map_view().mode;
    c.run(0x7c56, 2 + if f & 0x80 != 0 { 1 } else { 1 })?;
    c.cmp(B, f as u16, 0);
    if f & 0x80 != 0 {
        c.call(entry::HIDE_TEXT_BOX, 0x7c60)?;
        c.run(0x7c60, 1)?;
    }
    c.jump(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER)
}

/// `loc_0bed7`: the results' figures: [115Ch] the day, the totals
/// (`loc_0c02e`, `loc_0bf26`), then six bytes at DD11h: [0A4h] / 2 + 1,
/// [0A2h] / 2 + 1, [0A8h] / 16 + 1, [0A6h] / 16 + 1, [0ACh] / 256 + 1,
/// [0AAh] / 256 + 1.
pub fn result_bars(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{DS, ES};
    entered(start, 0xbed7)?;
    let mut c = Ctx::new(m);
    c.run(0xbed7, 4)?;
    let d = c.game_time();
    c.set_reg(AX, d);
    let d = pure::and(W, d, 0xfff0);
    c.set_reg(AX, d);
    c.set_word(g::RESULTS_DATE, d);
    c.call(entry::UPDATE_TOTALS, 0xbee3)?;
    c.run(0xbee3, 1)?;
    c.call(entry::STATS_NUMBERS, 0xbee6)?;
    c.run(0xbee6, 34)?;
    let ds = c.sreg(DS);
    c.push(ds);
    let v = c.pop();
    c.set_sreg(ES, v);
    c.set_reg(DI, 0xdd11);
    for (at, sh, word) in [(0xa4u16, 1u32, true), (0xa2, 1, true), (0xa8, 4, false), (0xa6, 4, false)] {
        let v = c.word(at);
        c.set_reg(AX, v);
        let v = pure::shr1(W, v, sh);
        c.set_reg(AX, v);
        if word {
            let v = pure::inc(W, v);
            c.set_reg(AX, v);
        } else {
            let l = pure::inc(B, v & 0xff);
            c.set_reg8(r8::AL, l as u8);
        }
        c.stos(B);
    }
    for at in [0xacu16, 0xaa] {
        let v = c.word(at);
        c.set_reg(AX, v);
        c.set_reg8(r8::AL, (v >> 8) as u8);
        let l = pure::inc(B, v >> 8);
        c.set_reg8(r8::AL, l as u8);
        c.stos(B);
    }
    c.ret()
}

/// `loc_0380c`: the room's sky ([22E3h] 1, `loc_0388d`) and its palette
/// (`loc_0c2f2` AL): the place [1150h]'s entry from the table 1972h
/// (`loc_05e4f`, BX); in the room shown ([6] not 80h, or the place's
/// own) a light by the room's number, past the entry's +5 the place's
/// own light: 0Ah + ([4] ^ [6] swapped + 1) mod 0Ah ... from 88h for
/// the palace (+0Ah bit 0) or where a troop is (`loc_0407e`,
/// `loc_0b58b`: a cell of kind 10h), else 42h + mod 13h. AL 7Fh mixes
/// in the place's +0 byte.
pub fn set_room_light_palette(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x380c)?;
    let mut c = Ctx::new(m);
    c.run(0x380c, 2)?;
    c.set_byte(g::SKY_VARIANT, 1);
    c.call(entry::SET_SKY_PALETTE, 0x3814)?;
    c.run(0x3814, 3)?;
    let si = c.word(g::LAST_PLACE);
    c.set_reg(SI, si);
    let (sal, _) = records::sal_index(&mut c, 0x1972, 0x381e)?;
    let (dx, w6) = (c.player().x, c.player().y);
    let si = c.reg(SI);
    let p2 = c.word(si.wrapping_add(2));
    let al6 = w6 as u8;
    let ah6 = (w6 >> 8) as u8;
    let lit_path = al6 == 0x80 || dx == p2;
    if lit_path {
        let a = if al6 == 0x80 { 0u8 } else { ah6 };
        let lim = c.byte(sal.wrapping_add(5));
        let in_range = a < lim;
        let n = 6 + if al6 == 0x80 { 0 } else { 2 + 1 } + 2;
        if in_range {
            let b0 = c.byte(sal);
            let v = a.wrapping_add(b0);
            let mix = v == 0x7f;
            c.run(0x381e, n + 3 + if mix { 4 } else { 0 } + 1)?;
            c.set_reg(BX, sal);
            c.set_reg(DX, dx);
            c.set_reg(AX, w6);
            c.set_reg8(r8::AL, 0);
            if al6 != 0x80 {
                c.set_reg8(r8::AL, ah6);
            }
            let v = pure::add(B, a as u16, b0 as u16);
            c.set_reg8(r8::AL, v as u8);
            if mix {
                let h = c.byte(si);
                c.set_reg8(r8::AH, h);
                let h = pure::shr1(B, h as u16, 1);
                c.set_reg8(r8::AH, h as u8);
                let v = pure::add(B, v, h);
                let v = pure::sub(B, v, 5);
                c.set_reg8(r8::AL, v as u8);
            }
            return c.jump(entry::OPEN_RESOURCE_AND_DRAW_SPRITE_0);
        }
        c.run(0x381e, n)?;
        c.set_reg(BX, sal);
        c.set_reg(DX, dx);
        c.set_reg(AX, w6);
        c.set_reg8(r8::AL, 0);
        if al6 != 0x80 {
            c.set_reg8(r8::AL, ah6);
        }
    } else {
        c.run(0x381e, 6 + 2)?;
        c.set_reg(BX, sal);
        c.set_reg(DX, dx);
        c.set_reg(AX, w6);
        c.set_reg8(r8::AL, 0);
    }
    // 384Ah: the light's range by the place.
    let di = c.word(g::LAST_PLACE);
    let f = c.byte(di.wrapping_add(0xa));
    let (bx, cx) = if f & 1 != 0 {
        c.run(0x384a, 3 + 2)?;
        c.set_reg(DI, di);
        (0xa, 0x88)
    } else {
        c.run(0x384a, 3 + 1)?;
        c.set_reg(DI, di);
        c.call(entry::GET_MAP_POSITION, 0x3857)?;
        c.run(0x3857, 1)?;
        c.call(entry::MAP_FUNC, 0x385a)?;
        c.run(0x385a, 2)?;
        let di = c.reg(DI);
        let mut di = pure::dec(W, di);
        c.set_reg(DI, di);
        c.set_reg(CX, 4);
        let mut hit = false;
        for k in 0..4u16 {
            let v = c.byte_in(ES, di);
            let found = v & 0x30 == 0x10;
            c.run(0x385e, 5 + if found { 0 } else { 1 })?;
            c.set_reg8(r8::AL, v);
            di = pure::inc(W, di);
            c.set_reg(DI, di);
            let a = pure::and(B, v as u16, 0x30);
            c.set_reg8(r8::AL, a as u8);
            if found {
                hit = true;
                break;
            }
            c.set_reg(CX, 3 - k);
        }
        if hit {
            c.run(0x3872, 2)?;
            (0xa, 0x88)
        } else {
            c.run(0x386a, 3)?;
            (0x13, 0x42)
        }
    };
    c.set_reg(BX, bx);
    c.set_reg(CX, cx);
    c.run(0x3878, 9)?;
    let w6 = c.player().y;
    c.set_reg(AX, w6);
    let a = w6.swap_bytes();
    let w4 = c.player().x;
    let a = pure::xor(W, a, w4);
    let a = pure::inc(W, a);
    c.set_reg(AX, a);
    c.set_reg(DX, 0);
    c.m.cpu.mul_div(&mut c.m.hw, W, 6, bx as u32);
    let d = c.reg(DX);
    let a = pure::add(W, d, cx);
    c.set_reg(AX, a);
    c.jump(entry::OPEN_RESOURCE_AND_DRAW_SPRITE_0)
}

/// `loc_01c46`: a day passes. [`g::DAYS_IN_PHASE`] (reset when
/// [`g::GAME_PHASE`] changed, [`g::LAST_DAY_PHASE`] the last);
/// `loc_01d66`, `loc_01e43`; [`g::JESSICA_DAYS`] up from 1; the
/// spice: [`g::SPICE_INCOME`] = [`g::SPICE`] + [`g::SPICE_PAID`] -
/// [`g::SPICE_YESTERDAY`] (both taken, 0 below), its change against
/// [`g::SPICE_INCOME_BEFORE`] (kept) as a rise [`g::SPICE_INCOME_RISE`]
/// or a fall [`g::SPICE_INCOME_FALL`]; `loc_01cda`, the totals
/// (`loc_0c02e`, `loc_0bf26`); then with a random word (`loc_0e3cc`)
/// each smuggler ([`g::SMUGGLERS`], those with byte 0 below 14h) met (bit 3 of +2)
/// gets, for each of its five items out of stock but sold there (+9
/// negative), a new stock of the next 2 random bits.
///
/// `NATIVE_CHECK`: the native new day (`hand/native_day.rs`) runs on the
/// world before, and must give the world this one returns with.
pub fn new_day(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x1c46, "new day", |w, _| super::native_day::new_day(w), new_day_frame)
}

fn new_day_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::SS;
    entered(start, 0x1c46)?;
    let mut c = Ctx::new(m);
    let ph = c.progress().phase;
    let last = c.situation().last_day_phase;
    c.run(0x1c46, 5 + (ph != last) as u32 + 2)?;
    c.set_reg8(r8::AL, ph);
    c.set_reg8(r8::AH, ph);
    c.update_situation(|t| t.last_day_phase = ph);
    c.set_reg8(r8::AL, last);
    if ph != last {
        c.update_situation(|t| t.days_in_phase = 0);
    }
    let v = c.situation().days_in_phase;
    let v = pure::inc(B, v as u16);
    c.update_situation(|t| t.days_in_phase = v as u8);
    c.call(entry::FIX_CHARACTER_ROOMS, 0x1c5f)?;
    c.run(0x1c5f, 1)?;
    c.call(entry::PICK_ATTACK_LOCATION, 0x1c62)?;
    let d = c.situation().jessica_days.wrapping_add(1);
    let (shipped, spice, at_start, before) = (c.word(g::SPICE_PAID), c.economy().spice, c.word(g::SPICE_YESTERDAY), c.economy().income_before);
    let (stock, borrow) = super::spice_accounts::day_income(spice, shipped, at_start);
    let (fell, rose) = super::spice_accounts::income_change(before, stock);
    let loss = rose != 0;
    super::rule_paths::hit(c.m, "income: negative", borrow);
    super::rule_paths::hit(c.m, "income: fell", fell != 0);
    super::rule_paths::hit(c.m, "income: rose", rose != 0);
    c.run(0x1c62, 4 + (d >= 2) as u32 + 7 + borrow as u32 + 5 + if loss { 2 } else { 0 } + 3)?;
    c.set_reg8(r8::AL, d.wrapping_sub(1));
    let a = pure::inc(B, d.wrapping_sub(1) as u16);
    c.set_reg8(r8::AL, a as u8);
    if d >= 2 {
        c.update_situation(|t| t.jessica_days = d);
    }
    c.set_word(g::SPICE_PAID, 0);
    c.set_reg(BX, spice);
    c.set_word(g::SPICE_YESTERDAY, spice);
    let v = stock;
    c.update_economy(|t| t.income = v);
    c.update_economy(|t| t.income_before = v);
    let (gain, lost) = (fell, rose);
    c.set_reg(AX, gain);
    c.set_reg(BX, lost);
    c.update_economy(|t| t.income_fall = gain);
    c.update_economy(|t| t.income_rise = lost);
    c.call(entry::ESTIMATE_FIELD_SPICE, 0x1ca0)?;
    c.run(0x1ca0, 1)?;
    c.call(entry::UPDATE_TOTALS, 0x1ca3)?;
    c.run(0x1ca3, 1)?;
    c.call(entry::STATS_NUMBERS, 0x1ca6)?;
    c.run(0x1ca6, 1)?;
    let mut bx = math::random_word(&mut c, 0x1ca9)?;
    c.run(0x1ca9, 2)?;
    c.set_reg(BX, bx);
    let mut si = g::SMUGGLERS;
    c.set_reg(SI, si);
    loop {
        let f = super::smugglers::SmugglerAt(si).flags(&mut c);
        c.run(0x1cae, 2)?;
        if f & super::smugglers::smuggler_flag::MET != 0 {
            c.run(0x1cb4, 1)?;
            c.set_reg(BP, 4);
            let mut bp = 4u16;
            loop {
                let v = c.byte_in(SS, bp.wrapping_add(si).wrapping_add(4));
                let w = c.byte_in(SS, bp.wrapping_add(si).wrapping_add(9));
                let fill = super::smuggler_trade::restocks(v, w);
                super::rule_paths::hit(c.m, "restock: refilled", fill);
                let n = 2 + if v == 0 { 2 } else { 0 } + if fill { 5 } else { 0 } + 2;
                c.run(0x1cb7, n)?;
                if fill {
                    let (a, after) = super::smuggler_trade::restock_draw(bx);
                    bx = after;
                    c.set_reg(BX, bx);
                    let a = a as u16;
                    c.set_reg8(r8::AL, a as u8);
                    // SS is DS here: the smuggler's stock of kind BP.
                    match super::smugglers::index(si) {
                        Some(i) => c.update_smuggler(i, |s| s.stock[bp as usize] = a as u8),
                        None => {
                            let p = bp.wrapping_add(si).wrapping_add(4);
                            c.m.cpu.write8(&mut c.m.hw, SS, p, a as u8);
                            c.wrote(SS, p, 1);
                        }
                    }
                }
                bp = pure::dec(W, bp);
                c.set_reg(BP, bp);
                if bp & 0x8000 != 0 {
                    break;
                }
            }
        }
        si = pure::add(W, si, 0x11);
        let k = c.byte(si);
        c.run(0x1cd1, 3 + (k >= 0x14) as u32)?;
        c.set_reg(SI, si);
        if k >= 0x14 {
            return c.ret();
        }
    }
}

/// `create_save_cl` (B389): save slot CL ('1' + CL into the name at
/// 38A8h): the image made (`create_save_in_memory`), the day [2] put
/// before it, packed (`compress_sav`) into ES:2, the file named
/// (`loc_0f2fc`), then written (F27Ch, CX + 2 bytes from 0).
pub fn create_save_cl(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{DS, ES};
    entered(start, 0xb389)?;
    let mut c = Ctx::new(m);
    c.run(0xb389, 3)?;
    let cl = c.reg8(r8::CL);
    let cl = pure::add(B, cl as u16, 0x31);
    c.set_reg8(r8::CL, cl as u8);
    c.set_byte(g::SAVE_FILE_DIGIT, cl as u8);
    c.call(entry::CREATE_SAVE_IN_MEMORY, 0xb393)?;
    c.run(0xb393, 8)?;
    let d = c.game_time();
    c.set_reg(AX, d);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.sreg(ES);
    c.push(es);
    let v = c.pop();
    c.set_sreg(DS, v);
    let di = c.reg(DI);
    c.set_reg(SI, di);
    c.set_reg(DI, 0);
    c.stos(W);
    c.call(entry::COMPRESS_SAV, 0xb3a1)?;
    c.run(0xb3a1, 3)?;
    let v = c.pop();
    c.set_sreg(DS, v);
    video::copy_file_name(&mut c, 0x38a8, 0xb3a8)?;
    c.run(0xb3a8, 3)?;
    c.set_reg(DI, 0);
    let cx = c.reg(CX);
    let cx = pure::add(W, cx, 2);
    c.set_reg(CX, cx);
    c.jump(entry::WRITE_FILE)
}

/// [`create_save_cl`] called: the game saved to slot CL.
pub(super) fn save_to_slot(c: &mut Ctx, slot: u8, ret: u16) -> Result<(), Bail> {
    c.set_reg8(r8::CL, slot);
    c.call(entry::CREATE_SAVE_CL, ret)
}

/// `loc_0a03f`: a dialogue line's effects (`loc_0c85b`, unless the
/// dialogue is being skipped [47B6h]): its action (low nibble of [si],
/// the table at CS:A107h); its sentence noted for the log (with +2 bits
/// 2-3, once: [si] bit 7; the entry (SI - AA78h) / 4 with the speaker
/// [47C4h] * 8 in the high byte, at CS:[11BDh]); [19h] FFh, SI to the
/// next line (or FFFFh when [47A8h] was set). Then, with no talking
/// head and a speaker, the head (`loc_0978e`), the screen `loc_02ebf`
/// while [4774h], and unless [0EAh] is positive the next step: the
/// routine [227Eh] (taken, F66h left) between `loc_09efd` and
/// `loc_0e270`/`loc_0e283`. [28E7h] from [28E8h] unless [0FBh] is
/// negative. CF clear.
pub fn apply_dialogue_line(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa03f)?;
    super::dialogue::entry_said_a03f(&mut Ctx::new(m))
}

/// `loc_079ee`: the panel of place SI ([46EFh]): its frame 18E9h (for an
/// unvisited place, `loc_06917` ZF, sized by its height and the map
/// centre [4710h] set) as the overlay [0DBE0h] (`loc_07b0f` AL 2); the
/// text box from the frame (2244h; margins 0, 5, 0, 1; the picture box
/// 18F3h 3Dh square), `loc_07b1b`. Then the speaker: the troop leader
/// (0Ch) for a sietch (+3 bit 5) whose people are not all gone
/// (+0Ah bit 1, or `loc_05d36` CF clear), else the place's own (0Fh,
/// [4758h] SI, [476Ch] 0, by the head [22A6h] and pose [47D0h]); its
/// head set up (`loc_091a0`, `loc_0c0f4`), its colours [46D2h]/[46D4h]
/// from 22B9h, its face drawn in 47D4h (the sprite list [47CAh],
/// `loc_09d6a`), the rect shown (`loc_0c4aa`), then `open_onmap_resource`.
pub fn open_place_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{CF as CARRY, SS};
    entered(start, 0x79ee)?;
    let mut c = Ctx::new(m);
    c.run(0x79ee, 2)?;
    let si = c.reg(SI);
    c.update_map_selection(|t| t.selected = si);
    let troop_particle_found = troops::troop_particle_found(&mut c, 0x79f5)?;
    if troop_particle_found {
        let di = c.reg(DI);
        let h = c.word(di.wrapping_add(2));
        let low = (h as i16) < 0x4c;
        c.run(0x79f5, 2 + 4 + if low { 2 } else { 0 } + 5 + 3)?;
        c.set_reg(SI, 0x18e9);
        c.set_reg(AX, 0x1e);
        c.set_reg(BX, 5);
        let (ax, bx) = if low { (0xe, 0x50) } else { (0x1e, 5) };
        c.set_reg(AX, ax);
        c.set_word(g::PLACE_PANEL_Y0, bx);
        let b = pure::add(W, bx, 0x43);
        c.set_reg(BX, b);
        c.set_word(g::PLACE_PANEL_Y1, b);
        c.set_word(g::PLACE_BOX, 0x5c);
        c.set_word(g::PLACE_BOX_TOP, ax);
    } else {
        c.run(0x79f5, 2 + 3)?;
        c.set_reg(SI, 0x18e9);
    }
    c.set_word(g::SPRITE_LIST, 0x18e9);
    c.set_reg8(r8::AL, 2);
    c.call(entry::REDRAW_PANEL_BOX, 0x7a27)?;
    c.run(0x7a27, 23)?;
    c.set_reg(DI, 0x18e9);
    c.set_reg(SI, 0x18f3);
    let dx = c.word(g::PLACE_PANEL);
    let bx = c.word(g::PLACE_PANEL_Y0);
    c.set_reg(AX, dx);
    let a = pure::add(W, dx, 0x49);
    c.set_reg(AX, a);
    c.set_word(g::MAP_BOX, a);
    let bx = pure::add(W, bx, 3);
    c.set_reg(BX, bx);
    c.set_word(g::MAP_BOX_Y, bx);
    c.update_text_box(|t| t.margins[0] = 0);
    c.update_text_box(|t| t.margins[1] = 5);
    c.update_text_box(|t| t.margins[2] = 0);
    let a = pure::inc(W, 0);
    c.set_reg(AX, a);
    c.update_text_box(|t| t.margins[3] = 1);
    let dx = pure::add(W, dx, 4);
    c.set_word(g::PLACE_PICTURE_BOX, dx);
    c.set_word(g::PLACE_PICTURE_BOX_Y0, bx);
    let dx = pure::add(W, dx, 0x3d);
    c.set_reg(DX, dx);
    let bx = pure::add(W, bx, 0x3d);
    c.set_reg(BX, bx);
    c.set_word(g::PLACE_PICTURE_BOX_X1, dx);
    c.set_word(g::PLACE_PICTURE_BOX_Y1, bx);
    c.call(entry::FILL_AND_OUTLINE, 0x7a6a)?;
    let si = c.map_selection().selected;
    let k = c.byte(si.wrapping_add(3));
    let sietch = k & 0x20 != 0;
    let mut troop = false;
    if sietch {
        let di = c.word(si.wrapping_add(4));
        let f = c.byte(di.wrapping_add(0xa));
        c.run(0x7a6a, if f & 2 != 0 { 3 + 3 } else { 3 + 3 + 1 })?;
        if f & 2 != 0 {
            c.set_reg(SI, si);
            c.set_reg(DI, di);
            troop = true;
        } else {
            c.set_reg(SI, si);
            c.set_reg(DI, di);
            c.call(entry::LOCATION_KIND_CHECK, 0x7a80)?;
            let cf = c.flag(CARRY);
            c.run(0x7a80, 1)?;
            troop = !cf;
        }
    } else {
        c.run(0x7a6a, 3)?;
        c.set_reg(SI, si);
    }
    let (ax, bp) = if troop {
        c.run(0x7a82, 3)?;
        c.set_reg(AX, 0xc);
        c.update_conversation(|t| t.talker = 0xc);
        c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x7a8b)?;
        c.run(0x7a8b, 1)?;
        c.call(entry::UPDATE_SCREEN_PALETTE, 0x7a8e)?;
        c.run(0x7a8e, 3)?;
        c.set_reg(AX, 0xc);
        c.set_reg(BP, 0);
        (0xcu16, 0u16)
    } else {
        c.run(0x7a96, 5)?;
        c.set_reg(AX, 0xf);
        c.update_conversation(|t| t.talker = 0xf);
        let si = c.reg(SI);
        c.set_word(g::CHARACTER_15_TROOPS, si);
        c.set_byte(g::CHARACTER_15_SLOT, 0);
        c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x7aa8)?;
        c.run(0x7aa8, 1)?;
        c.call(entry::UPDATE_SCREEN_PALETTE, 0x7aab)?;
        c.run(0x7aab, 9)?;
        let h = c.word(g::LOADED_HEAD);
        let a = pure::sub(W, h, 0xe);
        let a = pure::shl1(W, a, 2);
        c.set_reg(AX, a);
        let p = c.dialogue_text().sentence_kind;
        let b = pure::dec(B, p as u16);
        c.set_reg8(r8::BL, b as u8);
        let bx = pure::shl1(W, b, 1);
        c.set_reg(BX, bx);
        c.set_reg(BP, bx);
        (a, bx)
    };
    c.run(0x7ac1, 21)?;
    let s = pure::add(W, 0x22b9, ax);
    c.set_reg(SI, s);
    let a = c.lods(W, pc::cpu::DS);
    c.set_word(g::HEAD_OFFSET_X, a);
    let a = c.lods(W, pc::cpu::DS);
    c.set_word(g::HEAD_OFFSET_Y, a);
    let ds = c.sreg(pc::cpu::DS);
    c.push(ds);
    let base = c.word_in(SS, 0x47ca);
    c.set_reg(SI, base);
    let seg = c.word_in(SS, 0xdbb2);
    c.set_sreg(pc::cpu::DS, seg);
    let off = c.word_at(seg, bp.wrapping_add(base));
    let s = pure::add(W, base, off);
    c.set_reg(SI, s);
    let dx = c.word_in(SS, 0x18f3);
    let bx = c.word_in(SS, 0x18f5);
    let bx = pure::inc(W, bx);
    let dx = pure::inc(W, dx);
    c.set_word_in(SS, g::SCRATCH_RECT, dx);
    c.set_word_in(SS, 0x47d6, bx);
    let dx = pure::add(W, dx, 0x3b);
    c.set_reg(DX, dx);
    let bx = pure::add(W, bx, 0x3b);
    c.set_reg(BX, bx);
    c.set_word_in(SS, 0x47d8, dx);
    c.set_word_in(SS, 0x47da, bx);
    c.call(entry::SAY_PHRASE_LIST, 0x7b05)?;
    c.run(0x7b05, 3)?;
    let v = c.pop();
    c.set_sreg(pc::cpu::DS, v);
    screen::copy_rect_to_screen(&mut c, 0x47d4, 0x7b0c)?;
    c.run(0x7b0c, 1)?;
    c.jump(entry::OPEN_ONMAP_RESOURCE)
}

/// `loc_02806`: `loc_0274e`, `loc_0275f` with AL 2, the incoming call
/// for 14h steps (`comm_animate_incoming_call`), `loc_0aba9`, then
/// `loc_0275f` with AL 1.
pub fn comm_ring_incoming_call(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2806)?;
    let mut c = Ctx::new(m);
    c.run(0x2806, 1)?;
    c.call(entry::COMM_DRAW_PANELS, 0x2809)?;
    c.run(0x2809, 2)?;
    c.set_reg8(r8::AL, 2);
    c.call(entry::COMM_DRAW_GLOW, 0x280e)?;
    c.run(0x280e, 2)?;
    c.set_reg(CX, 0x14);
    c.call(entry::COMM_ANIMATE_INCOMING_CALL, 0x2814)?;
    c.run(0x2814, 1)?;
    c.call(entry::WAIT_VOICE_DONE, 0x2817)?;
    c.run(0x2817, 2)?;
    c.set_reg8(r8::AL, 1);
    c.jump(entry::COMM_DRAW_GLOW)
}

/// `loc_028a1`: [47A9h] AL; `comm_fade_in_glow`, `loc_0c49a`,
/// `loc_0aba9`, then transition 8 with BP 28B5h.
pub fn comm_open_caller(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x28a1)?;
    let mut c = Ctx::new(m);
    c.run(0x28a1, 2)?;
    let al = c.reg8(r8::AL);
    c.update_conversation(|t| t.caller = al);
    c.call(entry::COMM_FADE_IN_GLOW, 0x28a7)?;
    c.run(0x28a7, 1)?;
    c.call(entry::GFX_COPY_FRAMEBUFFER_TO_SCREEN, 0x28aa)?;
    c.run(0x28aa, 1)?;
    c.call(entry::WAIT_VOICE_DONE, 0x28ad)?;
    c.run(0x28ad, 3)?;
    c.set_reg(BP, 0x28b5);
    c.set_reg8(r8::AL, 8);
    c.jump(entry::TRANSITION_AL)
}

/// `loc_02c92`: transition 6 into the talk screen (BP 2C9Ah, `transition`), after the speaker [47C4h] is chosen.
pub fn transition_to_talk_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2c92)?;
    let mut c = Ctx::new(m);
    c.run(0x2c92, 3)?;
    c.set_reg8(r8::AL, 6);
    c.set_reg(BP, 0x2c9a);
    c.jump(entry::TRANSITION_AL)
}

/// `loc_0780a`: the place SI's panel (`loc_07c63`): the screen 2122h
/// past the shown count [1176h]; else 214Ah for an inhabited place
/// ([si+3] bit 5, but kind 22h) without bit 6, or 210Ah with its title
/// 52h (53h unless [46F3h]) and `loc_07847`. Then the screen pushed
/// (BX 8751h: `loc_0d323`) and `open_onmap_resource`.
pub fn open_selection_orders_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::SS;
    entered(start, 0x780a)?;
    let mut c = Ctx::new(m);
    c.run(0x780a, 1)?;
    let distance = troops::distance_to_map_position(&mut c, 0x780d)?;
    let (ax, si) = (distance, c.reg(SI));
    let shown = c.word(g::REACH);
    let k = c.byte(si.wrapping_add(3));
    let past = ax > shown;
    let inhab = k & 0x20 == 0 || k == 0x22;
    let b6 = k & 0x40 != 0;
    let mut n = 3;
    let mut bp = 0x2122;
    if !past {
        n += 3;
        if k & 0x20 != 0 {
            n += 2;
        }
        if inhab {
            n += 3;
            bp = 0x214a;
            if !b6 {
                n += 6;
                bp = 0x210a;
            }
        }
    }
    let calls = !past && inhab && !b6;
    c.run(0x780d, n + if calls { 0 } else { 2 })?;
    c.set_reg(BP, 0x2122);
    if !past {
        c.set_reg8(r8::AL, k);
        if inhab {
            c.set_reg(BP, 0x214a);
            if !b6 {
                c.set_reg(BP, 0x210a);
                let f = c.map_selection().map_screen;
                c.cmp(B, f as u16, 1);
                let a = c.adc(W, 0x52, 0);
                c.set_reg(AX, a);
                c.set_word_in(SS, 0x210a + 0x12, a);
                c.call(entry::TROOP_ORDERS_MENU, 0x783e)?;
                c.run(0x783e, 2)?;
            }
        }
    }
    let _ = bp;
    c.set_reg(BX, 0x8751);
    c.call(entry::PUSH_SCREEN, 0x7844)?;
    c.run(0x7844, 1)?;
    c.jump(entry::OPEN_ONMAP_RESOURCE)
}

/// `loc_00f95`: time moved on to AX: `loc_0390a`, `loc_04d00`,
/// `loc_0b2be`, the hours passed (CX = AX - [2]) applied (`loc_00fd9`),
/// the mouse hidden, the frieze redrawn (`loc_0189a` with AL 2Ah), then
/// D763h.
pub fn advance_time_to(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0f95)?;
    let mut c = Ctx::new(m);
    c.run(0x0f95, 2)?;
    let ax = c.reg(AX);
    c.push(ax);
    c.call(entry::FINISH_SKY_FADE, 0x0f99)?;
    c.run(0x0f99, 1)?;
    c.call(entry::STOP_ALARM_TASK, 0x0f9c)?;
    c.run(0x0f9c, 1)?;
    c.call(entry::START_CLOCK, 0x0f9f)?;
    c.run(0x0f9f, 3)?;
    let v = c.pop();
    let t = c.game_time();
    let n = pure::sub(W, v, t);
    time::run_clock(&mut c, n, 0x0fa7)?;
    c.run(0x0fa7, 1)?;
    c.call(entry::CALL_RESTORE_CURSOR, 0x0faa)?;
    c.run(0x0faa, 2)?;
    redraw_room(&mut c, 0x2a, 0x0faf)?;
    c.run(0x0faf, 1)?;
    c.jump(entry::DRAW_GAUGES)
}

/// `loc_00d8e`: the game is over ([`g::GAME_ENDING`]; not while a message
/// plays, [47A9h], and once only, bit 7): flags cleared; on the map view
/// ([0FBh] negative) only the mouse hidden and 186Bh. Else the panel's
/// buttons, `loc_00d45`, the mouse hidden, `loc_098e6`; the time 16C5h,
/// its video (`loc_00e66`), [11CAh] 1, `loc_09f40`; the ending
/// (taken, 80h left): its words (BAh + it, `loc_09901`,
/// `loc_088af`), the frame 2254h (`loc_07b1b`), `loc_0da53`; for an ending
/// told by a face (the byte at 225Dh + it), its head drawn into the frame
/// (`loc_091a0`, the last sprite of [0DBB0h] less 3 at the frame + 1:
/// `loc_0c2fd`, the next `loc_0c22f`, far [3935h]) and `loc_09efd`.
/// Then `loc_0c4cd`, [4727h] 0, `loc_0d741`, [47A7h] 1, the screen
/// pushed (BP 20A2h, BX F66h) and the mouse drawn again.
pub fn show_game_over(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x0d8e)?;
    let mut c = Ctx::new(m);
    let comm = c.conversation().caller;
    if comm != 0 {
        c.run(0x0d8e, 3)?;
        return c.ret();
    }
    let k = c.byte(g::GAME_ENDING);
    if k & 0x80 != 0 {
        c.run(0x0d8e, 2 + 3 + 1)?;
        c.set_reg(AX, 0);
        return c.ret();
    }
    let map_ui = c.situation().map_interface;
    c.run(0x0d8e, 2 + 3 + 4 + 1)?;
    c.set_reg(AX, 0);
    c.set_byte(g::REDRAW, 0);
    c.update_map_view(|t| t.changes = 0);
    if map_ui & 0x80 != 0 {
        c.call(entry::CALL_RESTORE_CURSOR, 0x0dad)?;
        c.run(0x0dad, 1)?;
        return c.jump(entry::TOGGLE_MAP_SCREEN);
    }
    for (at, to, ret) in [(0x0db0u16, 0xd2bdu16, 0x0db3u16), (0x0db3, 0x0d45, 0x0db6), (0x0db6, 0xdbb2, 0x0db9), (0x0db9, 0x98e6, 0x0dbc)] {
        if at != 0x0db0 {
            c.run(at, 1)?;
        }
        c.call(to, ret)?;
    }
    c.run(0x0dbc, 2)?;
    c.update_clock(|k| k.time = 0x16c5);
    c.call(entry::PLAY_GAME_OVER_VIDEO, 0x0dc5)?;
    c.run(0x0dc5, 2)?;
    c.update_travel(|t| t.held = 1);
    c.call(entry::SPEAKER_TEXT_SETUP, 0x0dcd)?;
    c.run(0x0dcd, 7)?;
    c.update_conversation(|t| t.talker = 0xffff);
    let who = c.byte(g::GAME_ENDING);
    c.set_byte(g::GAME_ENDING, 0x80);
    let ax = who as u16;
    c.push(ax);
    c.set_reg(AX, ax + 0xba);
    c.call(entry::HIDE_TEXT_BOX, 0x0de2)?;
    c.run(0x0de2, 1)?;
    c.call(entry::SHOW_PHRASE, 0x0de5)?;
    c.run(0x0de5, 1)?;
    c.call(entry::HIDE_TEXT_BOX, 0x0de8)?;
    c.run(0x0de8, 2)?;
    gfx::fill_and_outline_rect(&mut c, 0x2254, 0x0dee)?;
    c.run(0x0dee, 1)?;
    c.call(entry::CLEAR_FRAME_TASKS, 0x0df1)?;
    let sp = c.reg(pc::cpu::SP);
    let who = c.word_in(pc::cpu::SS, sp);
    let face = c.byte(g::ENDING_FACES.wrapping_add(who & 0xff));
    c.run(0x0df1, 5 + if face & 0x80 != 0 { 0 } else { 1 })?;
    let v = c.pop();
    c.set_reg(AX, v);
    c.set_reg(BX, 0x225d);
    c.set_reg8(r8::AL, face);
    if face & 0x80 == 0 {
        c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x0dfd)?;
        c.run(0x0dfd, 10)?;
        let (s, e) = (c.word(g::SPRITE_SHEET), c.word(g::SPRITE_SHEET + 2));
        c.set_reg(SI, s);
        c.set_sreg(ES, e);
        // The face: the sheet's sprite count / 2 - 3, at the box + 1.
        let face = (c.lods(W, ES) >> 1).wrapping_sub(3);
        c.set_reg(AX, face);
        let x = c.word(g::ENDING_FRAME).wrapping_add(1);
        c.set_reg(DX, x);
        let y = c.word(g::ENDING_FRAME_Y0).wrapping_add(1);
        c.set_reg(BX, y);
        c.push(face);
        c.call(entry::DRAW_SPRITE, 0x0e16)?;
        c.run(0x0e16, 3)?;
        let face = c.pop().wrapping_add(1);
        c.set_reg(AX, face);
        c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0x0e1b)?;
        c.interp(0x0e1b, 0x0e1f)?;
        c.run(0x0e1f, 1)?;
        c.call(entry::START_TEXT_VOICE, 0x0e22)?;
    }
    c.run(0x0e22, 1)?;
    c.call(entry::GFX_COPY_WHOLE_FRAMEBUF_TO_SCREEN, 0x0e25)?;
    c.run(0x0e25, 2)?;
    c.update_flight(|t| t.flying = 0);
    c.call(entry::DRAW_PANEL_BUTTON_FRAME, 0x0e2d)?;
    c.run(0x0e2d, 4)?;
    c.update_conversation(|t| t.scene_count = 1);
    c.set_reg(BP, 0x20a2);
    c.set_reg(BX, 0xf66);
    c.call(entry::PUSH_SCREEN, 0x0e3b)?;
    c.run(0x0e3b, 1)?;
    c.jump(entry::DRAW_MOUSE)
}

/// `loc_06a33`: job 3 (AL) for the shown troop, its bits 2-3 kept (`loc_06a35`).
pub fn set_shown_troop_job_3(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6a33)?;
    let mut c = Ctx::new(m);
    c.run(0x6a33, 1)?;
    c.set_reg8(r8::AL, 3);
    c.jump(entry::SET_SHOWN_TROOP_JOB_KEEPING_BITS)
}

/// `loc_06a35`: `loc_068eb` (AX kept), then CL the record's kind bits
/// ([si+3] & 0Ch) with AL, on at 6A89h.
pub fn set_shown_troop_job_keeping_bits(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6a35)?;
    let mut c = Ctx::new(m);
    c.run(0x6a35, 2)?;
    let ax = c.reg(AX);
    c.push(ax);
    let troop = troops::shown_troop_record(&mut c, 0x6a39)?;
    c.run(0x6a39, 5)?;
    let v = c.pop();
    c.set_reg(AX, v);
    let k = c.byte(troop.0.wrapping_add(3));
    let cl = pure::and(B, k as u16, 0xc);
    let cl = pure::or(B, cl, v & 0xff);
    c.set_reg8(r8::CL, cl as u8);
    c.jump(entry::CHANGE_SHOWN_TROOP_JOB)
}

/// `loc_06a89`: `loc_068eb`; when the record SI's kind ([si+3] low
/// nibble) is not CL it is changed to it (`loc_06acb` with [si+12h], the
/// panel refreshed: `loc_0a1c4`, `loc_07bb9` AL 0Ah, `loc_0a1e2`); if
/// that is refused (ZF) the old kind's `loc_0693b` decides whether
/// [si+19h] bit 7 is cleared, else [si+12h] is put back and set again.
/// Then `loc_0d2e2`.
pub fn change_shown_troop_job(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x6a89, "order job", |w, r| { let _ = &r; super::native_script::order_shown_check(w, r.cx as u8) }, change_shown_troop_job_frame)
}

fn change_shown_troop_job_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    
    entered(start, 0x6a89)?;
    let mut c = Ctx::new(m);
    c.run(0x6a89, 1)?;
    let troop = troops::shown_troop_record(&mut c, 0x6a8c)?;
    let si = troop.0;
    let k = Troop(si).state(&mut c);
    let cl = c.reg8(r8::CL);
    let same = k & 0xf == cl;
    c.run(0x6a8c, 4 + if same { 1 } else { 4 })?;
    c.set_reg8(r8::AL, k);
    let a = pure::and(B, k as u16, 0xf);
    c.set_reg8(r8::AL, a as u8);
    if same {
        return c.jump(entry::LEAVE_AND_FADE);
    }
    let w3 = c.word(si.wrapping_add(3));
    c.push(w3);
    c.push(si);
    let w12 = Troop(si).word_12(&mut c);
    c.push(w12);
    c.call(entry::GIVE_TROOP_JOB_UNLESS_SAME, 0x6a9f)?;
    c.run(0x6a9f, 1)?;
    c.call(entry::ALLOW_SCRIPTED_ACTION, 0x6aa2)?;
    c.run(0x6aa2, 2)?;
    c.set_reg8(r8::AL, 0xa);
    c.call(entry::COMMENT_ON_TROOP, 0x6aa7)?;
    c.run(0x6aa7, 1)?;
    let scripted_action_allowed = story::scripted_action_allowed(&mut c, 0x6aaa)?;
    c.run(0x6aaa, 4 + if scripted_action_allowed { 1 } else { 2 })?;
    let ax = c.pop();
    c.set_reg(AX, ax);
    let si = c.pop();
    c.set_reg(SI, si);
    let cx = c.pop();
    c.set_reg(CX, cx);
    if scripted_action_allowed {
        let activity = troops::activity(&mut c, 0x6abb)?;
        c.run(0x6abb, 2 + if (activity as u8) == 0 { 1 } else { 3 })?;
        if (activity as u8) != 0 {
            let si = c.reg(SI);
            let v = Troop(si).equipment(&mut c);
            let v = pure::and(B, v as u16, 0x7f);
            Troop(si).set_equipment(&mut c, v as u8);
        }
        return c.jump(entry::LEAVE_AND_FADE);
    }
    Troop(si).set_word_12(&mut c, ax);
    c.call(entry::GIVE_TROOP_JOB_UNLESS_SAME, 0x6ab5)?;
    c.run(0x6ab5, 1)?;
    c.jump(entry::LEAVE_AND_FADE)
}

/// `loc_049d9`: the map redrawn: with [`g::MAP_MODE`] negative on through [46EDh]; else the zoomed map (`loc_049a0`), then its points (4A5Ah).
pub fn redraw_map_view(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x49d9)?;
    let mut c = Ctx::new(m);
    let f = c.map_view().mode;
    if f & 0x80 != 0 {
        c.run(0x49d9, 3)?;
        c.cmp(B, f as u16, 0); // the indirect jump's target could see these
        let to = c.map_view().redraw;
        return c.jump(to);
    }
    c.run(0x49d9, 3)?;
    c.call(entry::ZOOMED_MAP_REDRAW_HANDLER, 0x49e3)?;
    c.run(0x49e3, 1)?;
    c.jump(entry::DRAW_MAP_POINTS)
}

/// `create_save_in_memory` (B427): the save image at ES:100h (CX 578h
/// pages checked first: `alloc_check_cx_pages_available`): the map's
/// 2-bit cells packed four to a byte (C5FCh bytes from [0DCFEh]), then
/// A2h bytes from CS:AAh, 11F8h from DS:AA76h and 1261h from DS:0. CX
/// 567Ah, DI kept.
pub fn create_save_in_memory(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{CS, DS, ES};
    entered(start, 0xb427)?;
    let mut c = Ctx::new(m);
    super::map_cells::own(&mut c);
    super::book::own(&mut c);
    c.run(0xb427, 2)?;
    files::make_room(&mut c, 0x578, 0xb42d)?;
    c.run(0xb42d, 9)?;
    c.set_reg(DI, 0x100);
    c.push(0x100);
    let es = c.sreg(ES);
    c.push(es);
    let ds = c.sreg(DS);
    c.push(ds);
    let (s, seg) = (c.word(g::MAP_GFX_DATA), c.word(g::MAP_GFX_SEGMENT));
    c.set_reg(SI, s);
    c.set_sreg(DS, seg);
    let si = c.reg(SI);
    c.xor(W, si, si);
    c.set_reg(SI, 0);
    let n = c.shr1(W, 0xc5fc, 2);
    c.set_reg(CX, n);
    for k in 0..n {
        c.run(0xb440, 28)?;
        c.set_reg8(r8::AH, 3);
        loop {
            let b = c.lods(B, DS);
            let a = c.shl1(B, b, 2);
            c.set_reg8(r8::AL, a as u8);
            let ax = c.reg(AX);
            let ax = c.shl1(W, ax, 2);
            c.set_reg(AX, ax);
            if c.flag(CF) {
                break;
            }
        }
        let ah = c.reg8(r8::AH);
        c.set_reg8(r8::AL, ah);
        c.stos(B);
        c.set_reg(CX, n - 1 - k);
    }
    let es = c.sreg(ES);
    super::save_image::check_map_part(&mut c, es, 0x100);
    c.run(0xb452, 5 + 0xa2 + 4 + 0x11f8 + 3 + 0x1261 + 4)?; // the `rep` iterations too
    let cs = c.sreg(CS);
    c.push(cs);
    let v = c.pop();
    c.set_sreg(DS, v);
    c.set_reg(SI, 0xaa);
    c.set_reg(CX, 0xa2);
    c.rep_counted(0xa4);
    let v = c.pop();
    c.set_sreg(DS, v);
    c.set_reg(SI, 0xaa76);
    c.set_reg(CX, 0x11f8);
    c.rep_counted(0xa4);
    super::save_image::count_blocks(&mut c);
    // DS:0-1260h, the story's part, from the Rust state
    // (`save_image::story_part`), as the `rep movsb` leaves it.
    c.set_reg(SI, 0);
    c.set_reg(CX, 0x1261);
    let img = super::save_image::story_part(&mut c, 0x1261);
    let di = c.reg(DI);
    for (k, &v) in img.iter().enumerate() {
        c.m.cpu.write8(&mut c.m.hw, ES, di.wrapping_add(k as u16), v);
    }
    c.wrote(ES, di, 0x1261);
    c.set_reg(SI, 0x1261);
    c.set_reg(DI, di.wrapping_add(0x1261));
    c.set_reg(CX, 0);
    let v = c.pop();
    c.set_sreg(ES, v);
    let v = c.pop();
    c.set_reg(DI, v);
    c.set_reg(CX, 0x567a);
    c.ret()
}

/// `loc_04795`: with a talking head (not [46EBh] negative): for AL 4
/// (from 47CEh) the night's end: `loc_0ce53`, the flag [4732h] taken;
/// when it was set, `loc_0181e`, [4731h] FFh, the screen saved, the room
/// drawn (`loc_037b2`), `loc_0c412`, `loc_05ba0`, [4731h] 0, sound 6,
/// then the steps (CL 1: `loc_047fb`). Else the dialogue closed
/// (`loc_098af`), [0CEE8h] 0, phase 50h (`set_game_phase`), [0E8h] 0,
/// the frieze, transition 10h with BP 4913h, the video (`loc_0491c`,
/// [227Dh] 1 meanwhile), and the music stopped (`loc_0ac14`).
pub fn run_night_sequence(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4795)?;
    let mut c = Ctx::new(m);
    let f = c.map_view().mode;
    if f & 0x80 != 0 {
        c.run(0x4795, 3)?;
        return c.ret();
    }
    let al = c.reg8(r8::AL);
    if al == 4 {
        c.run(0x4795, 5)?;
        c.call(entry::PRELOAD_RESOURCES_63_TO_68, 0x47d1)?;
        let old = c.byte(g::SAL_FLAGS);
        let set = old & 0x80 != 0;
        c.run(0x47d1, 4 + if set { 1 } else { 1 })?;
        c.set_byte(g::SAL_FLAGS, 0);
        let v = pure::shl1(B, old as u16, 1);
        c.set_reg8(r8::AL, v as u8);
        if !set {
            return c.ret();
        }
        c.call(entry::UI_HEAD_ANIMATE_DOWN, 0x47de)?;
        c.run(0x47de, 2)?;
        c.set_byte(g::ORNI_SPEED, 0xff);
        c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x47e6)?;
        c.run(0x47e6, 1)?;
        c.call(entry::DRAW_ROOM, 0x47e9)?;
        c.run(0x47e9, 1)?;
        c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x47ec)?;
        c.run(0x47ec, 1)?;
        c.call(entry::COPY_GAME_AREA_RECT_TO_UNKNOWN_RECT, 0x47ef)?;
        c.run(0x47ef, 3)?;
        c.set_byte(g::ORNI_SPEED, 0);
        audio::start_voc(&mut c, 6, 0x47f9)?;
        c.run(0x47f9, 1)?;
        c.set_reg8(r8::CL, 1);
        return c.jump(entry::STEP_ORNI_ROTOR);
    }
    c.run(0x4795, 5)?;
    c.call(entry::CLOSE_DIALOGUE, 0x47a3)?;
    c.run(0x47a3, 3)?;
    c.set_byte(g::KEY_HIT, 0);
    story::raise_phase(&mut c, 0x50, 0x47ad)?;
    c.run(0x47ad, 2)?;
    c.update_situation(|t| t.head_animation_step = 0);
    c.call(entry::UI_DRAW_HEAD_AND_SHOULDERS, 0x47b5)?;
    c.run(0x47b5, 3)?;
    screen::transition_drawn(&mut c, entry::LOAD_NIGHT_VIDEO_FIRST_FRAME, 0x10, 0x47bd)?;
    c.run(0x47bd, 2)?;
    c.set_byte(g::CINEMATIC, 1);
    c.call(entry::PLAY_NIGHT_VIDEO, 0x47c5)?;
    c.run(0x47c5, 2)?;
    c.set_byte(g::CINEMATIC, 0);
    c.jump(entry::PCM_STOP_VOC)
}

/// `loc_05692`: the map's place panel: `loc_05605`; without a place (DI
/// 0) on at 563Eh; else its type and name (`draw_string_location_type`,
/// `draw_location_name`, colour F5FEh, 62h,6 further, `loc_0d05f`
/// between); for a sietch (DI from 138h, not kind 21h) its troops counted
/// (`loc_06639`, BP 5728h): none goes to 571Ah, else three figures
/// (`loc_056ed` AX 0, 1, 2 with BL CH, CL) at [4710h] + 71h, the colour
/// [0DBE4h] 3 less, after `open_onmap_resource`. Without them 5719h.
pub fn draw_map_place_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5692)?;
    let mut c = Ctx::new(m);
    c.run(0x5692, 2)?;
    let di = c.reg(DI);
    c.push(di);
    c.call(entry::CLEAR_MAP_HEADER, 0x5696)?;
    let di = c.pushed(0);
    c.run(0x5696, if di == 0 { 3 } else { 3 + 4 })?;
    c.restore(&[DI]);
    if di == 0 {
        return c.jump(entry::ZOOM_LEGEND);
    }
    let bx = c.reg(BX);
    let bx = pure::add(W, bx, 0x62);
    c.set_reg(BX, bx);
    let dx = c.reg(DX);
    let dx = pure::add(W, dx, 6);
    c.set_reg(DX, dx);
    c.set_reg(CX, 0xf5fe);
    c.call(entry::DRAW_STRING_LOCATION_TYPE, 0x56a7)?;
    c.run(0x56a7, 1)?;
    c.call(entry::FONT_GET_DRAW_POSITION, 0x56aa)?;
    c.run(0x56aa, 2)?;
    c.set_reg(CX, 0xf5fe);
    c.call(entry::DRAW_LOCATION_NAME, 0x56b0)?;
    let di = c.reg(DI);
    let kind = Location(di).kind(&mut c);
    if di < 0x138 {
        c.run(0x56b0, 2)?;
        return c.jump(0x5719);
    }
    if kind == 0x21 {
        c.run(0x56b0, 4)?;
        return c.jump(0x5719);
    }
    c.run(0x56b0, 4 + 4)?;
    c.set_reg(BX, 0);
    c.set_reg(CX, 0);
    troops::run_for_location_troops(&mut c, entry::COUNT_BY_JOB, 0x56c6)?;
    let (cx, bx) = (c.reg(CX), c.reg(BX));
    let none = cx | bx == 0;
    c.run(0x56c6, 5 + if none { 0 } else { 1 })?;
    let d = c.word(g::PLACE_BOX);
    let d = pure::add(W, d, 0x71);
    c.set_reg(DX, d);
    c.set_reg(AX, cx);
    let a = pure::or(W, cx, bx);
    c.set_reg(AX, a);
    if none {
        return c.jump(entry::DRAW_NO_TROOPS);
    }
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x56d6)?;
    c.run(0x56d6, 3)?;
    let v = c.byte(g::TEXT_COLOUR);
    let v = pure::sub(B, v as u16, 3);
    c.set_byte(g::TEXT_COLOUR, v as u8);
    c.set_reg(AX, 0);
    c.call(entry::DRAW_MAP_LABEL, 0x56e0)?;
    c.run(0x56e0, 3)?;
    let ch = c.reg8(r8::CH);
    c.set_reg8(r8::BL, ch);
    c.set_reg(AX, 1);
    c.call(entry::DRAW_MAP_LABEL, 0x56e8)?;
    c.run(0x56e8, 2)?;
    let cl = c.reg8(r8::CL);
    c.set_reg8(r8::BL, cl);
    c.set_reg(AX, 2);
    c.jump(entry::DRAW_MAP_LABEL)
}

/// `loc_00981`: `loc_008f0`, the room drawn (`loc_037b2`), then on into
/// `copy_active_framebuffer_to_framebuffer_2`.
pub fn set_place_and_draw_room(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0981)?;
    let mut c = Ctx::new(m);
    c.run(0x0981, 1)?;
    c.call(entry::SET_CURRENT_PLACE, 0x0984)?;
    c.run(0x0984, 1)?;
    c.call(entry::DRAW_ROOM, 0x0987)?;
    c.run(0x0987, 1)?;
    c.jump(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2)
}

/// `loc_04913` (BP of the night's transition): HNM 0Eh's first frame
/// (`hnm_load_first_frame`), then on into `set_sky_palette`.
pub fn load_night_video_first_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4913)?;
    let mut c = Ctx::new(m);
    c.run(0x4913, 2)?;
    c.set_reg(AX, 0x0e);
    c.call(entry::HNM_LOAD_FIRST_FRAME, 0x4919)?;
    c.run(0x4919, 1)?;
    c.jump(entry::SET_SKY_PALETTE)
}

/// `loc_0a1d0`: [47A5h] FFh.
pub fn set_47a5_ff(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa1d0)?;
    let mut c = Ctx::new(m);
    c.run(0xa1d0, 2)?;
    c.update_conversation(|t| t.flag_47a5 = 0xff);
    c.ret()
}

/// `loc_0a1dc`: [47A5h] 80h.
pub fn set_47a5_80(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa1dc)?;
    let mut c = Ctx::new(m);
    c.run(0xa1dc, 2)?;
    c.update_conversation(|t| t.flag_47a5 = 0x80);
    c.ret()
}

/// `loc_0a1ed`: [`g::ENDGAME_STAGE`] + 1 unless bit 80h of the byte at SI.
pub fn count_0a1ed(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa1ed)?;
    let mut c = Ctx::new(m);
    let si = c.reg(SI);
    let b = c.byte(si);
    let set = b & 0x80 != 0;
    c.run(0xa1ed, if set { 3 } else { 4 })?;
    if !set {
        let v = c.economy().endgame_stage;
        let v = pure::inc(B, v as u16);
        c.update_economy(|t| t.endgame_stage = v as u8);
    }
    c.ret()
}

/// `loc_080c7`: a bare `ret` (a callback that does nothing).
pub fn empty_callback(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x80c7)?;
    let mut c = Ctx::new(m);
    c.run(0x80c7, 1)?;
    c.ret()
}


/// `loc_02c9a`: [0E8h] 0, `loc_0c2f2` with AL 23h, the
/// screen copied to framebuffer 2, `loc_096d8` with the state [47C4h];
/// [1BEAh], [1BF8h], [46DFh] 0; the task C0B6h removed and the task
/// 2CC7h added (`add_frame_task`, BP 6).
pub fn set_up_talk_screen(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2c9a)?;
    let mut c = Ctx::new(m);
    c.run(0x2c9a, 3)?;
    c.update_situation(|t| t.head_animation_step = 0);
    gfx::draw_resource_sprite_0(&mut c, 0x23, 0x2ca4)?;
    c.run(0x2ca4, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x2ca7)?;
    c.run(0x2ca7, 2)?;
    let state = c.conversation().talker;
    dialogue::speak_as(&mut c, state, 0x2cad)?;
    c.run(0x2cad, 6)?;
    c.set_reg(AX, 0);
    c.set_word(g::TEXT_BOX_FLAGS, 0);
    c.set_word(g::HEAD_BOX_FLAGS, 0);
    c.set_byte(g::SKY_PALETTE_SET, 0);
    tasks::remove_task(&mut c, entry::ROOM_FRAME_TASK, 0x2cbe)?;
    c.run(0x2cbe, 3)?;
    c.set_reg(SI, 0x2cc7);
    c.set_reg(BP, 6);
    c.jump(entry::ADD_FRAME_TASK)
}

/// `loc_02540`: a bare `ret` (a callback that does nothing).
pub fn empty_action(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2540)?;
    let mut c = Ctx::new(m);
    c.run(0x2540, 1)?;
    c.ret()
}

/// `loc_0a1f7`: AX by the day count [2Ah]: 12F8h below 14h, 134Fh below
/// 18h, 1370h below 30h, else 12DBh (BL the count); then on into
/// `loc_01771`.
pub fn start_sequence_for_phase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa1f7)?;
    let mut c = Ctx::new(m);
    let day = c.progress().phase;
    let steps: [(u16, u8); 3] = [(0x12f8, 0x14), (0x134f, 0x18), (0x1370, 0x30)];
    let k = steps.iter().position(|&(_, lim)| day < lim);
    // `mov bl`, then `mov ax` / `cmp` / `jb` per limit tried, the last
    // `mov ax` when none matched, and the `jmp`.
    c.run(0xa1f7, 1 + 3 * (k.unwrap_or(2) as u32 + 1) + k.is_none() as u32 + 1)?;
    c.set_reg8(r8::BL, day);
    for &(ax, lim) in &steps {
        c.set_reg(AX, ax);
        if day < lim {
            return c.jump(entry::START_SEQUENCE);
        }
    }
    c.set_reg(AX, 0x12db);
    c.jump(entry::START_SEQUENCE)
}

/// `loc_002c1`: an intro scene by SI: the screen cleared, its routine
/// from the table CS:20Ah called, then the tall font, `loc_09901`,
/// `loc_088af` (AX the scene + 117h) and on into `loc_09901`.
pub fn play_intro_scene(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x02c1)?;
    let mut c = Ctx::new(m);
    c.run(0x02c1, 2)?;
    let si = c.reg(SI);
    c.push(si);
    c.call(entry::GFX_CLEAR_ACTIVE_FRAMEBUFFER, 0x02c5)?;
    c.run(0x02c5, 3)?;
    let si = c.reg(SI);
    let si = c.add(W, si, si);
    c.set_reg(SI, si);
    let bp = c.word_in(pc::cpu::CS, si.wrapping_add(0x20a));
    c.set_reg(BP, bp);
    c.call(bp, 0x02ce)?;
    c.run(0x02ce, 3)?;
    let ax = c.pop();
    let ax = pure::add(W, ax, 0x117);
    c.set_reg(AX, ax);
    c.call(entry::FONT_SELECT_TALL_FONT, 0x02d5)?;
    c.run(0x02d5, 1)?;
    c.call(entry::HIDE_TEXT_BOX, 0x02d8)?;
    c.run(0x02d8, 1)?;
    c.call(entry::SHOW_PHRASE, 0x02db)?;
    c.run(0x02db, 1)?;
    c.jump(entry::HIDE_TEXT_BOX)
}

/// `loc_0095d`: the sky and sheet 2Dh ([`intro_draw_sky_and_sheet_2d`]),
/// then [`pauls_head`].
pub fn intro_sky_with_head(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x095d)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::INTRO_DRAW_SKY_AND_SHEET_2D, 0x0960)?;
    pauls_head(c.m, 0x0960)
}

/// `loc_00960`: the picture drawn kept as the background, then
/// [`pauls_head_at`] at the left (DX 0).
pub fn pauls_head(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0960)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x0963)?;
    c.run(0x0963, 1 + 2)?;
    c.set_reg(DX, 0);
    pauls_head_shown(&mut c)
}

/// `loc_00965`: Paul's talking head (2Dh), DX to the right, before the
/// picture.
pub fn pauls_head_at(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0965)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    pauls_head_shown(&mut c)
}

/// [`pauls_head_at`] past its first two instructions (in the caller's `run`).
fn pauls_head_shown(c: &mut Ctx) -> Result<(), Bail> {
    c.set_reg8(r8::AL, 0x2d);
    c.call(entry::SETUP_INTRO_TALKING_HEAD, 0x096a)?;
    c.run(0x096a, 2)?;
    c.update_text_box(|t| t.words = 1);
    c.jump(entry::REDRAW_DIALOGUE_SCENE)
}

/// `loc_00eb9`: back from the mirror to the room: one head again,
/// the clock on, bit 80h of the scene's flags, and the room redrawn by
/// transition 4.
pub fn look_away_from_mirror(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0eb9)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.set_reg(AX, 0);
    c.update_conversation(|t| t.two_heads = 0);
    c.call(entry::START_CLOCK, 0x0ec1)?;
    c.run(0x0ec1, 4)?;
    c.update_conversation(|t| t.scene_flags = 0xff);
    c.set_reg8(r8::AL, 4);
    c.set_reg(DX, 0);
    c.call(entry::REDRAW_ROOM_BY_TRANSITION, 0x0ecd)?;
    c.run(0x0ecd, 1)?;
    c.jump(entry::ROOM_ARRIVE)
}

/// `loc_00fa7`: the pointer hidden, the room redrawn by transition 2Ah,
/// then the gauges.
pub fn redraw_room_and_gauges(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x0fa7)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::CALL_RESTORE_CURSOR, 0x0faa)?;
    c.run(0x0faa, 2)?;
    c.set_reg8(r8::AL, 0x2a);
    c.call(entry::REDRAW_ROOM_BY_TRANSITION, 0x0faf)?;
    c.run(0x0faf, 1)?;
    c.jump(entry::DRAW_GAUGES)
}

/// `loc_02555`: voice 0Ah started, and sprite 1Bh drawn at (8Ch, 27h):
/// a picture of the shipment's scene ([`super::videos::ship_spice_to_emperor`]).
pub fn shipment_picture(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2555)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg8(r8::AL, 0x0a);
    c.call(entry::AUDIO_START_VOC, 0x255a)?;
    c.run(0x255a, 4)?;
    c.set_reg(DX, 0x8c);
    c.set_reg(BX, 0x27);
    c.set_reg(AX, 0x1b);
    c.jump(entry::DRAW_SPRITE_CLOBBERING_BX_DX)
}

/// `loc_026a6`: the shipment's scene over: the game area kept behind it,
/// and the head's panel.
pub fn shipment_scene_over(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x26a6)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::COPY_GAME_AREA_TO_SCREEN_FB2_TO_FB1, 0x26a9)?;
    c.run(0x26a9, 1)?;
    c.jump(entry::UI_DRAW_HEAD_AND_SHOULDERS)
}

/// `loc_02cc7`, a frame task: the rectangle 1478h by transition 0Ah.
pub fn shimmer_task(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x2cc7)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.set_reg8(r8::AL, 0x0a);
    c.set_reg(SI, 0x1478);
    c.jump(entry::TRANSITION_FRONT_BUFFER_TO_SCREEN)
}

/// 06F3h: video AX (10h, 11h) opened one screen line and a half down the
/// buffer (1E0h), its first frame.
pub fn intro_open_video_lower(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x06f3)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let active = c.screen_buffers().active;
    c.update_screen_buffers(|t| t.active = active.wrapping_add(0x1e0));
    c.jump(entry::HNM_LOAD_FIRST_FRAME)
}

/// 0867h: `ret`, [`intro_desert_sky_next_picture`]'s way out.
pub fn just_return(m: &mut Machine, start: u16) -> Result<(), Bail> {
    match start {
        0x0867 | 0x5719 => {}
        _ => return Err(Bail),
    }
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.ret()
}

/// `loc_01877`: the way back from the book or the globe to the room: the
/// screens left, the talk's mode as before, the globe's tasks stopped, the
/// book's counters hidden, the gauges drawn (D75Ah), then the room by
/// transition 34h ([`redraw_room_by_transition`]).
pub fn leave_to_room(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1877)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::LEAVE_SCREENS, 0x187a)?;
    c.run(0x187a, 1)?;
    c.call(entry::LEAVE_MAP_SCREEN, 0x187d)?;
    c.run(0x187d, 3)?;
    let mode = c.byte(g::TALK_MODE_SAVED);
    c.set_reg8(r8::AL, mode);
    c.set_byte(g::TALK_MODE, mode);
    c.call(entry::REMOVE_GLOBE_FRAME_TASKS, 0x1886)?;
    c.run(0x1886, 4)?;
    c.set_word(g::BOOK_COUNTER_1_FLAGS, 0x80);
    c.set_word(g::BOOK_COUNTER_2_FLAGS, 0x80);
    gfx::draw_on_front_buffer(&mut c, entry::FRIEZE_SIDES_CLOSED_BOOK, 0x1898)?;
    c.run(0x1898, 1)?;
    c.set_reg8(r8::AL, 0x34);
    redraw_room_by_transition(c.m, 0x189a)
}

/// `loc_04aad`: the flight's map shown or hidden (bit 80h of the marker),
/// drawn when it comes back.
pub fn toggle_flight_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x4aad)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let marker = c.flight().marker as u16;
    let marker = c.xor(B, marker, 0x80) as u8;
    c.update_flight(|t| t.marker = marker);
    if marker & 0x80 == 0 {
        c.call(entry::OPEN_ZOOMED_MAP_WITH_POINTS, 0x4ab7)?;
        c.run(0x4ab7, 1)?;
    }
    c.ret()
}

/// `loc_0571a`: phrase 66h (no troop there) at the pen, DX across, in
/// colours F5FBh.
pub fn draw_no_troops(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x571a)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.save(&[DX]);
    c.call(entry::FONT_GET_DRAW_POSITION, 0x571e)?;
    c.run(0x571e, 4)?;
    c.restore(&[DX]);
    c.set_reg(CX, 0xf5fb);
    c.set_reg(AX, 0x66);
    c.jump(entry::FONT_DRAW_STRING_WITH_COLOR_AT_POS)
}

/// `loc_0d01a`: the phrases of the second kind (resource 9Ah on, by the
/// language) loaded at the first list's place ([47B0h]), unless they are
/// already. CX, SI kept.
pub fn load_second_phrases(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xd01a)?;
    let mut c = Ctx::new(m);
    let which = c.byte(g::LANGUAGE).wrapping_add(0x9a);
    let loaded = c.byte(g::PHRASE_LOADED);
    c.run(start, if which == loaded { 5 } else { 4 + 6 })?;
    c.set_reg8(r8::AL, which);
    if which == loaded {
        c.cmp(B, which as u16, loaded as u16);
        return c.ret();
    }
    c.save(&[SI]);
    c.set_byte(g::PHRASE_LOADED, which);
    c.set_reg(AX, which as u16);
    c.set_reg(SI, which as u16);
    let [offset, segment] = [c.word(0x47b0), c.word(0x47b2)];
    c.set_reg(DI, offset);
    c.set_sreg(pc::cpu::ES, segment);
    c.call(entry::OPEN_RESOURCE_BY_INDEX_SI_INTO_ESDI, 0xd035)?;
    c.run(0xd035, 2)?;
    c.save(&[CX]);
    c.call(entry::ADJUST_SUB_RESOURCE_POINTERS, 0xd039)?;
    c.run(0xd039, 3)?;
    c.restore(&[SI, CX]);
    c.ret()
}

/// `loc_0d23f`: the date and time's panel (the elements 1AF4h) turned to
/// its phase CH (0 to 2; its sprite's number by 3): in two steps of one
/// sprite, 0Ah ticks between them, the date and time drawn over each.
pub fn turn_time_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    const PANEL: u16 = 0x1af4;
    entered(start, 0xd23f)?;
    let mut c = Ctx::new(m);
    let to = c.reg8(r8::CH);
    let sprite = c.word(PANEL + 0x0a);
    let (third, at) = (sprite / 3, (sprite % 3) as u8);
    let up = to >= at;
    c.run(start, if to == at { 7 + 1 } else { 7 + 2 + !up as u32 + 6 })?;
    c.set_reg(SI, PANEL);
    c.set_reg8(r8::CL, 3);
    if to == at {
        c.set_reg(AX, (at as u16) << 8 | third & 0xff);
        c.cmp(B, to as u16, at as u16);
        return c.ret();
    }
    let step = if up { 1u16 } else { 0xffff };
    c.set_reg(AX, step);
    c.save(&[AX, SI]);
    for (at, ret) in [(0xd259u16, 0xd265u16), (0xd270, 0xd27c)] {
        if at == 0xd270 {
            c.run(0xd268, 2)?;
            super::waits::wait_ticks(&mut c, 0x0a, 0xd26e)?;
            c.run(0xd26e, 6)?;
            c.restore(&[AX, SI]);
        }
        let panel = c.reg(SI);
        let step = c.reg(AX);
        for field in [0x0au16, 0x18] {
            let sprite = c.word(panel.wrapping_add(field));
            c.set_word(panel.wrapping_add(field), sprite.wrapping_add(step));
        }
        c.set_reg(CX, 2);
        c.call(entry::DRAW_UI_ELEMENTS_LIST_AT_DS_SI, ret)?;
        c.run(ret, 1)?;
        c.call(entry::UI_DRAW_DATE_AND_TIME_INDICATOR, ret + 3)?;
    }
    c.run(0xd27f, 1)?;
    c.ret()
}

/// `loc_00f48`, "wait for the evening": before the day's slot 0Ch, the time
/// moved on to it ([`advance_time_to`]; from the first two slots the sky
/// is shown two later first). In phase 14h the room view's waits are cut
/// short by 3E8h ticks.
pub fn wait_for_evening(m: &mut Machine, start: u16) -> Result<(), Bail> {
    const EVENING: u16 = 0x0c;
    entered(start, 0x0f48)?;
    let mut c = Ctx::new(m);
    let now = c.game_time();
    let slot = now & 0x0f;
    if slot >= EVENING {
        c.run(start, 5)?;
        c.set_reg(BX, now);
        c.set_reg(AX, now & 0xff00 | slot);
        c.cmp(B, slot, EVENING);
        return c.jump(entry::NOTHING);
    }
    let early = slot < 2;
    c.run(start, if early { 11 } else { 8 })?;
    c.set_reg(BX, now);
    c.set_reg(AX, now & 0xff00 | slot);
    c.push(now);
    if early {
        c.set_reg(AX, now & 0xff00 | (now + 2) & 0xff);
        c.call(entry::SKY_REFRESH, 0x0f5f)?;
    }
    let waited = c.progress().phase == 0x14;
    c.run(0x0f5f, 6 + waited as u32)?;
    let now = c.pop();
    c.set_reg(AX, now & 0xfff0 | EVENING);
    if !waited {
        return advance_time_to(c.m, 0x0f95);
    }
    c.call(entry::ADVANCE_TIME_TO, 0x0f8e)?;
    c.run(0x0f8e, 2)?;
    let last = c.word(g::LAST_ACTION_TIME);
    let last = c.sub(W, last, 0x3e8);
    c.set_word(g::LAST_ACTION_TIME, last);
    c.ret()
}
