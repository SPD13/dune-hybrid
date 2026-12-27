//! The end of the game: the scene steps 12h, 14h and 16h of the last
//! script ([`super::scene_steps`]), the fades between its pictures, and
//! the credits, a list of portraits before their rooms.

use super::entry;
use super::{B, Ctx, W, entered, globals as g, r8};
use super::{draw, gfx, pure, resources, screen, tasks, waits};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CX, DX, ES, SI},
    rec::Bail,
};

/// Resource 1Eh: the ending's pictures.
const ENDING_PICTURES: u16 = 0x1e;
/// The credits' list of pictures (CS:165Ah), FFFFh at its end.
const CREDITS: u16 = 0x165a;
/// The phrase before the credits' first caption.
const CREDITS_PHRASES: u16 = 0x120;

/// `loc_0148d`, step 12h: the ending's next scene, brought in by
/// transition 10h ([`next_scene_drawn`]).
pub fn next_scene(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x148d)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SELECT_SCENE_UI_LIST, 0x1490)?;
    c.run(0x1490, 3)?;
    c.set_reg8(r8::AL, 0x10);
    c.set_reg(BP, 0x1498);
    c.jump(entry::TRANSITION_AL)
}

/// `loc_01498`: the script at CS:SI started (its room and first steps),
/// the head's animation and the speakers' gauges cleared, then Chani's
/// head and Paul's ([`super::tails::chani_beside_paul`]).
pub fn next_scene_drawn(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1498)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::START_SCRIPT_AT_SI, 0x149b)?;
    c.run(0x149b, 3)?;
    c.update_situation(|t| t.head_animation_step = 0);
    c.set_word(g::SPEAKER_SLOTS, 0xffff);
    c.call(entry::DRAW_GAUGES, 0x14a9)?;
    c.run(0x14a9, 1)?;
    c.jump(entry::CHANI_BESIDE_PAUL)
}

/// `loc_014ac`: the ending's first picture: sprites 0 to 2 of its
/// resource, one over the other, and Chani's head and Paul's.
pub fn draw_first_picture(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x14ac)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    resources::open_resource(&mut c, ENDING_PICTURES, 0x14b2)?;
    c.run(0x14b2, 1)?;
    c.set_reg(AX, 0);
    for sprite in 0..3u16 {
        c.run(0x14b4, 4)?;
        c.save(&[AX]);
        draw::draw_sprite_clobbering(&mut c, sprite, 0, 0, 0x14bc)?;
        c.run(0x14bc, 4)?;
        c.restore(&[AX]);
        c.set_reg(AX, sprite + 1);
        c.cmp(W, sprite + 1, 3);
    }
    c.run(0x14c3, 1)?;
    c.call(entry::DROP_DIALOGUE_TEXT, 0x14c6)?;
    c.run(0x14c6, 1)?;
    c.jump(entry::CHANI_BESIDE_PAUL)
}

/// `loc_0157e` called ([`gfx::gfx_zero_block`]): `colours` bytes of the
/// palette from `first` black in `steps` frames, at once or (`gradual`)
/// from what they are.
fn to_black(c: &mut Ctx, steps: u8, first: u16, colours: u16, gradual: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(CX, colours);
    c.set_reg(BX, first);
    c.set_reg(BP, gradual);
    c.set_reg8(r8::AL, steps);
    c.call(entry::GFX_ZERO_BLOCK, ret)
}

/// `loc_014c9`, step 14h: the ending's last pictures. The blinking
/// stopped and the scene faded out; the first picture
/// ([`draw_first_picture`]) faded in; the text dropped, the rectangle
/// 1470h filled and sprite 3 (the red hawk's head, sliding down over the
/// two) brought in by transition 22h for 12Ch ticks;
/// sprite 4 (THE END) faded in over it, and the blinking back on.
pub fn last_pictures(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x14c9)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    tasks::remove_task(&mut c, entry::BLINK, 0x14cf)?;
    c.run(0x14cf, 5)?;
    to_black(&mut c, 0x28, 0x180, 0x150, 1, 0x14dd)?;
    c.run(0x14dd, 1)?;
    c.call(entry::CINEMATIC_FADE_LOOP, 0x14e0)?;

    c.run(0x14e0, 2)?;
    gfx::draw_on_front_buffer(&mut c, entry::DRAW_FIRST_PICTURE, 0x14e6)?;
    c.interp(0x14e6, 0x14ea)?;
    c.run(0x14ea, 5)?;
    to_black(&mut c, 0x30, 0x129, 0xe4, 0, 0x14f7)?;
    show_and_fade(&mut c, 0x14f7)?;

    c.run(0x1501, 1)?;
    c.call(entry::DROP_DIALOGUE_TEXT, 0x1504)?;
    c.run(0x1504, 3)?;
    c.set_reg(SI, 0x1470);
    c.set_reg8(r8::AL, 0x8f);
    let screen = c.screen_buffers().active;
    c.set_sreg(ES, screen);
    c.interp(0x150d, 0x1511)?;
    c.run(0x1511, 2)?;
    resources::open_resource(&mut c, ENDING_PICTURES, 0x1517)?;
    c.run(0x1517, 4)?;
    draw::draw_sprite_clobbering(&mut c, 3, 0x34, 0, 0x1522)?;
    c.run(0x1522, 3)?;
    screen::transition_drawn(&mut c, entry::NOTHING, 0x22, 0x152a)?;
    c.run(0x152a, 2)?;
    waits::wait_ticks(&mut c, 0x12c, 0x1530)?;

    c.run(0x1530, 5)?;
    to_black(&mut c, 0x20, 0x1e0, 0x2d, 0, 0x153d)?;
    c.run(0x153d, 4)?;
    draw::draw_sprite_clobbering(&mut c, 4, 0x5a, 0x40, 0x1549)?;
    show_and_fade(&mut c, 0x1549)?;
    c.run(0x1553, 1 + 3)?;
    c.set_reg(BP, 0x64);
    c.set_reg(SI, entry::BLINK);
    c.jump(entry::ADD_FRAME_TASK)
}

/// 14F7h and 1549h: the driver's far [3935h], the game area to the
/// screen, and the palette faded in ([`super::videos::cinematic_fade_loop`]).
fn show_and_fade(c: &mut Ctx, at: u16) -> Result<(), Bail> {
    c.interp(at, at + 4)?;
    c.run(at + 4, 1)?;
    c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, at + 7)?;
    c.run(at + 7, 1)?;
    c.call(entry::CINEMATIC_FADE_LOOP, at + 10)
}

/// `loc_01556`: a frame of the fade: the driver's far [3951h] with the
/// frames left (AL) and the palette's part being faded ([`to_black`]).
pub fn fade_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1556)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let left = c.byte(g::FRAME_TASKS_ACTIVE);
    c.set_reg8(r8::AL, left);
    let (first, colours) = (c.word(g::SPAN_ROW), c.word(g::SCRATCH_COUNT));
    c.set_reg(BX, first);
    c.set_reg(CX, colours);
    c.interp(0x1561, 0x1565)?;
    c.run(0x1565, 1)?;
    c.ret()
}

/// `loc_0167c`, step 16h: the credits, the game's last screen. Nobody
/// is present any more; to the worm-suit music each picture of the list
/// [`CREDITS`] is drawn with its caption (the phrases after
/// [`CREDITS_PHRASES`]) and shown for 258h ticks or until a key. After
/// the last one a key leaves the game.
pub fn credits(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x167c)?;
    let mut c = Ctx::new(m);
    c.run(start, 7)?;
    c.update_sequence(|t| t.playing = 0);
    c.update_progress(|t| (t.present, t.party) = (0, 0));
    c.set_reg(AX, 0xffff);
    c.set_word(g::LOADED_HEAD, 0xffff);
    c.call(entry::GFX_CLEAR_ACTIVE_FRAMEBUFFER, 0x168e)?;
    c.run(0x168e, 3)?;
    let cinematic = pure::inc(B, c.byte(g::CINEMATIC) as u16);
    c.set_byte(g::CINEMATIC, cinematic as u8);
    c.set_byte(g::PAUSE_ALLOWED, 0);
    c.call(entry::GFX_COPY_FRAMEBUFFER_TO_SCREEN, 0x169a)?;
    c.run(0x169a, 1)?;
    c.set_reg(AX, 0x12);
    c.interp(0x169d, 0x16a1)?;
    c.run(0x16a1, 1)?;
    c.call(entry::PLAY_MUSIC_WORMSUIT, 0x16a4)?;
    c.run(0x16a4, 3)?;
    c.set_word(g::PHRASE_ARGS, CREDITS_PHRASES);
    c.set_reg(SI, CREDITS);
    c.call(entry::INTRO_SCRIPT_SET_OFFSET, 0x16b0)?;
    loop {
        c.run(0x16b0, 2)?;
        c.update_video_state(|t| t.playing = 0xff); // no video: `check_if_hnm_complete` says so
        c.call(entry::INTRO_SCRIPT_LOAD_WORD, 0x16b8)?;
        let picture = c.reg(AX);
        let last = picture == 0xffff;
        c.run(0x16b8, if last { 3 } else { 5 })?;
        c.set_reg(BX, picture.wrapping_add(1));
        if last {
            break;
        }
        c.push(picture);
        credits_picture(&mut c)?;
    }
    loop {
        c.run(0x16f1, 2)?;
        waits::wait_or_input(&mut c, 0xffff, 0x16f7)?;
        let input = c.flag(CF);
        c.run(0x16f7, if input { 2 } else { 1 })?;
        if input {
            return c.jump(entry::EXIT_WITH_ERROR);
        }
    }
}

/// 16BEh: the credits' picture on the stack drawn, its caption (the next
/// phrase) over it, shown by transition 3Ah, and waited for.
fn credits_picture(c: &mut Ctx) -> Result<(), Bail> {
    c.call(entry::REMOVE_ALL_FRAME_TASKS, 0x16c1)?;
    c.interp(0x16c1, 0x16c5)?;
    c.run(0x16c5, 1)?;
    c.call(entry::GFX_CLEAR_ACTIVE_FRAMEBUFFER, 0x16c8)?;
    c.run(0x16c8, 2)?;
    let picture = c.pop();
    gfx::draw_on_front_buffer(c, picture, 0x16cc)?;
    c.run(0x16cc, 2)?;
    let caption = c.word(g::PHRASE_ARGS);
    let caption = pure::inc(W, caption);
    c.set_word(g::PHRASE_ARGS, caption);
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x16d3)?;
    c.run(0x16d3, 1)?;
    c.call(entry::DRAW_SCRIPT_CAPTION, 0x16d6)?;
    c.run(0x16d6, 3)?;
    screen::transition_drawn(c, entry::NOTHING, 0x3a, 0x16de)?;
    c.run(0x16de, 1)?;
    c.call(entry::UPDATE_SCREEN_PALETTE, 0x16e1)?;
    loop {
        c.run(0x16e1, 2)?;
        waits::wait_or_input(c, 0x258, 0x16e7)?;
        c.run(0x16e7, 1)?;
        let playing = c.call_zf(entry::CHECK_IF_HNM_COMPLETE, 0x16ea)?;
        c.run(0x16ea, if playing { 1 } else { 2 })?;
        if !playing {
            break;
        }
    }
    c.call(entry::FINISH_TWO_HEADS_TEXT, 0x16ef)?;
    c.run(0x16ef, 1)
}

// --- The credits' pictures ------------------------------------------------

/// `loc_015b7`: the heading of the credits' cast ("with (in order of
/// Appearance)"): sprite 5 of the ending's pictures.
pub fn credits_cast_heading(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x15b7)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    resources::open_resource(&mut c, ENDING_PICTURES, 0x15bd)?;
    c.run(0x15bd, 4)?;
    c.set_reg(AX, 5);
    c.set_reg(DX, 0x40);
    c.set_reg(BX, 0x34);
    c.jump(entry::DRAW_SPRITE_CLOBBERING_BX_DX)
}

/// A portrait of the credits: the place `place` (as [`g::PLACE_KIND`]'s
/// word: the room low, the kind high) drawn, and character `who` before it.
///
/// [`g::PLACE_KIND`]: super::progress::Progress::place_kind
struct Portrait {
    entry: u16,
    place: u16,
    who: u8,
}

/// The portraits in the palace (`intro_show_place`, [`palace_portrait`]).
const PALACE_PORTRAITS: [Portrait; 5] = [
    Portrait { entry: 0x15c9, place: 0x200a, who: 0 },
    Portrait { entry: 0x15d4, place: 0x2003, who: 1 },
    Portrait { entry: 0x15df, place: 0x2006, who: 4 },
    Portrait { entry: 0x15ea, place: 0x2004, who: 3 },
    Portrait { entry: 0x1625, place: 0x2008, who: 2 },
];

/// The portraits elsewhere, with the place's name word (BX)
/// (`set_place_and_draw_room`, [`place_portrait`]).
const PLACE_PORTRAITS: [(Portrait, u16); 6] = [
    (Portrait { entry: 0x15f5, place: 0x3002, who: 0x0b }, 0x0280),
    (Portrait { entry: 0x1603, place: 0x3002, who: 0x0a }, 0x0280),
    (Portrait { entry: 0x1617, place: 0x0703, who: 8 }, 0x1180),
    (Portrait { entry: 0x1630, place: 0x0802, who: 5 }, 0x1080),
    (Portrait { entry: 0x163e, place: 0x1005, who: 6 }, 0x3f80),
    (Portrait { entry: 0x164c, place: 0x0803, who: 7 }, 0x1080),
];

/// `loc_015c9`, `loc_015d4`, `loc_015df`, `loc_015ea`, `loc_01625`: a
/// portrait in the palace ([`PALACE_PORTRAITS`]).
pub fn palace_portrait(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let p = PALACE_PORTRAITS.iter().find(|p| p.entry == start).ok_or(Bail)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(DX, p.place);
    c.call(entry::INTRO_SHOW_PLACE, start + 6)?;
    c.run(start + 6, 2)?;
    if p.who == 0 {
        c.set_reg(AX, 0); // `xor ax, ax`
    } else {
        c.set_reg8(r8::AL, p.who);
    }
    c.jump(entry::HEAD_AT_THE_LEFT)
}

/// `loc_015f5`, `loc_01603`, `loc_01617`, `loc_01630`, `loc_0163e`,
/// `loc_0164c`: a portrait elsewhere ([`PLACE_PORTRAITS`]). The second
/// one stands 3Ah to the right, beside the first one's place.
pub fn place_portrait(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let (p, name) = PLACE_PORTRAITS.iter().find(|(p, _)| p.entry == start).ok_or(Bail)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.set_reg(DX, p.place);
    c.set_reg(BX, *name);
    c.call(entry::SET_PLACE_AND_DRAW_ROOM, start + 9)?;
    let aside = start == 0x1603;
    c.run(start + 9, if aside { 3 } else { 2 })?;
    c.set_reg8(r8::AL, p.who);
    if !aside {
        return c.jump(entry::HEAD_AT_THE_LEFT);
    }
    c.set_reg(DX, 0x3a);
    c.call(entry::SETUP_INTRO_TALKING_HEAD, 0x1614)?;
    c.run(0x1614, 1)?;
    c.jump(entry::REDRAW_DIALOGUE_SCENE)
}

/// `loc_0099d`: character AL's head at the left of the picture drawn.
pub fn head_at_the_left(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x099d)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(DX, 0);
    c.call(entry::SETUP_INTRO_TALKING_HEAD, 0x09a2)?;
    c.run(0x09a2, 1)?;
    c.jump(entry::REDRAW_DIALOGUE_SCENE)
}

/// `loc_016fc`, the game won: phase C8h, and its last script (CS:128Fh)
/// started.
pub fn won(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x16fc)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.update_progress(|t| t.phase = 0xc8);
    c.set_reg(AX, 0x128f);
    c.call(entry::START_SEQUENCE, 0x1707)?;
    super::tails::run_script_next_step(c.m, 0x1707)
}
