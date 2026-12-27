//! The simulator without the emulator (Stage C of
//! `docs/readable-port-plan.md`): time advanced by the native rules alone
//! on a [`World`], a save written from it.
//!
//! Each clock step is the clock's own (`Clock::advance`: the time one slot
//! on, a step waiting), then the time step's rules
//! ([`super::native_step::time_step`]), then `frames` passes of the main
//! loop, each drawing the random bits [0] from `rand` (D84Bh). The
//! original draws a varying number of times between steps (its frames
//! follow the display), so a simulated run is exact step by step (the
//! check `NATIVE_SIM` proves each step given the same random state), not
//! the original's long run byte for byte.
//!
//! The starting world comes from a machine (a save loaded in the
//! emulator): the save's blocks plus the game's tables the save lacks
//! (the map's terrain, the latitude and scale tables). Loading those from
//! the game's files is the next step.

use super::save_file::SaveImage;
use super::world::World;

/// What a simulated run did.
pub struct Run {
    pub world: World,
    /// Clock steps done.
    pub steps: u32,
    /// Why it stopped early (a case the rules don't model, the game's end),
    /// if it did.
    pub stopped: Option<&'static str>,
    /// Events the idle player heard.
    pub told: u32,
}

/// `steps` clock steps from `w`, `frames` main-loop passes after each.
pub fn run(w: World, steps: u32, frames: u32) -> Run {
    run_script(w, steps, frames, &[])
}

/// [`run`] with the player's script: each action at the first step of
/// its day (before the step), in the script's order.
pub fn run_script(w: World, steps: u32, frames: u32, script: &[super::native_player::Timed]) -> Run {
    run_player(w, steps, frames, script, false)
}

/// [`run_script`], with the built-in player too when `policy`
/// ([`super::native_player::policy`], after the script's actions).
pub fn run_player(mut w: World, steps: u32, frames: u32, script: &[super::native_player::Timed], policy: bool) -> Run {
    let mut told = 0;
    let mut next = 0;
    // The save loaded, the game draws the room: at a place its panel sets
    // it up (`loc_02eb2`: the visitors, the people present); a save keeps
    // none of that.
    if w.word(6) & 0xff == 0x80 && super::native_travel::place_panel_pub(&mut w).is_none() {
        return Run { world: w, steps: 0, stopped: Some(super::world::last_why()), told };
    }
    for done in 0..steps {
        while let Some(a) = script.get(next) {
            if a.day > w.time() >> 4 {
                break;
            }
            next += 1;
            if super::native_player::act(&mut w, &a.action).is_none() {
                return Run { world: w, steps: done, stopped: Some(super::world::last_why()), told };
            }
        }
        if policy && super::native_player::policy(&mut w).is_none() {
            return Run { world: w, steps: done, stopped: Some(super::world::last_why()), told };
        }
        let t = w.time().wrapping_add(1);
        w.set_word(2, t);
        w.save.day = t;
        w.set_byte(0x46dd, 1);
        if super::native_step::time_step(&mut w).is_none() {
            return Run { world: w, steps: done, stopped: Some(super::world::last_why()), told };
        }
        // A sequence the step started plays now, as the main loop's next
        // passes play it (the clock stopped meanwhile); then the idle
        // player hears a waiting event and leaves.
        let waiting = w.byte(super::globals::PENDING_EVENTS);
        if super::native_seq::play_sequence(&mut w).is_none() || super::native_script::idle_player(&mut w).is_none() {
            return Run { world: w, steps: done + 1, stopped: Some(super::world::last_why()), told };
        }
        if w.byte(super::globals::PENDING_EVENTS) < waiting {
            told += 1;
        }
        // The game's end due ([46D9h], `loc_00d8e` from the main loop):
        // its screen (the sentence BAh + it, the time 16C5h, nothing given
        // back); the simulation stops there.
        if let Some(why) = ending(w.byte(super::globals::GAME_ENDING)) {
            return Run { world: w, steps: done + 1, stopped: Some(why), told };
        }
        for _ in 0..frames {
            let r = w.rand();
            w.set_word(super::globals::RANDOM_BITS, r);
        }
    }
    Run { world: w, steps, stopped: None, told }
}

/// The world as a save's image (the map's states packed from its cells).
pub fn save_image(w: &World) -> SaveImage {
    SaveImage { day: w.time(), map: w.packed_map(), book: w.save.book.clone(), dialogue: w.save.dialogue.clone(), story: w.save.story.clone() }
}

/// The game's ending [46D9h] names (bit 7 set: shown already; 0 none).
pub fn ending(k: u8) -> Option<&'static str> {
    Some(match k {
        0 => return None,
        k if k & 0x80 != 0 => return None,
        2 => "the end: lost in the desert",
        3 => "the end: the Water of Life drunk too early",
        4 => "the end: caught at a place of the Harkonnens",
        6 => "the end: the player's place fell",
        7 => "the end: the Emperor's call",
        _ => "the end (another ending)",
    })
}
