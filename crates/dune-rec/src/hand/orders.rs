//! The orders given to the troop shown on the map: its menu, the jobs and
//! the equipment asked for.

use super::entry;
use super::game::Troop;
use super::{B, Ctx, W, entered, globals as g, r8};
use super::{tails, troops};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CX, DI, DS, ES, SI},
    rec::Bail,
};

/// The player's own troop (record 1).
const OWN_TROOP: u16 = 0x8e0;
/// Bit 4000h of a menu entry's phrase: greyed.
const GREYED: u16 = 0x4000;
/// The entry "Specialize in the army" (phrase 77h).
const ARMY: u16 = 0x77;

/// The menus of orders (each a list of phrase and routine, a byte before
/// them): for the player's prospectors (state 2), and by activity.
mod menu {
    pub const PROSPECTORS: u16 = 0x215a;
    pub const SPICE: u16 = 0x216e;
    pub const ARMY: u16 = 0x2182;
    /// The army's when it spies (state 5).
    pub const SPIES: u16 = 0x219a;
    pub const ECOLOGY: u16 = 0x21a6;
}

/// `loc_069b3`: the shown troop's orders put up, the menu by its state
/// and activity. Its first entry is greyed before phase 10h; the army's
/// second ([`order_attack`]) from 30 (1Eh) off to the nearest fort; and
/// "Specialize in the army" until event bit 20h allows it.
pub fn open_orders(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x69b3)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x69b6)?;
    let state = t.state(&mut c) & 0x0f;
    let mut list = menu::PROSPECTORS;
    let mut cost = 5;
    if state != 2 {
        c.run(0x69b6, 6)?;
        c.set_reg(BP, list);
        c.set_reg8(r8::AL, state);
        let activity = troops::activity(&mut c, 0x69c5)?;
        cost = 0;
        list = match activity {
            0 => {
                cost += 3;
                menu::SPICE
            }
            1 => {
                let far = c.word(g::NEAREST_HIGH_UNMAPPED) >= 0x1e;
                let at = c.word(menu::ARMY + 6) & !GREYED;
                c.set_word(menu::ARMY + 6, if far { at | GREYED } else { at });
                cost += 9 + far as u32 + 4;
                if state == 5 {
                    cost += 2;
                    menu::SPIES
                } else {
                    menu::ARMY
                }
            }
            _ => {
                cost += 5;
                menu::ECOLOGY
            }
        };
        if list != menu::SPIES {
            let early = c.progress().phase < 0x10;
            let first = c.word(list + 2) & !GREYED;
            c.set_word(list + 2, if early { first | GREYED } else { first });
            cost += 3 + early as u32;
        }
    }
    let mut last = state as u16;
    if list != menu::SPIES {
        // The entry of the army's speciality, if there is one.
        cost += 1;
        let mut at = list - 2;
        loop {
            at += 4;
            last = c.word(at) & 0x0fff;
            cost += 4;
            if last == 0 {
                break;
            }
            cost += 2;
            if last == ARMY {
                let allowed = c.progress().event_flags & 0x20 != 0;
                cost += 2 + !allowed as u32 + 1;
                if !allowed {
                    last |= GREYED;
                }
                c.set_word(at, last);
                break;
            }
        }
    }
    c.run(if state == 2 { 0x69b6 } else { 0x69c5 }, cost + 2)?;
    c.set_reg(AX, last);
    c.set_reg(BP, list);
    c.set_reg(BX, 0x0f66);
    c.jump(entry::PUSH_SCREEN)
}

/// `loc_06a45`: the order to attack: state 1 (its activity kept), then,
/// unless a script refuses, the shown troop on its way to the nearest
/// fort ([`tails::move_troop_to`]).
pub fn order_attack(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6a45)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg8(r8::AL, 1);
    c.call(entry::SET_SHOWN_TROOP_JOB_KEEPING_BITS, 0x6a4a)?;
    c.run(0x6a4a, 2)?;
    c.set_byte(g::SKIP_BOX_RESTORE, 1);
    let t = troops::shown_troop_record(&mut c, 0x6a52)?;
    c.run(0x6a52, 3)?;
    let b = t.byte_10(&mut c);
    t.set_byte_10(&mut c, b & 0xbf);
    let at = t.location(&mut c);
    c.set_reg(DI, at);
    c.call(entry::DESCRIBE_PLACE, 0x6a5c)?;
    c.run(0x6a5c, 2)?;
    let fort = c.situation().nearest_high_unmapped.record;
    c.set_reg(DI, fort);
    let allowed = c.call_zf(0x82da, 0x6a63)?;
    if !allowed {
        c.run(0x6a63, 1)?;
        return c.jump(entry::SET_TROOP_ACTIVITY);
    }
    c.run(0x6a63, 2)?;
    c.call(entry::REFRESH_MAP_PANEL_BUTTONS, 0x6a68)?;
    c.run(0x6a68, 1)?;
    c.jump(entry::TROOP_SET_OUT)
}

/// `loc_06a71`: the order to specialize in spice (activity 0); the
/// player's own troop into its state 1, and the screen's buttons again.
pub fn order_spice(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6a71)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x6a74)?;
    let own = t.offset() == OWN_TROOP;
    c.run(0x6a74, if own { 5 } else { 3 })?;
    c.set_reg8(r8::CL, 0);
    if !own {
        return c.jump(entry::CHANGE_SHOWN_TROOP_JOB);
    }
    let cx = c.reg(CX);
    c.set_reg(CX, cx.wrapping_add(1));
    c.call(entry::CHANGE_SHOWN_TROOP_JOB, 0x6a80)?;
    c.run(0x6a80, 1)?;
    c.jump(entry::INSTALL_CURRENT_UI_LIST)
}

/// `loc_06a83`: the order to specialize in the army (state 4).
pub fn order_army(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6a83)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg8(r8::CL, 4);
    c.jump(entry::CHANGE_SHOWN_TROOP_JOB)
}

/// `loc_06a87`: the order to specialize in ecology (state 8), on into
/// [`tails::change_shown_troop_job`].
pub fn order_ecology(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x6a87)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.set_reg8(r8::CL, 8);
    tails::change_shown_troop_job(c.m, 0x6a89)
}

/// `loc_07734`: the shown troop to fetch weapons: the first kind it has
/// not (2 to 5: knives, guns, modules, atomics); with all of them it says
/// so ([`troop_says`], 0Fh).
pub fn order_weapons(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7734)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x7737)?;
    let has = t.equipment(&mut c);
    let missing = (2..=5u8).find(|&kind| has & 0x80 >> kind == 0);
    let looked = missing.map_or(4, |kind| kind as u32 - 1);
    c.run(0x7737, 3 + 2 + 4 * (looked - 1) + if missing.is_none() { 2 } else { 0 })?;
    let last = missing.unwrap_or(5);
    c.set_reg8(r8::AL, has);
    c.set_reg8(r8::CL, 0x80 >> last);
    c.set_reg(BX, last as u16);
    match missing {
        Some(_) => fetch_equipment(&mut c),
        None => {
            c.set_reg8(r8::AL, 0x0f);
            troop_says(&mut c)
        }
    }
}

/// `loc_0776d`: the shown troop to fetch what it digs or flies with: a
/// harvester (kind 0), then an ornithopter (1); with both it says so.
pub fn order_machine(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x776d)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x7770)?;
    let has = t.equipment(&mut c);
    let harvester = has & 0x80 != 0;
    c.run(0x7770, 4 + if harvester { 4 } else { 0 })?;
    c.set_reg8(r8::AL, if harvester { 0x0f } else { has });
    c.set_reg(BX, harvester as u16);
    if harvester && has & 0x40 != 0 {
        troop_says(&mut c)
    } else {
        fetch_equipment(&mut c)
    }
}

/// 7780h: equipment of kind BX (its phrase, E8h on, in [1203h]) for the
/// shown troop: from its own place ([`troops::troop_take_equipment`], the
/// panel then as when it is closed, 7D81h), else from the nearest place
/// with one to spare: the troop goes there (state 3, unless a script
/// refuses), its word 0Eh the kind and its bit, word 0Ch the place it
/// left. With none anywhere it says so (0Eh).
fn fetch_equipment(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x7780, 5)?;
    c.save(&[SI]);
    let kind = c.reg(BX);
    c.set_reg(AX, kind.wrapping_add(0xe8));
    c.set_word(0x1203, kind.wrapping_add(0xe8));
    let none_here = c.call_cf(0x77d7, 0x778c)?;
    c.run(0x778c, if none_here { 2 } else { 3 })?;
    if !none_here {
        c.restore(&[SI]);
        return c.jump(entry::EQUIPMENT_CHANGED);
    }
    c.call(entry::NEAREST_LOCATION_WITH_SPARE, 0x7795)?;
    let found = c.word(0x470c) != 0xffff;
    c.run(0x7795, if found { 3 + 7 } else { 3 + 1 })?;
    c.restore(&[SI]);
    if !found {
        c.set_reg8(r8::AL, 0x0e);
        return troop_says(c);
    }
    let kind = c.reg8(r8::BL);
    let bit = if kind & 0x1f < 8 { 0x80 >> (kind & 0x1f) } else { 0 };
    c.set_reg8(r8::CL, kind);
    c.set_reg8(r8::BH, bit);
    c.save(&[BX, SI]);
    let place = c.word(0x470e);
    c.push(place);
    c.call(entry::SET_SHOWN_TROOP_JOB_3, 0x77ac)?;
    c.run(0x77ac, 4)?;
    c.restore(&[AX, SI, DI]);
    let allowed = c.call_zf(0xa1e2, 0x77b2)?;
    if !allowed {
        c.run(0x77b2, 1 + 1)?;
        return c.jump(entry::OPEN_ONMAP_RESOURCE);
    }
    c.run(0x77b2, 5)?;
    let t = Troop(c.reg(SI));
    let wanted = c.reg(AX);
    t.set_word_0e(c, wanted);
    let left = t.location(c);
    c.set_reg(AX, left);
    t.set_rate(c, left);
    c.call(entry::TROOP_SET_OUT, 0x77c0)?;
    c.run(0x77c0, 2)?;
    c.set_byte(g::SKIP_BOX_RESTORE, 1);
    c.jump(entry::REFRESH_MAP_PANEL_BUTTONS)
}

/// 77CAh: the order's screen closed, and the troop SI's remark AL
/// (`comment_on_troop`).
fn troop_says(c: &mut Ctx) -> Result<(), Bail> {
    // Its `mov al` (77C8h) or `jmp` is in the caller's `run`.
    c.run(0x77ca, 3)?;
    c.save(&[AX, SI]);
    c.call(entry::POP_SCREEN, 0x77cf)?;
    c.run(0x77cf, 3)?;
    c.restore(&[AX, SI]);
    c.call(entry::COMMENT_ON_TROOP, 0x77d4)?;
    c.run(0x77d4, 1)?;
    c.jump(entry::OPEN_ONMAP_RESOURCE)
}

// --- Clicks on the equipment panel ------------------------------------------

/// `loc_07e97` and `loc_07eb8`, a click on the equipment panel: one of
/// the troop's (7E97h, the rect 1936h) put back with the place's spare, or
/// one of those taken (7EB8h, the rect 1940h; not of a kind the troop has
/// already), the kind by the click's place across; then the panel drawn
/// again.
pub fn equipment_panel_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let (rect, columns, back) = match start {
        0x7e97 => (0x1936, 0x4c7c, true),
        0x7eb8 => (0x1940, 0x4c60, false),
        _ => return Err(Bail),
    };
    let mut c = Ctx::new(m);
    if c.map_selection().equipment_panel == 0 {
        c.run(start, 3)?;
        c.cmp(B, 0, 0);
        return c.ret();
    }
    c.run(start, 4)?;
    c.set_reg(DI, rect);
    let inside = super::cursor::inside_rect(&mut c, start + 0x0d)?;
    c.run(start + 0x0d, if inside { 3 } else { 2 })?;
    if !inside {
        return c.ret();
    }
    c.set_reg(SI, columns);
    let on_a_kind = c.call_cf(0x7ee2, start + 0x15)?;
    if !on_a_kind {
        c.run(start + 0x15, 2)?;
        return c.ret();
    }
    let kind = c.reg(DI);
    let (spare, own) = (g::LOCATION_SPARE_EQUIPMENT.wrapping_add(kind), troops::SPREAD_EQUIPMENT.wrapping_add(kind));
    let (spares, has) = (c.byte(spare), c.byte(own));
    if back {
        c.run(start + 0x15, 5)?;
        c.set_byte(own, has.wrapping_sub(1));
        c.set_byte(spare, spares.wrapping_add(1));
    } else {
        c.run(start + 0x15, if has == 0 { 6 } else { 4 })?;
        if has != 0 {
            c.cmp(B, has as u16, 0);
            return c.ret();
        }
        c.set_byte(own, has.wrapping_add(1));
        c.set_byte(spare, spares.wrapping_sub(1));
    }
    c.call(entry::DRAW_EQUIPMENT_PANEL, 0x7ee1)?;
    c.run(0x7ee1, 1)?;
    c.ret()
}

// --- Clicks on the map ------------------------------------------------------

/// `loc_0872c`, a click on the particle SI of the map: its troop shown
/// ([`show_troop_on_map`]), or its place told again if it is the one shown
/// already. Out of reach ([`g::REACH`] below 2) only the troops at the
/// player's place answer.
pub fn troop_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x872c)?;
    let mut c = Ctx::new(m);
    let particle = super::game::Particle(c.reg(SI));
    let t = Troop(particle.owner(&mut c));
    let number = t.id(&mut c);
    let reach = c.word(g::REACH) >= 2;
    let at = t.location(&mut c);
    let here = at == c.word(g::PLACE);
    let shown = number == c.byte(g::SHOWN_TROOP);
    let answers = reach || here;
    c.run(start, 4 + if reach { 0 } else { 3 } + if !answers { 1 } else if shown { 3 } else { 4 })?;
    c.set_reg(SI, t.offset());
    c.set_reg8(r8::AL, number);
    if !reach {
        c.set_reg(DI, at);
    }
    if !answers {
        let place = c.word(g::PLACE);
        c.cmp(super::W, at, place);
        return c.ret();
    }
    if shown {
        return c.jump(entry::SELECT_PLACE_AND_TELL);
    }
    c.set_byte(g::SHOWN_TROOP, number);
    show_troop_on_map(c.m, 0x8685)
}

/// `loc_08685`: the troop [`g::SHOWN_TROOP`] shown on the map: the marker,
/// the selection, the caption, the panel and the list of the one before
/// dropped; then, for a troop of yours, its place marked, its orders'
/// screen and its place's words.
pub fn show_troop_on_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8685)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_byte(g::SKIP_BOX_RESTORE, 1);
    c.call(entry::REMOVE_TROOP_MARKER_PARTICLE, 0x868d)?;
    c.run(0x868d, 1)?;
    c.call(entry::DROP_SELECTED_TROOP, 0x8690)?;
    c.run(0x8690, 1)?;
    c.call(entry::DROP_CAPTION, 0x8693)?;
    c.run(0x8693, 1)?;
    c.call(entry::REDRAW_DIRTY_PANEL, 0x8696)?;
    c.run(0x8696, 1)?;
    c.call(entry::DROP_POINT_LIST, 0x8699)?;
    let number = c.byte(g::SHOWN_TROOP);
    c.run(0x8699, 4)?;
    c.set_reg8(r8::AL, number);
    c.cmp(B, number as u16, 0x43);
    if number > 0x43 {
        return c.ret();
    }
    let yours = c.call_cf(0x6906, 0x86a3)?;
    c.run(0x86a3, if yours { 4 } else { 2 })?;
    if !yours {
        return c.ret();
    }
    c.set_byte(g::CAPTIONED_TROOP, number);
    c.save(&[SI]);
    c.call(entry::MARK_TROOP_LOCATION, 0x86ac)?;
    c.run(0x86ac, 3)?;
    c.restore(&[SI]);
    c.save(&[SI]);
    c.call(entry::OPEN_SELECTION_ORDERS_SCREEN, 0x86b1)?;
    c.run(0x86b1, 3)?;
    c.restore(&[SI]);
    let at = Troop(c.reg(SI)).location(&mut c);
    c.set_reg(DI, at);
    c.call(entry::SELECT_PLACE_AND_TELL, 0x86b8)?;
    c.run(0x86b8, 1)?;
    c.ret()
}

/// `loc_05fb0`, a click on the map near the place DI: its caption drawn
/// (`draw_location_caption`), with the menu to send a messenger there
/// (20DAh) from a palace or a sietch when the place the player is at has
/// an ornithopter to spare, or (20E6h) from the desert once event bit 40h
/// lets them ride there.
pub fn place_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5fb0)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::DROP_POINT_LIST, 0x5fb3)?;
    c.run(0x5fb3, 1)?;
    c.call(entry::REDRAW_MAP_AND_PANEL, 0x5fb6)?;
    let place = c.word(g::PLACE);
    let here = c.reg(DI) == place;
    let progress = c.progress();
    let (kind, room) = (progress.place_kind, progress.room);
    let desert = kind == 0xff;
    let rides = progress.event_flags & 0x40 != 0;
    let (cost, menu) = if here {
        (2, None)
    } else if desert {
        (4 + 2 + rides as u32, rides.then_some(0x20e6))
    } else if room <= 2 {
        (6 + 3, Some(0x20da))
    } else {
        (6 + if kind >= 0x20 { 2 } else { 4 + 3 }, (kind < 0x20).then_some(0x20da))
    };
    if menu != Some(0x20da) {
        c.run(0x5fb6, cost + if menu.is_some() { 2 } else { 0 })?;
    } else {
        c.run(0x5fb6, cost)?;
        c.save(&[DI]);
        c.set_reg(DI, place);
        c.call(entry::NOTED_SPARE_EQUIPMENT, 0x5fe0)?;
        let spare = c.byte(g::LOCATION_SPARE_EQUIPMENT_1) != 0;
        c.run(0x5fe0, 6 + if spare { 0 } else { 1 } + 2 + 2)?;
        c.restore(&[DI]);
        let entry = c.word(0x20da + 2) & 0x1fff;
        let entry = if spare { entry } else { entry | GREYED };
        c.set_reg(AX, entry);
        c.set_word(0x20da + 2, entry);
    }
    let Some(menu) = menu else {
        return c.jump(entry::DRAW_LOCATION_CAPTION);
    };
    c.set_reg(BP, menu);
    c.save(&[BP]);
    c.call(entry::DRAW_LOCATION_CAPTION, 0x6007)?;
    c.run(0x6007, 3)?;
    c.restore(&[BP]);
    c.set_reg(BX, 0x5f91);
    c.jump(entry::PUSH_SCREEN)
}

/// `loc_086fa`, the next troop: the map's particles looked through for the
/// player's troop of the next number up from the one shown (in a circle),
/// which is then clicked ([`troop_click`]).
pub fn next_troop(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use super::game::Particle;
    entered(start, 0x86fa)?;
    let mut c = Ctx::new(m);
    let count = c.word(g::PARTICLES);
    if count == 0 {
        c.run(start, 4 + 1)?;
        c.set_reg(AX, 0);
        c.set_reg(CX, 0);
        c.set_reg(SI, g::PARTICLES + 2);
        return c.ret();
    }
    let shown = c.byte(g::SHOWN_TROOP);
    let (mut nearest, mut found) = (0xffu8, 0u16);
    let mut ah = (count >> 8) as u8;
    let mut owner = 0;
    let mut cost = 4 + 3;
    for k in 0..count {
        let p = Particle(g::PARTICLES + 2 + Particle::SIZE * k);
        owner = p.owner(&mut c);
        cost += 3 + 2;
        if Troop(owner).state(&mut c) >= 0x80 {
            continue;
        }
        ah = Troop(owner).id(&mut c).wrapping_sub(shown);
        cost += 3;
        if ah != 0 {
            cost += 2;
            if ah <= nearest {
                cost += 2;
                (nearest, found) = (ah, p.offset());
            }
        }
    }
    c.run(start, cost + 2 + 1)?;
    c.set_reg(AX, (ah as u16) << 8 | shown as u16);
    c.set_reg8(r8::BH, nearest);
    c.set_reg(BP, owner);
    c.set_reg(CX, 0);
    c.set_reg(DI, found);
    c.or(W, found, found);
    if found == 0 {
        c.set_reg(SI, g::PARTICLES + 2 + Particle::SIZE * count);
        return c.ret();
    }
    c.set_reg(SI, found);
    troop_click(c.m, 0x872c)
}

/// `loc_07cbb`: the equipment panel of the troop selected opened, its
/// screen's list put up: the panel's place found (a troop that has none
/// open tells its place again until it does, twice more at most), the
/// troop's equipment and what its place has to spare noted, then drawn
/// ([`super::map::draw_equipment_panel`]).
pub fn open_equipment_panel(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7cbb)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    c.update_map_selection(|t| t.equipment_panel = 1);
    c.set_reg(BP, 0x2012);
    c.set_reg(BX, 0x7d68);
    c.call(entry::PUSH_SCREEN, 0x7cc9)?;
    c.run(0x7cc9, 1)?;
    c.call(entry::OPEN_ONMAP_RESOURCE, 0x7ccc)?;
    let up = c.map_selection().panel != 0;
    c.run(0x7ccc, if up { 2 } else { 4 })?;
    if !up {
        let selected = c.map_selection().selected;
        c.set_reg(SI, selected);
        c.call(entry::REFRESH_SELECTED_TROOP, 0x7cda)?;
        c.run(0x7cda, 1)?;
        c.call(entry::SELECT_PLACE_AND_TELL, 0x7cdd)?;
        for (at, ret) in [(0x7cddu16, 0x7ce7u16), (0x7ce7, 0x7cf1)] {
            let up = c.map_selection().panel != 0;
            c.run(at, if up { 2 } else { 3 })?;
            if up {
                break;
            }
            c.call(entry::SELECT_PLACE_AND_TELL, ret)?;
        }
    }
    c.run(0x7cf1, 1)?;
    c.call(entry::PLACE_PANEL_RECTS, 0x7cf4)?;
    c.run(0x7cf4, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x7cf7)?;
    c.run(0x7cf7, 3)?;
    let equipment = t.equipment(&mut c);
    c.set_reg8(r8::AL, equipment);
    c.set_byte(g::TOPIC_TROOP_EQUIPMENT_GAINED, equipment);
    c.call(entry::SPREAD_TROOP_EQUIPMENT, 0x7d00)?;
    let t = Troop(c.reg(SI));
    c.run(0x7d00, 2)?;
    let at = t.location(&mut c);
    c.set_reg(DI, at);
    c.call(entry::NOTED_SPARE_EQUIPMENT, 0x7d06)?;
    c.run(0x7d06, 1)?;
    c.set_word(g::TEXT_BOX_FLAGS, 0);
    super::map::draw_equipment_panel(c.m, 0x7d0c)
}

/// `loc_08064`, "move": the map waits for a click on where the shown troop
/// is to go (1AACh). The player's own troop is given up to three places
/// ([`g::PICKED_LOCATIONS`], from its orders at
/// [`g::FOLLOWED_TROOP_PLACE`], and how many: [`g::PICKED_COUNT`]).
pub fn order_move(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8064)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg(AX, 0x1aac);
    c.call(entry::SET_CLICK_HANDLER, 0x806a)?;
    c.run(0x806a, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x806d)?;
    if t.offset() != OWN_TROOP {
        c.run(0x806d, 4)?;
        c.set_reg(AX, 0x54);
        c.call(entry::SHOW_PHRASE_ON_MAP, 0x8079)?;
        c.run(0x8079, 3)?;
        c.set_reg(BP, 0x212e);
        c.set_reg(BX, 0x824d);
        return c.jump(entry::PUSH_SCREEN);
    }
    // (`repne scasw` looks at a fourth word when no place is free; it is
    // past the three, and the count is 3 whatever it holds.)
    let places = [0, 2, 4].map(|k| c.word(g::FOLLOWED_TROOP_PLACE + k));
    let count = places.iter().position(|&p| p == 0).unwrap_or(3) as u16;
    c.run(0x806d, 2 + 11 + (count as u32 + 1) + 2 + 1 + 2)?;
    let ds = c.sreg(DS);
    c.push(ds);
    c.pop();
    c.set_sreg(ES, ds);
    for (k, p) in places.into_iter().enumerate() {
        c.set_word(g::PICKED_LOCATIONS + 2 * k as u16, p);
    }
    c.set_reg(SI, g::FOLLOWED_TROOP_PLACE + 6);
    c.set_reg(DI, g::PICKED_LOCATIONS + 2 * (count + 1));
    c.set_reg(CX, count);
    c.set_byte(g::PICKED_COUNT, count as u8);
    c.set_reg(AX, 0x55);
    c.call(entry::SHOW_PHRASE_ON_MAP, 0x80a6)?;
    c.run(0x80a6, 1)?;
    c.call(entry::MAP_MODE_FLAG, 0x80a9)?;
    c.run(0x80a9, 1)?;
    c.jump(entry::UNWIND_AND_FADE)
}

/// `loc_08214`: the move ordered ([`order_move`]) to the place DI (the
/// player's own troop: the first of its places, none given up): the troop
/// told ([`tails::move_troop_to`]) and, if it goes, on its way.
pub fn move_given(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8214)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::REDRAW_MAP_MARKS, 0x8217)?;
    c.run(0x8217, 1)?;
    let t = troops::shown_troop_record(&mut c, 0x821a)?;
    let own = t.offset() == OWN_TROOP;
    let mut goes = true;
    if own {
        let places = [0, 2, 4].map(|k| c.word(g::PICKED_LOCATIONS + k));
        goes = places[0] != 0;
        c.run(0x821a, 14 + goes as u32)?;
        let ds = c.sreg(DS);
        c.push(t.offset());
        c.push(ds);
        c.pop();
        c.pop();
        c.set_sreg(ES, ds);
        for (k, p) in places.into_iter().enumerate() {
            c.set_word(g::FOLLOWED_TROOP_PLACE + 2 * k as u16, p);
        }
        c.set_reg(DI, places[0]);
    } else {
        c.run(0x821a, 3)?;
    }
    if goes && c.call_zf(entry::MOVE_TROOP_TO, 0x8238)? {
        c.run(0x8238, 2)?;
        c.call(entry::TROOP_SET_OUT, 0x823d)?;
        c.run(0x823d, 1)?;
        c.call(entry::POP_SCREEN, 0x8240)?;
        c.run(0x8240, 1)?;
        c.call(entry::MAP_CLICK_AND_RESOURCE, 0x8243)?;
        c.run(0x8243, 1)?;
        return c.jump(entry::MAP_PANEL_BUTTONS);
    }
    if goes {
        c.run(0x8238, 1)?;
    }
    c.run(0x8246, 1)?;
    c.call(entry::LEAVE_AND_FADE, 0x8249)?;
    c.run(0x8249, 1)?;
    c.jump(entry::OPEN_ONMAP_RESOURCE)
}
