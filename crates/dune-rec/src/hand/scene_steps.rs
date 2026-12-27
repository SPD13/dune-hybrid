//! The steps of a scene script (the lists at CS:[`g::SEQUENCE_NEXT`]
//! that [`super::tails::run_script_next_step`] walks): each step's byte
//! picks one of these from the table at CS:1475h. A step takes its
//! argument, when it has one, from the list itself.
//!
//! | byte | step |
//! |---|---|
//! | 00h | another script ([`super::tails::start_script_at_si`]) |
//! | 02h | a character speaks ([`speak`]) |
//! | 04h | the room redrawn, on to the next step ([`redraw_room`]) |
//! | 06h | a character shown, silent ([`show_character`]) |
//! | 08h | nothing ([`nothing`]) |
//! | 0Ah | the night waited for, then its picture ([`wait_for_night`]) |
//! | 0Ch | Chani's kiss ([`super::ui::chankiss`]) |
//! | 0Eh | the Fremen chief speaks over the map ([`speak_over_map`]) |
//! | 10h | the same, a frame drawn first ([`speak_in_frame`]) |
//! | 12h | the ending's next scene ([`super::ending::next_scene`]) |
//! | 14h | the ending's last pictures ([`super::ending::last_pictures`]) |
//! | 16h | the credits ([`super::ending::credits`]) |

use super::entry;
use super::{B, Ctx, W, entered};
use super::{gfx, pure, time};
use pc::{
    Machine,
    cpu::{AX, SI},
    rec::Bail,
};

/// The time-of-day slot the night begins at.
const NIGHT: u8 = 0x0d;
/// Character 0Fh: the Fremen chief of the troop talked to.
const FREMEN_CHIEF: u16 = 0x0f;

/// The step's argument: the script's next byte (AX), the script past it.
/// Its two instructions are in the caller's `run`.
fn argument(c: &mut Ctx) -> u16 {
    use pc::cpu::CS;
    c.lods(B, CS);
    let next = pure::inc(W, c.sequence().next);
    c.update_sequence(|t| t.next = next);
    let who = c.reg(AX) & 0xff;
    c.set_reg(AX, who);
    who
}

/// `loc_013a0`, step 0Eh: the Fremen chief speaks over the map, the talk's
/// buttons up and bit 40h of [`g::MAP_MODE`] set.
pub fn speak_over_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x13a0)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SELECT_TALK_UI_LIST, 0x13a3)?;
    c.run(0x13a3, 2)?;
    let mode = c.map_view().mode;
    c.update_map_view(|t| t.mode = mode | 0x40);
    chief_speaks(&mut c)
}

/// `loc_013aa`, step 10h: the list of places dropped and the frame 18E9h
/// drawn on the screen, then as [`speak_over_map`].
pub fn speak_in_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x13aa)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::DROP_POINT_LIST, 0x13ad)?;
    c.run(0x13ad, 1)?;
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x13b0)?;
    c.run(0x13b0, 2)?;
    c.set_reg(SI, 0x18e9);
    c.call(entry::DRAW_RECT_OUTLINE_AT_SI, 0x13b6)?;
    chief_speaks(&mut c)
}

/// 13B6h: character 0Fh's dialogue started straight on the screen, its
/// voice too, and the text box hidden.
fn chief_speaks(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x13b6, 2)?;
    c.set_reg(AX, FREMEN_CHIEF);
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x13bc)?;
    c.run(0x13bc, 1)?;
    c.call(entry::START_SPEAKER_DIALOGUE, 0x13bf)?;
    c.run(0x13bf, 1)?;
    c.call(entry::START_TEXT_VOICE, 0x13c2)?;
    c.run(0x13c2, 1)?;
    c.call(entry::HIDE_TEXT_BOX, 0x13c5)?;
    c.run(0x13c5, 1)?;
    c.jump(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER)
}

/// `loc_013db`, step 04h: the scene's buttons, the room drawn anew, and
/// on to the next step.
pub fn redraw_room(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x13db)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SELECT_SCENE_UI_LIST, 0x13de)?;
    c.run(0x13de, 1)?;
    c.call(entry::ROOM_ARRIVE, 0x13e1)?;
    c.run(0x13e1, 1)?;
    c.jump(entry::RUN_SCRIPT_NEXT_STEP)
}

/// `loc_013e4`, step 02h: the character given speaks. When another one
/// spoke before and the head is still up, the room is drawn first.
pub fn speak(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x13e4)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SELECT_TALK_UI_LIST, 0x13e7)?;
    c.run(0x13e7, 2)?;
    c.save(&[SI]);
    c.call(entry::CLOSE_DIALOGUE_BOX, 0x13eb)?;
    let at = c.pushed(0);
    let who = c.byte_in(pc::cpu::CS, at) as u16;
    let talk = c.conversation();
    let same = who == talk.talker;
    let head_up = talk.line_state & 0x80 != 0;
    let redraw = !same && head_up;
    c.run(0x13eb, 1 + 3 + 2 + if same { 1 } else { 2 + if head_up { 3 } else { 1 } })?;
    c.restore(&[SI]);
    argument(&mut c);
    if redraw {
        c.save(&[AX]);
        gfx::draw_on_front_buffer(&mut c, entry::ROOM_ARRIVE, 0x1407)?;
        c.run(0x1407, 2)?;
        c.restore(&[AX]);
    }
    c.jump(entry::START_SPEAKER_DIALOGUE)
}

/// `loc_0140b`, step 06h: the character given shown without a text, and
/// on to the next step.
pub fn show_character(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x140b)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SELECT_SCENE_UI_LIST, 0x140e)?;
    c.run(0x140e, 5)?;
    let who = argument(&mut c);
    c.update_conversation(|t| t.talker = who);
    c.call(entry::REDRAW_DIALOGUE_SCENE, 0x141c)?;
    c.run(0x141c, 1)?;
    c.call(entry::DROP_DIALOGUE_TEXT, 0x141f)?;
    c.run(0x141f, 1)?;
    c.jump(entry::RUN_SCRIPT_NEXT_STEP)
}

/// `loc_01422`, step 0Ah: the clock run until the night (slot 0Dh), the
/// sky's change finished, then the room with the icons 2290h of resource
/// 27h over it.
pub fn wait_for_night(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1422)?;
    let mut c = Ctx::new(m);
    loop {
        c.run(0x1422, 1)?;
        c.call(entry::SELECT_SCENE_UI_LIST, 0x1425)?;
        c.run(0x1425, 1)?;
        let night = time::time_of_day_slot(&mut c, 0x1428)? as u8 >= NIGHT;
        if night {
            c.run(0x1428, 3)?;
            break;
        }
        c.run(0x1428, 4)?;
        time::run_clock(&mut c, 1, 0x1432)?;
        c.run(0x1432, 1)?;
    }
    c.call(entry::FINISH_SKY_FADE, 0x1437)?;
    c.run(0x1437, 1)?;
    c.call(entry::DRAW_ROOM, 0x143a)?;
    c.run(0x143a, 1)?;
    c.call(entry::COPY_ACTIVE_FRAMEBUFFER_TO_FRAMEBUFFER_2, 0x143d)?;
    c.run(0x143d, 2 + 2)?;
    c.set_reg(SI, 0x2290);
    super::ui::scene_icons(&mut c)
}

/// `loc_01474`, step 08h: nothing.
pub fn nothing(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x1474)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.ret()
}
