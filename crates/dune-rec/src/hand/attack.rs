//! The attack (troop job 6): your troops at a Harkonnen place strike, or
//! are struck. The rule itself, without the machine, is
//! [`super::native_raids::attack`]; these ports follow the original
//! instruction by instruction.

use super::entry;
use super::game::{Troop, troop_state};
use super::{B, Ctx, W, entered, globals as g, r8};
use super::{math, pure, troops};
use pc::{
    Machine,
    cpu::{AX, BX, CX, DI, DX, ES, SI},
    rec::Bail,
};

/// The Harkonnens' palace, the last place to take.
const PALACE: u16 = 0x11c;
/// Bytes of the globe's map (`TABLAT`'s cells).
const MAP_CELLS: u16 = 0xc5f9;
/// Bit 80h of a troop's byte 10h: a Harkonnen troop.
const HARKONNEN: u8 = 0x80;

/// `loc_07399`: the troop SI to training (state 4), the war over.
pub fn stand_down(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7399)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    Troop(c.reg(SI)).set_state(&mut c, 4);
    c.ret()
}

/// `loc_0739e`, job 6: the attack of troop SI on the place DI. At the
/// Harkonnens' palace the endgame goes on ([`palace_taken`]). Elsewhere
/// the place's forces are measured: no Harkonnen strength left, and the
/// troops meet (`loc_07429`); else a random byte below the strike odds
/// lets the troop [`strike`], and one at or past them leaves it
/// [`struck`].
pub fn attack(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x739e, "job: attack", |w, r| { let _ = &r; super::native_jobs::work(w, 6, r.si, r.di) }, attack_frame)
}

fn attack_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x739e)?;
    let mut c = Ctx::new(m);
    let palace = c.reg(DI) == PALACE;
    c.run(start, if palace { 6 } else { 4 })?;
    let skip = c.byte(g::SKIP_HARKONNEN_TAKE);
    c.set_byte(g::SKIP_HARKONNEN_TAKE, skip | 1);
    super::rule_paths::hit(c.m, "attack: the palace", palace);
    if palace {
        return palace_taken(&mut c);
    }
    c.call(entry::MEASURE_PLACE_FORCES, 0x73dc)?;
    if c.word(g::TOPIC_PLACE_HARKONNEN_STRENGTH) == 0 {
        super::rule_paths::hit(c.m, "attack: nobody left", true);
        c.run(0x73dc, 2)?;
        return c.jump(entry::TROOPS_MEET);
    }
    c.run(0x73dc, 3)?;
    let draw = math::random_word(&mut c, 0x73e6)? as u8;
    let strikes = draw < c.byte(g::TOPIC_PLACE_STRIKE_ODDS);
    super::rule_paths::hit(c.m, "attack: strikes", strikes);
    super::rule_paths::hit(c.m, "attack: struck", !strikes);
    c.run(0x73e6, if strikes { 2 } else { 3 })?;
    if strikes { strike(&mut c) } else { struck(&mut c) }
}

/// 73A9h: the Harkonnens' palace taken: the endgame's next stage, your
/// troops there to training ([`stand_down`]), the Harkonnens there lost,
/// the map's cells of state 30h to 20h, and event 0F0Ah for the palace.
fn palace_taken(c: &mut Ctx) -> Result<(), Bail> {
    let stage = pure::inc(B, c.economy().endgame_stage as u16) as u8;
    c.update_economy(|t| t.endgame_stage = stage);
    troops::run_for_your_troops(c, entry::STAND_DOWN, 0x73b3)?;
    c.run(0x73b3, 1)?;
    c.call(entry::LOSE_ALL_HARKONNEN_TROOPS, 0x73b6)?;
    let (at, segment) = (c.word(g::MAP_GFX_DATA), c.word(g::MAP_GFX_SEGMENT));
    let _ = at; // `xor di, di`: the map starts its segment
    let held: Vec<u16> = (0..MAP_CELLS).filter(|&o| c.byte_at_seg(segment, o) & 0x30 == 0x30).collect();
    c.run(0x73b6, 3)?;
    c.set_sreg(ES, segment);
    c.set_reg(DI, 0);
    c.set_reg(CX, MAP_CELLS);
    c.run(0x73bf, 7 * MAP_CELLS as u32 + held.len() as u32 + 3)?;
    for o in held {
        let cell = c.byte_at_seg(segment, o);
        c.set_byte_at_seg(segment, o, cell & 0xef);
    }
    let last = c.byte_at_seg(segment, MAP_CELLS - 1);
    c.set_reg(AX, ((last & 0x30) as u16) << 8 | 0x0a);
    c.set_reg(CX, 0);
    c.set_reg(DI, PALACE);
    c.jump(entry::CALL_29F0_F)
}

/// 73EFh: the troop SI strikes the Harkonnen troops at DI, each with its
/// yield shared among them ([`strike_troop`]); what they lost is added
/// to its word 0Ch. With none left standing the troops meet.
fn strike(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x73ef, 1)?;
    let (harkonnens, _) = troops::troop_sides(c, 0x73f2)?;
    c.run(0x73f2, 2)?;
    c.push(harkonnens);
    c.call(entry::TROOP_YIELD, 0x73f6)?;
    let mut share = c.reg(AX);
    if harkonnens != 0 {
        share /= harkonnens;
    }
    let blow = (share as u8).saturating_add(1);
    let full = share as u8 == 0xff;
    c.run(0x73f6, 2 + if harkonnens != 0 { 2 } else { 0 } + 3 + full as u32 + 5)?;
    c.pop();
    c.set_reg(AX, share);
    c.set_reg(DX, blow as u16);
    c.set_reg(CX, 0);
    c.set_reg(BX, 0);
    troops::run_for_each_troop(c, entry::STRIKE_TROOP, 0x7411)?;
    let (lost, standing) = (c.reg(CX), c.reg(BX));
    c.run(0x7411, if standing == 0 { 3 } else { 4 })?;
    let t = Troop(c.reg(SI));
    let rate = t.rate(c);
    t.set_rate(c, rate.wrapping_add(lost));
    c.or(W, standing, standing);
    super::rule_paths::hit(c.m, "attack: all struck down", standing == 0);
    if standing == 0 {
        return c.jump(entry::TROOPS_MEET);
    }
    c.ret()
}

/// 751Dh: the troop SI is struck by the Harkonnens' strength over your
/// troops there ([`troops::scaled_by_troop`]), added to its word 0Eh.
/// Left without men it gets 1Eh..9Dh new ones and is started; with no
/// attacker left the place is given up (`loc_074b6`).
fn struck(c: &mut Ctx) -> Result<(), Bail> {
    let ours = c.byte(g::TOPIC_PLACE_OUR_TROOPS) as u16;
    let mut share = c.word(g::TOPIC_PLACE_HARKONNEN_STRENGTH);
    let mut left = 0;
    if ours != 0 {
        (share, left) = (share / ours, share % ours);
    }
    let _ = left; // the remainder: `mov dx, ax` follows
    c.run(0x751d, 5 + (ours != 0) as u32 + 2)?;
    c.set_reg(CX, ours);
    c.set_reg(AX, share);
    c.set_reg(DX, share);
    c.call(entry::SCALED_BY_TROOP, 0x7531)?;
    let lost = c.reg(AX);
    let t = Troop(c.reg(SI));
    let size = t.size(c);
    let stands = size > lost as u8;
    c.run(0x7531, if stands { 4 } else { 5 })?;
    let taken = t.word_0e(c);
    t.set_word_0e(c, taken.wrapping_add(lost));
    let rest = c.sub(B, size as u16, lost & 0xff);
    t.set_size(c, rest as u8);
    super::rule_paths::hit(c.m, "attack: troop beaten", !stands);
    if stands {
        return c.ret();
    }
    let men = math::random_masked(c, 0x7f, 0x753f)?;
    c.run(0x753f, 3)?;
    let men = (men as u8).wrapping_add(0x1e);
    c.set_reg8(r8::AL, men);
    t.set_size(c, men);
    c.call(entry::START_TROOP, 0x7547)?;
    c.run(0x7547, 1)?;
    let (_, attackers) = troops::troop_sides(c, 0x754a)?;
    c.run(0x754a, 3)?;
    c.or(W, attackers, attackers);
    if attackers == 0 {
        c.call(entry::ABANDON_LOCATION, 0x7551)?;
        c.run(0x7551, 1)?;
    }
    c.ret()
}

/// `loc_07552`, each troop of [`strike`]: a Harkonnen one (counted in
/// BX) loses DX scaled by its skill ([`troops::scaled_by_troop`]), added
/// to CX. One left without men no longer counts: started and held, it
/// loses equipment bit 4 one time in four, and its particle on the map.
pub fn strike_troop(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x7552)?;
    let mut c = Ctx::new(m);
    let t = Troop(c.reg(SI));
    let side = t.byte_10(&mut c) & HARKONNEN;
    if side == 0 {
        c.run(start, 3)?;
        c.test(B, side as u16, HARKONNEN as u16);
        return c.ret();
    }
    c.run(start, 4)?;
    let standing = c.reg(BX).wrapping_add(1);
    c.set_reg(BX, standing);
    c.call(entry::SCALED_BY_TROOP, 0x755c)?;
    let lost = c.reg(AX);
    let size = t.size(&mut c);
    let stands = size > lost as u8;
    c.run(0x755c, if stands { 4 } else { 3 + 8 })?;
    let total = c.reg(CX).wrapping_add(lost);
    c.set_reg(CX, total);
    let rest = c.sub(B, size as u16, lost & 0xff);
    t.set_size(&mut c, rest as u8);
    if stands {
        return c.ret();
    }
    let state = t.state(&mut c);
    t.set_state(&mut c, state | troop_state::STARTED);
    let b = t.byte_10(&mut c);
    t.set_byte_10(&mut c, b | 0x10);
    c.set_reg(BX, standing.wrapping_sub(1));
    c.save(&[BX, CX, DX]);
    let loses = math::rand_masked_zero(&mut c, 3, 0x7575)?;
    c.run(0x7575, if loses { 4 } else { 2 })?;
    if loses {
        let at = t.location(&mut c);
        c.set_reg(DI, at);
        let e = t.equipment(&mut c);
        t.set_equipment(&mut c, e & 0xfb);
        c.call(entry::REMOVE_TROOP_EQUIPMENT, 0x7581)?;
        c.run(0x7581, 1)?;
    }
    let shown = troops::troop_particle_found(&mut c, 0x7584)?;
    c.run(0x7584, if shown { 2 } else { 5 })?;
    if shown {
        c.call(entry::PARTICLES_REMOVE_PARTICLE, 0x7589)?;
        c.run(0x7589, 4)?;
    }
    c.restore(&[BX, CX, DX]);
    c.ret()
}
