//! The player's travel natively (the native mode, Stage C of
//! `docs/readable-port-plan.md`; instant, as decided with the user: the
//! flight's time is not simulated). The arrival at a place as
//! `loc_03ff5` runs it once the player is there: the place noted, the
//! battle checked (`loc_0503c`), the losses cleared, the place
//! discovered, its kind and number noted (visited for kinds 20h and up),
//! the people moved (`loc_02170`), the party following, room 1 entered
//! (`loc_0405a`), the room's arrival and scene (`loc_02dbf`, `loc_035ad`:
//! each person there says its greeting, or tells its waiting event).
//! Arriving at a Harkonnen place (the night attack) is not modelled.

use super::globals as g;
use super::world::{nm, place, World, STORY_END};
use super::{economy::Economy, place_forces::PlaceForces, player::PlayerAt, progress::Progress, situation::Situation};

/// The table of the people's next state, by their number (DS:144Dh).
const PEOPLE_NEXT_STATE: u16 = 0x144d;
/// The conversation record's scene flags and count, its first speaker.
const SCENE_FLAGS: u16 = 0x47a6;
const SCENE_COUNT: u16 = 0x47a7;
const FIRST_SPEAKER: u16 = 0x47aa;

/// The player travels to the place `p` and arrives there.
pub fn travel(w: &mut World, p: u16) -> Option<()> {
    if p < place::FIRST || p + place::SIZE > STORY_END {
        return nm("a travel to no place");
    }
    let p = fly_route(w, p)?;
    w.set_word(g::PLACE, p);
    w.set_word(g::LAST_PLACE, p);
    enter_location(w, p)?;
    w.update::<PlaceForces>(|t| {
        t.our_loss = 0;
        t.harkonnen_loss = 0;
    });
    super::native_script::discover(w, p)?;
    let n = ((p - place::FIRST) / place::SIZE + 1) as u8;
    let kind = w.byte(p + place::KIND);
    w.update::<Progress>(|t| {
        t.place_kind = kind;
        t.place_index = n;
    });
    if kind >= 0x20 {
        w.set_byte(p + place::FLAGS, w.byte(p + place::FLAGS) | 0x10);
    }
    update_people(w)?;
    enter_room_at(w, (kind as u16) << 8 | 1, (n as u16) << 8 | 0x80)
}

/// `loc_0405a`: the room (`dx`, `bx`) entered: the party following
/// (`loc_040c3`), the player there, the room and the room before noted;
/// outside the map modes the room's arrival (`loc_02dbf`).
fn enter_room_at(w: &mut World, dx: u16, bx: u16) -> Option<()> {
    move_party_here(w, dx, bx);
    let mode = w.byte(0x46eb);
    if mode & 0x80 == 0 && dx == 0x3002 {
        return nm("room 3002h entered");
    }
    let old = w.get::<Progress>().room;
    w.update::<PlayerAt>(|t| {
        t.x = dx;
        t.y = bx;
    });
    w.update::<Progress>(|t| {
        t.room = dx as u8;
        t.previous_room = old;
    });
    if mode & 0x80 != 0 {
        return Some(());
    }
    room_arrive(w)
}

/// `loc_0503c`: the battle checked on arriving: no balance, no Harkonnen
/// place; a place not theirs and not skipped with no attacker of yours:
/// the comm's caller 4 when they have troops there; else (theirs, or
/// your attackers there) the Harkonnen place noted and the balance.
fn enter_location(w: &mut World, p: u16) -> Option<()> {
    w.update::<Situation>(|s| s.battle_balance = 0);
    w.update::<Progress>(|t| t.harkonnen_place = 0);
    if w.byte(p + place::FLAGS) & super::game::location_flag::HARKONNEN == 0 {
        if super::native_day::skipped(w, p) {
            return Some(());
        }
        let (cx, dx) = super::native_raids::sides(w, p)?;
        if dx == 0 {
            if cx != 0 {
                w.set_byte(g::GAME_ENDING, 4);
            }
            return Some(());
        }
    }
    w.update::<Progress>(|t| t.harkonnen_place = t.harkonnen_place.wrapping_add(1));
    let b = super::native_step::location_balance_check(w, p)? | 1;
    w.update::<Situation>(|s| s.battle_balance = b);
    Some(())
}

/// `loc_05344`: the discovered place nearest to (`x`, `y`) (the larger
/// of the x distance's high byte and the y distance, as the code compares
/// them).
fn nearest_location(w: &World, x: u16, y: u16) -> Option<u16> {
    let (mut best, mut di) = (0xffffu16, None);
    let mut si = place::FIRST;
    while si + place::SIZE <= STORY_END && w.word(si) != 0xffff {
        if w.byte(si + place::FLAGS) & super::game::location_flag::UNDISCOVERED == 0 {
            let dxd = w.word(si + 2).wrapping_sub(x);
            let dyd = w.word(si + 4).wrapping_sub(y);
            let cxa = if dxd & 0x8000 != 0 { dxd.wrapping_neg() } else { dxd };
            let ax = if dyd & 0x8000 != 0 { dyd.wrapping_neg() } else { dyd };
            let mut cx = cxa >> 8;
            if (cx as u8) < ax as u8 {
                cx = ax;
            }
            if cx < best {
                best = cx;
                di = Some(si);
            }
        }
        si += place::SIZE;
    }
    di
}

/// `loc_021fa`: a roll of 2..12 (`rand_below` 10, + 2), rolled again for
/// 3 (before phase 54h), and for 11 or 6 before phase 24h.
fn roll_2_to_12(w: &mut World) -> u8 {
    loop {
        let v = (w.rand_below(0x0a) as u8).wrapping_add(2);
        let ph = w.get::<Progress>().phase;
        if ph >= 0x54 {
            return v;
        }
        if v == 3 {
            continue;
        }
        if ph >= 0x24 || (v != 0x0b && v != 6) {
            return v;
        }
    }
}

/// `loc_02170`: the first nine people not in the party moved on: one
/// away from a place goes to the place nearest it (`loc_0221d`, marked
/// there when it is the player's); at a place, one not in room 1 (from
/// record 1028h, at place 1) gets a room 2..12; one in room 1: left at a
/// place of kind 21h up or the player's, or a Harkonnen place; elsewhere
/// its room on one, and at place 1 its next state (the table 144Dh; 6
/// becomes 0Ah before phase 24h, the record's bit 4 cleared). Record
/// 1008h at 180h stays in room 4.
fn update_people(w: &mut World) -> Option<()> {
    for i in 0..9u16 {
        let si = g::CHARACTERS + 0x10 * i;
        if w.byte(si + 0x0f) & 0x40 != 0 {
            continue;
        }
        let mut dx = w.word(si);
        let bx = w.word(si + 2);
        if si == 0x1008 && bx == 0x180 {
            dx = dx & 0xff00 | 4;
            w.set_word(si, dx);
        }
        if bx & 0xff != 0x80 {
            let Some(p) = nearest_location(w, w.word(si), bx) else {
                return nm("no place for a person to go to");
            };
            let n = ((p - place::FIRST) / place::SIZE + 1) as u8;
            w.set_word(si, (w.byte(p + place::KIND) as u16) << 8 | 1);
            w.set_word(si + 2, (n as u16) << 8 | 0x80);
            if n == w.byte(9) {
                w.set_byte(si + 0x0f, w.byte(si + 0x0f) | 4);
            }
            continue;
        }
        let (dl, dh, bh) = (dx as u8, (dx >> 8) as u8, (bx >> 8) as u8);
        if dl != 1 {
            if si >= 0x1028 && bh == 1 {
                let r = roll_2_to_12(w);
                w.set_byte(si, r);
            }
            continue;
        }
        if dh >= 0x21 || bh == w.get::<Progress>().place_index {
            continue;
        }
        let lp = (bh as u16 * place::SIZE).wrapping_add(place::FIRST - place::SIZE);
        if lp + place::SIZE > STORY_END {
            return nm("a walk past the tables");
        }
        if w.byte(lp + place::FLAGS) & super::game::location_flag::HARKONNEN != 0 {
            continue;
        }
        w.set_byte(si, w.byte(si).wrapping_add(1));
        if bh != 1 {
            continue;
        }
        let nx = w.byte(PEOPLE_NEXT_STATE.wrapping_add(w.byte(si + 0x0e) as u16));
        w.set_byte(si, nx);
        w.set_byte(si + 0x0f, w.byte(si + 0x0f) & 0xfb);
        if nx == 6 && w.get::<Progress>().phase < 0x24 {
            w.set_byte(si, 0x0a);
        }
    }
    Some(())
}

/// `loc_040c3`: the party (the people with the player, in the party)
/// follows to (`dx`, `bx`).
fn move_party_here(w: &mut World, dx: u16, bx: u16) {
    let pl = w.get::<PlayerAt>();
    for i in 0..0x10u16 {
        let si = g::CHARACTERS + 0x10 * i;
        if w.word(si + 2) == pl.y && w.word(si) == pl.x && w.byte(si + 0x0f) & 0x40 != 0 {
            w.set_word(si, dx);
            w.set_word(si + 2, bx);
        }
    }
}

/// `loc_02eb2` (the place's panel, drawn by `loc_02dbf`) at a place
/// outside a sequence (`loc_02ec9`): the place noted ([47E6h], its bytes
/// 0 and 1 + 0Ch at [11EDh], [11EFh]); the action list (`loc_02efb`:
/// its buttons, display); unless on the way ([11C9h]) the place set up
/// (`loc_03090`).
fn place_panel(w: &mut World) -> Option<()> {
    if w.byte(0x4774) != 0 {
        // In a sequence no list but the dialogue reset (`loc_098e6`).
        w.set_word(FIRST_SPEAKER, 0);
        return Some(());
    }
    let di = w.word(g::PLACE);
    w.set_word(g::NOTED_RECORD, di);
    w.set_word(0x11ed, w.byte(di) as u16);
    w.set_word(0x11ef, w.byte(di + 1) as u16 + 0x0c);
    if w.byte(0x11c9) == 0 {
        set_up_place(w)?;
    }
    Some(())
}

/// `loc_03090`: the dialogue reset (`loc_098e6`: no first speaker; the
/// rest display), the visitors placed (`loc_03127`), then the people here
/// listed (`loc_03093`): none present, then each here out of the party
/// (the first the first speaker) and each in it present ([12h] their
/// bits; the list of their click boxes is display).
pub fn set_up_place(w: &mut World) -> Option<()> {
    w.set_word(FIRST_SPEAKER, 0);
    reset_visitors(w)?;
    w.update::<Progress>(|t| t.present = 0);
    let pl = w.get::<PlayerAt>();
    for party in [false, true] {
        for i in 0..0x10u16 {
            let si = g::CHARACTERS + 0x10 * i;
            if w.word(si + 2) != pl.y || w.word(si) != pl.x || (w.byte(si + 0x0f) & 0x40 != 0) != party {
                continue;
            }
            if !party && w.word(FIRST_SPEAKER) == 0 {
                w.set_word(FIRST_SPEAKER, si);
            }
            let cl = w.byte(si + 0x0e) & 0x1f;
            let bit = if cl < 16 { 1u16 << cl } else { 0 };
            w.update::<Progress>(|t| t.present |= bit);
        }
    }
    Some(())
}

/// `loc_03127`: the visitors (characters 0Ch..0Fh) away (7F80h), no
/// troop slots; at a place each troop there marked (`loc_0316e`), in a
/// palace (kind 21h) the smuggler (0Dh) with the player and visited
/// (`loc_02318`); then the place described (`loc_0331e`).
pub fn reset_visitors(w: &mut World) -> Option<()> {
    w.set_byte(g::CHARACTER_15_SPECIAL_SLOT, 0);
    w.set_byte(g::CHARACTER_15_TROOP_COUNT, 0);
    for i in [15u16, 14, 13, 12] {
        w.set_word(g::CHARACTERS + 0x10 * i + 2, 0x7f80);
    }
    let pl = w.get::<PlayerAt>();
    if pl.y & 0xff != 0x80 {
        return Some(());
    }
    let di = w.word(g::PLACE);
    let mut n = w.byte(di + place::FIRST_TROOP);
    let mut k = 0;
    while n != 0 {
        let t = super::native_troops::troop_number(n);
        if t + super::world::troop::SIZE > STORY_END || k > 0x100 {
            return nm("a walk past the tables");
        }
        k += 1;
        troop_marker(w, t, di, pl.x, pl.y);
        n = w.byte(t + super::world::troop::NEXT);
    }
    if w.byte(di + place::KIND) == 0x21 {
        w.set_word(g::CHARACTERS + 0xd0, pl.x);
        w.set_word(g::CHARACTERS + 0xd2, pl.y);
        visit_smuggler(w, di)?;
    }
    super::native_step::describe_place(w, di)
}

/// `loc_0316e`: the troop `t` at the place `di` seen in the room DL
/// (`dx`'s low byte) of its kind: 2; 3 for one with state bit 20h at a
/// place of kind 28h up; 1 for one without it when [2Bh] (a Harkonnen
/// troop without it is not seen). Seen: a Harkonnen one is the leader
/// (character 0Ch, [4768h]; its flags' bit 4 the state's, the leader's
/// motivation FFh with it or byte 15h, not asked yet); else one not
/// yours (state 80h up) is the troop told about (0Eh, [4756h]); else the
/// next of the slots at 4758h (character 0Fh; [476Ah] modulo 8 then one
/// up, [476Bh] for troop 8E0h). The character goes to the player.
fn troop_marker(w: &mut World, t: u16, di: u16, dx: u16, bx: u16) {
    use super::world::troop;
    let state = w.byte(t + troop::STATE);
    let harkonnen = w.byte(t + troop::BYTE_10) & 0x80 != 0;
    let mut ah = 2u8;
    if state & 0x20 != 0 {
        if w.byte(di + place::KIND) >= 0x28 {
            ah = 3;
        }
    } else {
        if harkonnen {
            return;
        }
        if w.byte(g::HARKONNEN_PLACE) != 0 {
            ah = 1;
        }
    }
    if ah != dx as u8 {
        return;
    }
    let (who, slot);
    if harkonnen {
        let bit = state & 0x10;
        let al = if bit != 0 { 0xff } else { w.byte(t + 0x15) };
        let f = g::CHARACTERS + 0xc0 + 0x0f;
        w.set_byte(f, w.byte(f) & 0xef | bit);
        w.update::<Situation>(|s| {
            s.leader_asked = 0;
            s.leader_motivation = al;
        });
        (who, slot) = (12u16, 0x4768u16);
    } else if state >= 0x80 {
        (who, slot) = (14, g::CHARACTER_14_TROOP);
    } else {
        let v = w.byte(g::CHARACTER_15_TROOP_COUNT) & 7;
        w.set_byte(g::CHARACTER_15_TROOP_COUNT, v + 1);
        if t == 0x8e0 {
            w.set_byte(g::CHARACTER_15_SPECIAL_SLOT, v + 1);
        }
        (who, slot) = (15, g::CHARACTER_15_TROOPS + ((v as u16) << 1));
    }
    w.set_word(slot, t);
    w.set_word(g::CHARACTERS + 0x10 * who, dx);
    w.set_word(g::CHARACTERS + 0x10 * who + 2, bx);
}

/// `loc_02318`: the smuggler of the place `di` (its byte 0) made current
/// (`loc_0235f`: character 0Dh's word 0Ch, its flags, patience, debt and
/// the days of the debt); the days since its visit (1 the first time, it
/// met then); no price, no answer; the item offered first, 0E8h + the
/// time's low three bits modulo the kinds offered ([1141h]).
fn visit_smuggler(w: &mut World, di: u16) -> Option<()> {
    use super::{economy::Economy, phrase_args::PhraseArgs, smuggler_trade as st, smugglers};
    let key = w.byte(di);
    let mut si = g::SMUGGLERS;
    let mut k = 0;
    while w.byte(si) != key {
        si += smugglers::SIZE;
        k += 1;
        if k > 0x20 {
            return nm("no smuggler for the palace");
        }
    }
    super::native_player::meet_smuggler(w, si);
    let today = (w.time() >> 4) as u8;
    let flags = w.byte(si + 2);
    let Some((offered, _)) = st::first_offer(w.word(0), w.byte(g::ITEMS_OFFERED)) else {
        return nm("a smuggler with nothing offered");
    };
    let met = flags & smugglers::smuggler_flag::MET != 0;
    let d = st::days_away(today, w.byte(si + 3), met);
    if !met {
        w.set_byte(si + 2, flags | smugglers::smuggler_flag::MET);
    }
    w.update::<Progress>(|t| t.smuggler_days_away = d);
    w.update::<Economy>(|e| {
        e.smuggler_price = 0;
        e.answer = 0;
    });
    w.update::<PhraseArgs>(|a| a.slots[super::phrase_args::SMUGGLER_ITEM] = offered);
    Some(())
}

/// `loc_02dbf` then `loc_02e52`'s scene (`loc_035ad`): the line's state
/// and the first speaker cleared; at a Harkonnen place the night attack
/// (not modelled); nothing talked here yet; the scene's flags reset, an
/// answer counted; in the comm room (8) with a shipment chosen and ready
/// and its bearer present, the shipment (`loc_02566`); then each person
/// here (`loc_03520`). (The room drawn, the sky, the music: display.)
fn room_arrive(w: &mut World) -> Option<()> {
    w.set_byte(0x47a4, 0);
    w.set_word(FIRST_SPEAKER, 0);
    place_panel(w)?;
    if w.get::<Progress>().harkonnen_place != 0 {
        w.set_byte(g::SKIP_HARKONNEN_TAKE, w.byte(g::SKIP_HARKONNEN_TAKE) | 1);
        return nm("the night attack at a Harkonnen place");
    }
    w.update::<Progress>(|t| t.talked_here = 0);
    // The room drawn (`loc_037b2`) starts with the dialogue reset.
    w.set_word(FIRST_SPEAKER, 0);
    scene(w)
}

/// `loc_02db1`: the room drawn anew where the player is: as
/// [`room_arrive`], the scene's flags set, so that nobody speaks again.
pub fn room_drawn(w: &mut World) -> Option<()> {
    w.set_byte(SCENE_FLAGS, 0xff);
    room_arrive(w)
}

/// `loc_035ad`: the scene of the room begins ([`room_arrive`]).
pub fn scene(w: &mut World) -> Option<()> {
    if w.byte(0x11c9) != 0 {
        return nm("a scene on the way (the travel's screen)");
    }
    let was = w.byte(SCENE_FLAGS);
    w.update::<Progress>(|t| t.answer_count = 0);
    w.set_byte(SCENE_COUNT, 0);
    w.set_byte(SCENE_FLAGS, 0);
    if was != 0 {
        return Some(());
    }
    let k = w.get::<Progress>().room;
    let f = w.get::<Economy>().shipment_chosen & w.word(g::SHIPMENT_READY);
    let call = k == 8 && f != 0 && w.get::<Progress>().present & 8 != 0;
    w.update::<Progress>(|t| t.answer_count = t.answer_count.wrapping_add(1));
    if call {
        super::native_player::ship(w, f)?;
    }
    let pl = w.get::<PlayerAt>();
    for i in 0..0x10u16 {
        let si = g::CHARACTERS + 0x10 * i;
        if w.word(si + 2) == pl.y && w.word(si) == pl.x {
            scene_sentence(w, si)?;
        }
    }
    Some(())
}

/// `loc_03520`: a person here, before anyone has spoken in this scene:
/// its greeting (`loc_096f1` with its number); none to say, its waiting
/// event told (`loc_02aaf`, `loc_02b00`); its events here dropped, the
/// scene counted, and (outside a sequence, the talk's reason below 64h
/// and not 3 or 4) its talk started. With neither a greeting nor an
/// event the person is passed over.
fn scene_sentence(w: &mut World, si: u16) -> Option<()> {
    if w.byte(SCENE_COUNT) != 0 {
        return Some(());
    }
    let n = w.byte(si + 0x0e) as u16;
    if !super::native_script::say_numbered(w, n)? {
        let talker = w.byte(0x47c4);
        let Some((ev, at)) = pending_event(w, talker, w.word(g::PLACE)) else {
            return Some(());
        };
        super::native_script::tell_found(w, ev, at)?;
    }
    let talker = w.word(0x47c4);
    super::native_script::drop_events(w, talker as u8, w.word(g::PLACE));
    let st = w.byte(g::TALK_REASON);
    w.update::<Situation>(|s| s.desert_rescues = 0);
    w.set_byte(SCENE_COUNT, w.byte(SCENE_COUNT).wrapping_add(1));
    if st == 3 || st == 4 || w.byte(0x4774) != 0 || st >= 0x64 {
        return Some(());
    }
    super::native_script::start_speaker_pub(w, talker);
    Some(())
}

/// `loc_02aaf`: the first event waiting told by `teller` (teller 0Fh's
/// only at the place `at`): its word and place.
fn pending_event(w: &World, teller: u8, at: u16) -> Option<(u16, u16)> {
    for i in 0..w.byte(g::PENDING_EVENTS) as u16 {
        let e = g::NEXT_EVENT + 4 * i;
        let (ev, p) = (w.word(e), w.word(e + 2));
        if (ev >> 8) as u8 == teller && (teller != 0x0f || p == at) {
            return Some((ev, p));
        }
    }
    None
}

/// For the checks of `loc_02170`, `loc_0503c`, `loc_03520`.
pub fn update_people_check(w: &mut World) -> Option<()> {
    update_people(w)
}
pub fn enter_location_check(w: &mut World, p: u16) -> Option<()> {
    enter_location(w, p)
}
pub fn scene_sentence_check(w: &mut World, si: u16) -> Option<()> {
    scene_sentence(w, si)
}
pub fn set_up_place_check(w: &mut World) -> Option<()> {
    set_up_place(w)
}
pub fn reset_visitors_check(w: &mut World) -> Option<()> {
    reset_visitors(w)
}

/// `ui_click_move_room` at a place, to its room `r` (the script vouches
/// for the exit: the exits' table at 13C4h is the game's, outside the
/// world): the talk's caller and the first time inside cleared; a first
/// visit noted (the place's bit 10h, a sietch counted, the first time
/// inside FFh; the game's autosave meanwhile is not modelled); the room
/// entered noted, the talk's reason 1, the move allowed ([47A5h] FFh);
/// the people here have their say (`loc_036d3`: the scene count 0, each
/// `loc_03520`, the reason cleared); one of them may stop the move;
/// else the reason 5 and the room entered (`loc_0405a`).
pub fn move_room(w: &mut World, r: u8) -> Option<()> {
    let pl = w.get::<PlayerAt>();
    if pl.y & 0xff != 0x80 {
        return nm("a room move outside a place");
    }
    w.set_byte(0x47a2 + 7, 0);
    w.update::<Progress>(|t| t.first_time_inside = 0);
    let si = w.word(g::PLACE);
    let f = w.byte(si + place::FLAGS);
    if f & super::game::location_flag::VISITED == 0 {
        w.set_byte(si + place::FLAGS, f | super::game::location_flag::VISITED);
        let dh = (pl.x >> 8) as u8;
        w.update::<Progress>(|t| {
            t.sietches_entered = t.sietches_entered.wrapping_add((dh < 0x20) as u8);
            t.first_time_inside = 0xff;
        });
    }
    w.update::<Progress>(|t| {
        t.entering_room = r;
        t.talk_reason = 1;
    });
    w.set_byte(0x47a5, 0xff);
    if w.byte(g::TALK_REASON) != 0 {
        w.set_byte(SCENE_COUNT, 0);
        for i in 0..0x10u16 {
            let si = g::CHARACTERS + 0x10 * i;
            if w.word(si + 2) == pl.y && w.word(si) == pl.x {
                scene_sentence(w, si)?;
            }
        }
        w.set_byte(g::TALK_REASON, 0);
    }
    if w.byte(0x47a5) != 0xff {
        return Some(());
    }
    w.update::<Progress>(|t| t.talk_reason = 5);
    enter_room_at(w, pl.x & 0xff00 | r as u16, pl.y)
}
pub fn place_panel_pub(w: &mut World) -> Option<()> {
    place_panel(w)
}

/// The flight's way to the place `p`, traced without its time (decided
/// with the user): from the player's map position (`get_map_position`:
/// at a place, the place's) along the straight line to `p`'s, a point
/// every 4 rows or 200h of x at most, each point's encounter scan run
/// ([`flight_scan`]) heading for `p`. A place found on the way becomes
/// the flight's target, as the game turns to it: the flight lands there.
/// The place landed at.
fn fly_route(w: &mut World, p: u16) -> Option<u16> {
    w.update::<super::travel::Travel>(|t| t.target = p);
    let (x0, y0) = map_position(w);
    let (x1, y1) = (w.word(p + 2), w.word(p + 4));
    let dx = x1.wrapping_sub(x0) as i16 as i32;
    let dy = y1.wrapping_sub(y0) as i16 as i32;
    let n = (dy.abs() / 4).max(dx.abs() / 0x200) + 1;
    for i in 0..n {
        let x = (x0 as i32 + dx * i / n) as u16;
        let y = (y0 as i32 + dy * i / n) as u16;
        flight_scan(w, x, y, x1, y1)?;
        let target = w.get::<super::travel::Travel>().target;
        if target != p {
            // A place found on the way: the flight lands there.
            return Some(target);
        }
        if w.byte(g::GAME_ENDING) != 0 {
            break;
        }
    }
    Some(p)
}

/// `get_map_position`: the player's map position (at a place, the
/// place's; on the way its x and the low byte of its y, sign-extended).
fn map_position(w: &World) -> (u16, u16) {
    let pl = w.get::<PlayerAt>();
    if pl.y & 0xff == 0x80 {
        let p = w.word(g::PLACE);
        (w.word(p + 2), w.word(p + 4))
    } else {
        (pl.x, pl.y as u8 as i8 as u16)
    }
}

/// `map_func` (B58Bh) for the map row `row` and x `x`: the cell's offset,
/// the row's width (twice its scale) and `x`'s place along it.
fn map_cell(w: &World, x: u16, row: u16) -> (u16, u16, u16) {
    let off = row.wrapping_mul(8);
    let neg = off & 0x8000 != 0;
    let entry = if neg { off.wrapping_neg() } else { off };
    let value = w.word(g::LATITUDE_TABLE.wrapping_add(entry));
    let scale = w.word(g::LATITUDE_TABLE.wrapping_add(entry).wrapping_add(2));
    let ax = if neg { value.wrapping_neg() } else { value };
    let bp = scale.wrapping_shl(1);
    let pr = bp as u32 * x as u32;
    let hi = ((pr >> 16) as u16).wrapping_add((pr as u16) >> 15);
    (w.word(0xdcfe).wrapping_add(ax).wrapping_add(hi), bp, hi)
}

/// `loc_040f9`'s encounter scan on the flight at (`x`, `y`) heading for
/// (`tx`, `ty`), with someone in the party ([10h]) and a guide on a
/// gauge ([1152h]; `loc_035ad`'s flight scene): the 9 rows of 9 cells
/// around (`loc_0b56c`, rows past 62h left out); each place's cell
/// (bit 40h) whose place (`loc_0409a`, its word 6) is undiscovered, whose
/// phase has come (its byte 0Bh) and that lies within 60h of the heading
/// (`loc_05124`): the remark's phrases (D0h behind, CEh ahead, at
/// [11F5h] and [0E1h]; the place's type + 48h at [11F3h]), the talk's
/// reason 3 and the place discovered (`loc_0425b`). Then the guide
/// (`loc_0366f`: the first gauge with bit 80h of [0], else the second,
/// the first when that is empty) says its remark (`loc_096d8`); said, the
/// scene counted (`loc_03551`) and the player dismisses it ([23h] 0).
fn flight_scan(w: &mut World, x: u16, y: u16, tx: u16, ty: u16) -> Option<()> {
    if w.word(g::SPEAKER_SLOTS) == 0xffff || w.word(0x10) == 0 {
        return Some(());
    }
    let heading = super::native_step::direction(x, y, tx, ty);
    w.set_byte(0x11c7, heading);
    scan(w, x, y, heading)?;
    if w.byte(g::TALK_REASON) == 0 {
        return Some(());
    }
    let slots = w.word(g::SPEAKER_SLOTS);
    let guide = if slots >> 8 == 0xff || w.word(0) & 0x80 != 0 { slots & 0xff } else { slots >> 8 };
    if super::native_script::talk_as_said(w, guide)? {
        w.set_byte(SCENE_COUNT, w.byte(SCENE_COUNT).wrapping_add(1));
    }
    w.set_byte(g::TALK_REASON, 0);
    Some(())
}

/// `loc_040f9`'s scan proper (see [`flight_scan`]) at (`x`, `y`) with the
/// heading `heading` ([11C7h]).
fn scan(w: &mut World, x: u16, y: u16, heading: u8) -> Option<()> {
    let mut top = y.wrapping_sub(4);
    if (top as i16) < -0x62 {
        top = 0xff9e;
    }
    for k in 0..9u16 {
        let row = top.wrapping_add(k);
        if (row as i16).unsigned_abs() > 0x62 {
            continue;
        }
        let (di, bp, hi) = map_cell(w, x, row);
        let (mut di, mut dx) = (di.wrapping_sub(4), hi.wrapping_sub(4));
        if hi < 4 {
            di = di.wrapping_add(bp);
            dx = dx.wrapping_add(bp);
        }
        for _ in 0..9 {
            if w.cell(di) & 0x40 != 0 {
                if let Some(p) = place_of_cell(w, di) {
                    found_on_the_way(w, p, x, y, heading)?;
                }
            }
            di = di.wrapping_add(1);
            dx = dx.wrapping_add(1);
            if dx >= bp {
                dx = dx.wrapping_sub(bp);
                di = di.wrapping_sub(bp);
            }
        }
    }
    Some(())
}

/// For the check of `loc_040f9`: on the way ([11C9h] bits 3) with someone
/// in the party, the scan at the player's map position and heading
/// [11C7h] (the remark's display, the heading's new course `loc_04944`
/// and the buttons left out).
pub fn scan_check(w: &mut World) -> Option<()> {
    if w.byte(0x11c9) & 3 == 0 || w.word(0x10) == 0 {
        return Some(());
    }
    let (x, y) = map_position(w);
    scan(w, x, y, w.byte(0x11c7))
}

/// `loc_0409a`: the place whose map cell (word 6) is `di`.
fn place_of_cell(w: &World, di: u16) -> Option<u16> {
    let mut p = place::FIRST;
    while p + place::SIZE <= STORY_END && w.word(p) != 0xffff {
        if w.word(p + 6) == di {
            return Some(p);
        }
        p += place::SIZE;
    }
    None
}

/// One place of the scan (see [`flight_scan`]).
fn found_on_the_way(w: &mut World, p: u16, x: u16, y: u16, heading: u8) -> Option<()> {
    if w.byte(p + place::FLAGS) & super::game::location_flag::UNDISCOVERED == 0 {
        return Some(());
    }
    if w.byte(g::GAME_PHASE) < w.byte(p + 0x0b) {
        return Some(());
    }
    let (px, py) = (w.word(p + 2), w.word(p + 4));
    if px == x && py == y {
        return Some(());
    }
    let rel = super::native_step::direction(x, y, px, py).wrapping_sub(heading).wrapping_add(0x60);
    if rel >= 0xc0 {
        return Some(());
    }
    let behind = rel >= 0x60;
    w.set_word(0x11f5, 0xce + 2 * behind as u16);
    w.set_byte(0xe1, behind as u8);
    let kind = w.byte(p + place::KIND);
    let t = match kind {
        0..=0x1f => 0,
        0x20 => 1,
        0x21..=0x27 => 2,
        0x28..=0x2f => 3,
        _ => 1,
    };
    w.set_word(0x11f3, t + 0x48);
    w.set_byte(g::TALK_REASON, 3);
    super::native_script::discover(w, p)?;
    // `loc_04944`: the flight steers again (`loc_050be`) and heads for
    // the place found (`loc_04965`: the target, no screen point, the
    // heading towards it, [11CCh] 80h). (The cursor, the buttons and the
    // panel's slots: display.)
    let d = super::native_step::direction(x, y, px, py);
    w.update::<super::travel::Travel>(|t| {
        t.keep_heading = 0;
        t.target = p;
        t.no_target = 0;
        t.heading = d;
        t.carry = 0x80;
    });
    Some(())
}
