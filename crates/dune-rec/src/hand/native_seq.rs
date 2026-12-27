//! The cutscenes (story sequences) natively (the native mode, Stage C of
//! `docs/readable-port-plan.md`). A sequence is started by `loc_01771`
//! (the script's address, counted as playing, the clock stopped, the room
//! to go back to); the main loop then plays its script (`loc_01707`: a
//! byte op from the table at CS:1475h, its arguments after it, FFh
//! ending). The script is game data in the code segment: the world
//! carries that region ([`World::code_byte`]).
//!
//! Played by the simulator at once: the clock is stopped while a
//! sequence plays, and the only input it takes is the player clicking
//! through its lines, which the simulator does. The display (the
//! pictures, the heads, the music) is left out, but what drawing a room
//! does to the world is kept ([`room_drawn`]: a new scene begins).

use super::native_travel::room_drawn;
use super::world::{nm, World};

/// The sequence record (DS:4774h): playing, the blink, the room and sky
/// to go back to, the markers, the script's next byte.
const PLAYING: u16 = 0x4774;
const RETURN_TO: u16 = 0x4776;
const MARKERS: u16 = 0x4778;
const NEXT: u16 = 0x477a;
/// The clock's stops ([2788h], the clock's).
const CLOCK_STOPPED: u16 = 0x2788;
/// The speaker, how many heads are up beside it ([47C3h]), and the line's
/// state (bit 80h: a head is up).
const TALKER: u16 = 0x47c4;
const TWO_HEADS: u16 = 0x47c3;
const LINE_STATE: u16 = 0x47a4;
/// The head in the corner of the ending's pictures.
const CORNER_HEAD: u16 = 0x2d;
/// The sky's palette shown ([46E0h]).
const SKY: u16 = 0x46e0;

/// `loc_01771`: the sequence at CS:`script` started: its script, no
/// markers, one more playing, the clock stopped, the room (the player's
/// x low byte) and sky to go back to. (The music, the blink task:
/// display.)
pub fn start_sequence(w: &mut World, script: u16) {
    w.set_word(NEXT, script);
    w.set_word(MARKERS, 0);
    w.set_byte(PLAYING, w.byte(PLAYING).wrapping_add(1));
    w.set_byte(CLOCK_STOPPED, w.byte(CLOCK_STOPPED).wrapping_add(1));
    let ax = (w.byte(SKY) as u16) << 8 | w.byte(4) as u16;
    w.set_word(RETURN_TO, ax);
}

/// The sequence started, played to its end (the simulator: the player
/// clicking through at once).
pub fn play_sequence(w: &mut World) -> Option<()> {
    for _ in 0..200 {
        if w.byte(PLAYING) == 0 {
            return Some(());
        }
        sequence_step(w)?;
    }
    nm("a sequence without its end")
}

/// Why the rules stop at the credits.
pub const WON: &str = "the end: Arrakis won";

/// `loc_013e4` and the ops like it: `talker` says its next line, its head
/// up.
fn speak(w: &mut World, talker: u16) -> Option<()> {
    super::native_script::speaker_dialogue(w, talker)?;
    w.set_byte(LINE_STATE, w.byte(LINE_STATE) | 0x80);
    Some(())
}

/// `loc_013c8`: the room at the script's `si` (into the player's x low
/// byte), then its markers' list; then drawn.
fn set_room(w: &mut World, si: u16) -> Option<()> {
    w.set_byte(4, w.code_byte(si)?);
    let si = si.wrapping_add(1);
    w.set_word(MARKERS, si);
    let n = w.code_byte(si)? as u16;
    w.set_word(NEXT, si.wrapping_add(1).wrapping_add(n));
    room_drawn(w)
}

/// `loc_00fd9`: the clock run `steps` steps at once: started, a step
/// waiting run first, then each time the time on and its step.
pub fn run_clock(w: &mut World, steps: u16) -> Option<()> {
    w.set_byte(CLOCK_STOPPED, 0);
    for _ in 0..steps {
        if w.byte(0x46dd) != 0 {
            super::native_step::time_step(w)?;
        }
        let t = w.time().wrapping_add(1);
        w.set_word(2, t);
        w.save.day = t;
        w.set_byte(0x46dd, 1);
        super::native_step::time_step(w)?;
    }
    Some(())
}

/// `loc_01707`: the script's next ops, run on while they chain (ops 0, 4
/// and 6 end in `loc_01707` again) to one that waits (a line said, the
/// clock run, a drawing) or the end: at FFh the room and sky given back,
/// no longer playing, the clock started (`loc_0b2be`), the room drawn
/// (`loc_00fa7`; not over the map's orders, [0FBh]). (A click on the
/// sequence's screen's box, `loc_0d6fe`, going to 9ED5h instead, is the
/// player's: not modelled.)
pub fn sequence_step(w: &mut World) -> Option<()> {
    for _ in 0..200 {
        let mut si = w.word(NEXT);
        let op = w.code_byte(si)?;
        si = si.wrapping_add(1);
        if op == 0xff {
            let ax = w.word(RETURN_TO);
            w.set_byte(4, ax as u8);
            w.set_byte(SKY, (ax >> 8) as u8);
            w.set_byte(PLAYING, 0);
            w.set_byte(CLOCK_STOPPED, 0);
            if w.byte(super::globals::MAP_INTERFACE) & 0x80 != 0 {
                return Some(());
            }
            return room_drawn(w);
        }
        w.set_word(NEXT, si);
        match op {
            // `loc_013c8`: the room (into the player's x low byte), the
            // markers' list (its count, then them), drawn; and on.
            0 => set_room(w, si)?,
            // `loc_013e4`: the speaker of the next byte says its next line
            // (`loc_09761`); the player's click goes on. Another one's head
            // still up, the room is drawn first.
            2 => {
                let talker = w.code_byte(si)? as u16;
                w.set_word(NEXT, si.wrapping_add(1));
                if talker != w.word(TALKER) && w.byte(LINE_STATE) & 0x80 != 0 {
                    room_drawn(w)?;
                }
                return speak(w, talker);
            }
            // `loc_013db`: the room drawn, and on.
            4 => room_drawn(w)?,
            // `loc_0140b`: the speaker set (its scene drawn), and on.
            6 => {
                let talker = w.code_byte(si)? as u16;
                w.set_word(NEXT, si.wrapping_add(1));
                w.set_word(TALKER, talker);
                w.set_byte(LINE_STATE, w.byte(LINE_STATE) | 0x80);
            }
            // `loc_01442`: drawn; it waits.
            0x0c => return Some(()),
            // `loc_01422`: the clock run to the evening (slot 0Dh), a step
            // at a time; it waits.
            0x0a => {
                for _ in 0..16 {
                    if w.time() & 0x0f >= 0x0d {
                        break;
                    }
                    run_clock(w, 1)?;
                }
                return Some(());
            }
            // `loc_013a0`, `loc_013aa`: speaker 0Fh's line.
            0x0e | 0x10 => return speak(w, 0x0f),
            // `loc_01474`: `ret`: it waits for the next click.
            8 => return Some(()),
            // `loc_0148d`: the ending's next room, as op 0 with the ops
            // after it, brought in by a transition; Jessica's head in the
            // corner; it waits.
            0x12 => {
                set_room(w, si)?;
                sequence_step(w)?;
                w.update::<super::situation::Situation>(|t| t.head_animation_step = 0);
                w.set_word(super::globals::SPEAKER_SLOTS, 0xffff);
                w.set_word(TALKER, CORNER_HEAD);
                w.set_byte(TWO_HEADS, w.byte(TWO_HEADS).wrapping_add(1));
                return Some(());
            }
            // `loc_014c9`: the ending's last pictures, the first with
            // Jessica's head again, then without; it waits.
            0x14 => {
                w.set_word(TALKER, CORNER_HEAD);
                w.set_byte(TWO_HEADS, 0);
                return Some(());
            }
            // `loc_0167c`: the credits, nobody here any more: the game won.
            0x16 => {
                w.set_byte(PLAYING, 0);
                w.update::<super::progress::Progress>(|t| (t.present, t.party) = (0, 0));
                return nm(WON);
            }
            _ => return nm("a sequence's op past the table"),
        }
    }
    nm("a sequence chaining without end")
}
