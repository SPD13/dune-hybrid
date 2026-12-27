//! The simulator's acting player (Stage C of `docs/readable-port-plan.md`):
//! the game's player actions as native primitives, each the game's own
//! routine without its screens, and a script of timed actions
//! (`DAY ACTION ARGS`, one a line, `#` comments):
//!
//! - `ship AMOUNT` or `ship demand`: spice shipped to the Emperor
//!   (`loc_02566`, the comm's answer);
//! - `job TROOP JOB`: troop number TROOP given job JOB (`loc_06a89`, the
//!   orders menu: the troop's comment may refuse it);
//! - `go TROOP PLACE`: troop TROOP sent to the place record PLACE (hex,
//!   `loc_084a6`);
//! - `recruit TROOP`: troop TROOP joins you (`loc_066ce`, its leader
//!   talked to at its sietch: the script vouches for the visit);
//! - `equip TROOP KIND`: troop TROOP takes a piece of kind KIND (0..6)
//!   of its place's spare equipment (`loc_077d7`);
//! - `travel PLACE`: the player goes to the place record PLACE (hex) and
//!   arrives there at once (`hand/native_travel.rs`);
//! - `ask PERSON`: the player talks to the person PERSON (its number)
//!   here and presses the talk's button (`loc_090bd`'s choice): one out of
//!   the party asked to come (`loc_095e2`), one in it to leave
//!   (`loc_09533`), the troop told about (0Eh) to join (`loc_095c1`);
//!   the person's sentence 5 or 6 may refuse;
//! - `room R`: the player walks to room R of the place (its people have
//!   their say first, and may stop it);
//! - `talk PERSON`: a click on the person PERSON here (its talk started);
//!   `next`: a click on the talk's text (it goes on); `troop K`: a click
//!   on your troop in slot K here (character 0Fh);
//! - `phase PP`: the story moved on to phase PP (hex) artificially,
//!   step by step as the game moves it ([`unlock_phase`]);
//! - `buy`: from the smuggler met (character 0Dh's), the next item it
//!   has offered (`loc_02388`) and bought on credit (`loc_023e6`), into
//!   the player's place's equipment (the script vouches for the visit).
//!
//! The decisions are the script's; the rules are the game's.

use super::globals as g;
use super::world::{nm, World};
use super::{economy::Economy, situation::Situation};

/// One action of the script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Ship(Option<u16>),
    Job(u8, u8),
    Go(u8, u16),
    Recruit(u8),
    Buy,
    Equip(u8, u16),
    Travel(u16),
    Ask(u8),
    Room(u8),
    Talk(u8),
    Next,
    Troop(u8),
    Phase(u8),
}

/// A script's line: on day `day` (counted from 0, the time / 16), `action`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timed {
    pub day: u16,
    pub action: Action,
}

/// The script's text read (numbers decimal, places hex).
pub fn parse(text: &str) -> Result<Vec<Timed>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let err = |what: &str| format!("line {}: {what}: {line}", n + 1);
        let num = |s: &str| s.parse::<u16>().map_err(|_| err("a number"));
        let day = num(f[0])?;
        let action = match (f.get(1).copied(), f.len()) {
            (Some("ship"), 3) => Action::Ship(if f[2] == "demand" { None } else { Some(num(f[2])?) }),
            (Some("job"), 4) => Action::Job(num(f[2])? as u8, num(f[3])? as u8),
            (Some("go"), 4) => Action::Go(num(f[2])? as u8, u16::from_str_radix(f[3], 16).map_err(|_| err("a place (hex)"))?),
            (Some("recruit"), 3) => Action::Recruit(num(f[2])? as u8),
            (Some("buy"), 2) => Action::Buy,
            (Some("equip"), 4) => Action::Equip(num(f[2])? as u8, num(f[3])?),
            (Some("ask"), 3) => Action::Ask(num(f[2])? as u8),
            (Some("room"), 3) => Action::Room(num(f[2])? as u8),
            (Some("talk"), 3) => Action::Talk(num(f[2])? as u8),
            (Some("next"), 2) => Action::Next,
            (Some("troop"), 3) => Action::Troop(num(f[2])? as u8),
            (Some("phase"), 3) => Action::Phase(u8::from_str_radix(f[2], 16).map_err(|_| err("a phase (hex)"))?),
            (Some("travel"), 3) => Action::Travel(u16::from_str_radix(f[2], 16).map_err(|_| err("a place (hex)"))?),
            _ => return Err(err("an action (ship, job, go, recruit, buy, equip, travel, ask, room, talk, next, troop, phase)")),
        };
        out.push(Timed { day, action });
    }
    Ok(out)
}

/// The action done.
pub fn act(w: &mut World, a: &Action) -> Option<()> {
    match *a {
        Action::Ship(amount) => {
            let amount = amount.unwrap_or_else(|| w.get::<Economy>().demanded);
            ship(w, amount)
        }
        Action::Job(n, job) => super::native_script::order_job(w, super::native_troops::troop_number(n), job),
        Action::Go(n, place) => super::native_moves::set_out(w, super::native_troops::troop_number(n), place),
        Action::Recruit(n) => troop_joins(w, super::native_troops::troop_number(n)),
        Action::Equip(n, kind) => take_equipment(w, super::native_troops::troop_number(n), kind).map(|_| ()),
        Action::Travel(p) => super::native_travel::travel(w, p),
        Action::Ask(n) => ask(w, n as u16),
        Action::Room(r) => super::native_travel::move_room(w, r),
        Action::Talk(n) => talk(w, n as u16),
        Action::Next => talk_next(w).map(|_| ()),
        Action::Troop(k) => talk_troop(w, k),
        Action::Phase(p) => unlock_phase(w, p),
        Action::Buy => {
            if open_deal(w)? {
                buy_on_credit(w);
            }
            Some(())
        }
    }
}

/// `loc_02566`: `amount` of spice shipped to the Emperor: paid
/// (`loc_02524`: the spice less it, the spice paid more); its share of
/// the demand ([0BCh]) the ratio ([0BEh]: x 100h, at most 1FFh, halved,
/// at least 1); the rating 7 from C0h, 6 above 80h, 5 at 80h, else 4 (the
/// ratio 0 then with flag 8); the flags (40h for 6 and up, 8 for 4; 80h);
/// the demand's day on by the rating and a random 0..3 (by the demands'
/// count), the days left, no call waiting ([1158h]). First Duncan (record
/// 1008h), who takes it, leaves the party when he is in it (bits 42h,
/// `loc_040e6`). The scene over (display), the room is drawn anew.
pub fn ship(w: &mut World, amount: u16) -> Option<()> {
    let duncan = g::CHARACTERS + 0x10 * 3;
    let f = w.byte(duncan + 0x0f);
    if f & 0x40 != 0 && f & 2 != 0 {
        leave_party(w, duncan);
    }
    w.update::<Economy>(|e| e.spice = e.spice.wrapping_sub(amount));
    w.set_word(g::SPICE_PAID, w.word(g::SPICE_PAID).wrapping_add(amount));
    let den = w.get::<Economy>().demanded as u32;
    let num = (amount as u32) << 8;
    if den == 0 || num / den > 0xffff {
        return nm("a division fault");
    }
    let q = (num / den) as u16;
    let mut al = (q.min(0x1ff) >> 1) as u8;
    if al == 0 {
        al = 1;
    }
    let flags = w.get::<Economy>().shipment_flags;
    let (rating, ah) = if al >= 0xc0 {
        (7u16, 0x40u8)
    } else if al > 0x80 {
        (6, 0x40)
    } else if al == 0x80 {
        (5, 0)
    } else {
        (4, 8)
    };
    w.update::<Economy>(|e| {
        e.shipment_ratio = al;
        if rating < 5 && flags & 8 != 0 {
            e.shipment_ratio = 0;
        }
        e.shipment_flags = ah | 0x80;
    });
    w.set_word(g::SHIPMENT_DUE, w.word(g::SHIPMENT_DUE).wrapping_add(rating));
    let mask = ((w.get::<Economy>().demands >> 1) & 3) as u16;
    let r = w.rand_masked(mask);
    w.set_word(g::SHIPMENT_DUE, w.word(g::SHIPMENT_DUE).wrapping_add(r));
    let d = (w.time() >> 4).wrapping_sub(w.word(g::SHIPMENT_DUE)).wrapping_neg();
    w.update::<Situation>(|s| s.shipment_days_left = d as u8);
    w.set_word(g::SHIPMENT_READY, 0);
    super::native_travel::room_drawn(w)
}

/// The built-in player (`--sim-policy`), on the same actions, before each
/// step: a demand waiting (flag 10h) is paid, in full when the spice
/// allows, else with what there is; each troop of yours awaiting orders
/// (job 2, not travelling, not started) is set mining (job 0) where it
/// is; once a day each person present is talked to ([`talk_to_all`]),
/// someone elsewhere visited ([`visit_someone`]), and
/// ([`recruit_somewhere`]) a troop not yet yours is asked to join where
/// that is safe.
pub fn policy(w: &mut World) -> Option<()> {
    // Nothing while a sequence plays (the player has no hand then).
    if w.byte(0x4774) != 0 {
        return Some(());
    }
    let e = w.get::<Economy>();
    if e.shipment_flags & 0x10 != 0 && e.spice > 0 {
        ship(w, e.demanded.min(e.spice))?;
    }
    let mut t = super::world::troop::FIRST;
    while t < g::TROOPS_END {
        let s = w.byte(t + super::world::troop::STATE);
        if s & 0x0f == 2 && s & 0xe0 == 0 {
            super::native_script::order_job(w, t, 0)?;
        }
        t += super::world::troop::SIZE;
    }
    if w.time() & 0x0f == 1 {
        talk_to_all(w)?;
        visit_someone(w)?;
        recruit_somewhere(w)?;
    }
    Some(())
}

/// Whether the player can arrive at the place `p` safely: not the
/// Harkonnens', and the battle check skipping it or no troops of either
/// side there (no ending, no night attack).
fn safe_place(w: &World, p: u16) -> Option<bool> {
    use super::world::place;
    let f = w.byte(p + place::FLAGS);
    Some(f & super::game::location_flag::HARKONNEN == 0 && (super::native_day::skipped(w, p) || super::native_raids::sides(w, p)? == (0, 0)))
}

/// The policy's visit: the people out of the party (below 0Ch) at a
/// discovered place, safe, other than the player's, and the places with
/// troops of yours (in their troop's room); the day's pick (the
/// day modulo their count) flown to, its room walked to, and all there
/// talked to.
pub fn visit_someone(w: &mut World) -> Option<()> {
    use super::world::place;
    let here = w.word(g::PLACE);
    let mut found: Vec<(u16, u8)> = Vec::new();
    for n in 0..0x0cu16 {
        let si = g::CHARACTERS + 0x10 * n;
        let (x, y) = (w.word(si), w.word(si + 2));
        if y & 0xff != 0x80 || w.byte(si + 0x0f) & 0x40 != 0 || y >> 8 == 0 {
            continue;
        }
        let p = (y >> 8) * place::SIZE + place::FIRST - place::SIZE;
        if p + place::SIZE > super::world::STORY_END || p == here {
            continue;
        }
        if w.byte(p + place::FLAGS) & super::game::location_flag::UNDISCOVERED == 0 && safe_place(w, p)? {
            found.push((p, x as u8));
        }
    }
    // And the places with troops of yours, in their troop's room.
    let mut p = place::FIRST;
    while p + place::SIZE <= super::world::STORY_END && w.word(p) != 0xffff {
        if p != here && w.byte(p + place::FLAGS) & super::game::location_flag::UNDISCOVERED == 0 && safe_place(w, p)? {
            let mut n = w.byte(p + place::FIRST_TROOP);
            let mut k = 0;
            while n != 0 && k < 0x100 {
                let t = super::native_troops::troop_number(n);
                if t + super::world::troop::SIZE > super::world::STORY_END {
                    break;
                }
                let s = w.byte(t + super::world::troop::STATE);
                if s < 0x80 && w.byte(t + super::world::troop::BYTE_10) & 0x80 == 0 {
                    let room = if s & 0x20 != 0 && w.byte(p + place::KIND) >= 0x28 { 3 } else { 2 };
                    found.push((p, room));
                    break;
                }
                n = w.byte(t + super::world::troop::NEXT);
                k += 1;
            }
        }
        p += place::SIZE;
    }
    if found.is_empty() {
        return Some(());
    }
    let (p, room) = found[(w.time() >> 4) as usize % found.len()];
    if busy(w) {
        return Some(());
    }
    super::native_travel::travel(w, p)?;
    // Ended, or landed at a place found on the way: no more today.
    if w.byte(g::GAME_ENDING) != 0 || w.word(g::PLACE) != p {
        return Some(());
    }
    if room != 1 {
        if busy(w) {
            return Some(());
        }
        if busy(w) {
        return Some(());
    }
    super::native_travel::move_room(w, room)?;
    }
    talk_here(w)
}

/// The policy's recruiting: the discovered places safe to arrive at (not
/// the Harkonnens', and the battle check skipping them or no troops of
/// either side there: no ending, no night attack) with a troop neither
/// yours nor the Harkonnens'; the day's pick among them (the day modulo
/// their count) is flown to, its troop's room walked to (2, or 3 for a
/// started troop at a place of kind 28h up), and the troop told about
/// asked to join.
pub fn recruit_somewhere(w: &mut World) -> Option<()> {
    use super::world::{place, troop};
    let mut found: Vec<(u16, u8)> = Vec::new();
    let mut p = place::FIRST;
    while p + place::SIZE <= super::world::STORY_END && w.word(p) != 0xffff {
        let f = w.byte(p + place::FLAGS);
        if f & super::game::location_flag::UNDISCOVERED == 0 && safe_place(w, p)? {
            let mut n = w.byte(p + place::FIRST_TROOP);
            let mut k = 0;
            while n != 0 && k < 0x100 {
                let t = super::native_troops::troop_number(n);
                if t + troop::SIZE > super::world::STORY_END {
                    break;
                }
                let s = w.byte(t + troop::STATE);
                if s >= 0x80 && w.byte(t + troop::BYTE_10) & 0x80 == 0 {
                    let room = if s & 0x20 != 0 && w.byte(p + place::KIND) >= 0x28 { 3 } else { 2 };
                    found.push((p, room));
                    break;
                }
                n = w.byte(t + troop::NEXT);
                k += 1;
            }
        }
        p += place::SIZE;
    }
    if found.is_empty() {
        return Some(());
    }
    let (p, room) = found[(w.time() >> 4) as usize % found.len()];
    if busy(w) {
        return Some(());
    }
    super::native_travel::travel(w, p)?;
    // Ended, or landed at a place found on the way: no more today.
    if w.byte(g::GAME_ENDING) != 0 || w.word(g::PLACE) != p {
        return Some(());
    }
    if busy(w) {
        return Some(());
    }
    super::native_travel::move_room(w, room)?;
    if w.word(g::CHARACTERS + 0xe2) & 0xff != 0x80 {
        return Some(());
    }
    ask(w, 0x0e)
}

/// `loc_066ce`: the troop `t`, not yours (state bit 80h) nor the
/// Harkonnens', joins you: one more joined ([28h]; reaching [1178h], phase
/// 4Ch), a point of charisma, awaiting orders (job 2, its started bit
/// kept), stamped, its day today; its place, if never grown (byte 0Bh 0),
/// radius 2 and its circle.
pub fn troop_joins(w: &mut World, t: u16) -> Option<()> {
    use super::world::{place, troop};
    let s = w.byte(t + troop::STATE);
    if s & 0x80 == 0 || w.byte(t + troop::BYTE_10) & 0x80 != 0 {
        return Some(());
    }
    let joined = w.byte(0x28).wrapping_add(1);
    w.set_byte(0x28, joined);
    if joined >= w.byte(0x1178) {
        super::native_script::set_game_phase(w, 0x4c)?;
    }
    super::native_raids::raise_charisma(w, 1);
    let s = w.byte(t + troop::STATE);
    w.set_byte(t + troop::STATE, s & 0x20 | 2);
    super::native_troops::stamp(w, t);
    w.set_byte(t + troop::DAY, (w.time() >> 4) as u8);
    let p = w.word(t + troop::LOCATION);
    if w.byte(p + place::RADIUS) == 0 {
        w.set_byte(p + place::RADIUS, 2);
        super::native_troops::circle(w, p, 2, 0x20)?;
    }
    Some(())
}

/// The smuggler met (character 0Dh's word 0Ch).
fn current_smuggler(w: &World) -> u16 {
    w.word(g::CHARACTERS + 0xd0 + 0x0c)
}

/// `loc_02388`: the deal opened: phase 3Ch at least, the smuggler's mood
/// (`rand_masked` 0..3), its visit today, no answers yet; the next kind
/// in stock after the one offered last
/// ([`super::smuggler_trade::next_offer`]) offered at twice its price's
/// low seven bits. Whether one was offered.
pub fn open_deal(w: &mut World) -> Option<bool> {
    use super::{phrase_args::PhraseArgs, progress::Progress, smuggler_trade};
    super::native_script::set_game_phase(w, 0x3c)?;
    let mood = w.rand_masked(3);
    w.update::<Economy>(|e| e.smuggler_mood = mood as u8);
    let day = (w.time() >> 4) as u8;
    let di = current_smuggler(w);
    let item = w.get::<PhraseArgs>().slots[super::phrase_args::SMUGGLER_ITEM];
    let kinds = w.byte(g::ITEMS_OFFERED);
    let o = smuggler_trade::next_offer(item, kinds, |k| w.byte(di.wrapping_add(4).wrapping_add(k)) != 0);
    w.set_byte(di.wrapping_add(3), day);
    w.update::<Progress>(|t| t.answer_count = 0);
    let Some(k) = o.kind else {
        return Some(false);
    };
    let phrase = k.wrapping_add(smuggler_trade::FIRST_ITEM_PHRASE);
    w.update::<PhraseArgs>(|t| t.slots[super::phrase_args::SMUGGLER_ITEM] = phrase);
    let asked = (w.byte(di.wrapping_add(9).wrapping_add(k)) & 0x7f) << 1;
    w.update::<Economy>(|e| e.smuggler_price = asked);
    Some(true)
}

/// `loc_023e6`: the item offered bought on credit: the price added to the
/// debts (the player's and the smuggler's; a first debt counted, its day
/// today), the talk not ended, the stock one less, the player's place's
/// equipment of that kind one more.
pub fn buy_on_credit(w: &mut World) {
    use super::{phrase_args::PhraseArgs, progress::Progress, smuggler_trade};
    let di = current_smuggler(w);
    let price = w.get::<Economy>().smuggler_price as u16;
    let debt = w.word(di.wrapping_add(0x0e));
    let (_, new) = smuggler_trade::bought_on_credit(debt, price as u8);
    w.set_byte(di.wrapping_add(2), w.byte(di.wrapping_add(2)) & !super::smugglers::smuggler_flag::TALK_ENDED);
    w.update::<Economy>(|e| e.smuggler_price = 0);
    w.update::<Progress>(|t| {
        t.smuggler_debt = t.smuggler_debt.wrapping_add(price);
        if new {
            t.debts = t.debts.wrapping_add(1);
        }
    });
    w.set_word(di.wrapping_add(0x0e), debt.wrapping_add(price));
    w.set_byte(di.wrapping_add(0x10), (w.time() >> 4) as u8);
    let i = w.get::<PhraseArgs>().slots[super::phrase_args::SMUGGLER_ITEM].wrapping_sub(0xe8);
    let s = di.wrapping_add(4).wrapping_add(i);
    w.set_byte(s, w.byte(s).wrapping_sub(1));
    let at = i.wrapping_add(w.word(g::PLACE)).wrapping_add(0x14);
    w.set_byte(at, w.byte(at).wrapping_add(1));
}

/// `loc_02239`, Duncan asked how the spice stands: what may be sent
/// ([`offers`]), no answer yet (3 with spice in store), and the smuggler
/// owed for the longest time, else the next one owed anything after the
/// one told last ([113Fh]), made current ([`meet_smuggler`]; its place in
/// the phrase's words). Without any debt nobody is.
pub fn duncan_accounts(w: &mut World) {
    use super::{phrase_args::PhraseArgs, progress::Progress, smugglers};
    const LAST_TOLD: u16 = 0x113f;
    let spice = w.get::<Economy>().spice;
    w.update::<Economy>(|e| e.answer = if spice != 0 { 3 } else { 0 });
    w.update::<Progress>(|t| (t.smuggler_debt, t.answer_count) = (0, 0));
    offers(w, spice);

    let today = (w.time() >> 4) as u8;
    let (mut longest, mut owed) = (0, 0);
    let mut si = g::SMUGGLERS;
    loop {
        if w.word(si + 0x0e) != 0 && w.byte(si + 2) & 0x60 == 0 {
            let days = today.wrapping_sub(w.byte(si + 0x10));
            if days > longest {
                (longest, owed) = (days, si);
            }
        }
        si += smugglers::SIZE;
        if w.byte(si) == 0xff {
            break;
        }
    }
    if longest == 0 {
        let last = w.word(LAST_TOLD);
        owed = last;
        loop {
            owed += smugglers::SIZE;
            if w.byte(owed) == 0xff {
                owed = g::SMUGGLERS;
            }
            if w.word(owed + 0x0e) != 0 {
                break;
            }
            if owed == last {
                return;
            }
        }
        w.set_word(LAST_TOLD, owed);
    }
    meet_smuggler(w, owed);
    let place = w.byte(owed) as u16;
    w.update::<PhraseArgs>(|t| t.slots[super::phrase_args::SKILLS] = place);
}

/// `loc_022b1`: the four amounts Duncan offers to send, by the spice in
/// store against the demand: with less, all of it, 3/4, half and a
/// quarter; else the demand and all, then by how far it goes past it
/// (noted in bits 6 of the shipment's flags) 3/4 and half of it, 3/4 of
/// it and 1 1/2 times the demand, or 1 1/2 and twice the demand.
fn offers(w: &mut World, spice: u16) {
    let demand = w.get::<Economy>().demanded;
    let more = (demand >> 1).wrapping_add(demand);
    let twice = demand.wrapping_add(demand);
    let half = spice >> 1;
    let most = (spice >> 2).wrapping_add(half);
    let (offers, level) = if spice < demand {
        ([spice, most, half, most.wrapping_sub(half)], 0)
    } else if spice < more {
        ([demand, spice, most, half], 2)
    } else if spice < twice {
        ([demand, spice, most, more], 4)
    } else {
        ([demand, spice, more, twice], 6)
    };
    w.update::<Economy>(|e| {
        e.shipment_offers = offers;
        e.shipment_flags = e.shipment_flags & 0xf9 | level;
    });
}

/// `loc_0235f`: the smuggler `si` made current (character 0Dh's word
/// 0Ch): its flags, patience, debt and the days of the debt.
pub fn meet_smuggler(w: &mut World, si: u16) {
    let debt = w.word(si + 0x0e);
    let (flags, patience) = (w.byte(si + 2), w.byte(si + 1));
    let days = super::smuggler_trade::debt_days((w.time() >> 4) as u8, w.byte(si + 0x10), debt);
    w.set_word(g::CHARACTERS + 0xd0 + 0x0c, si);
    w.update::<super::progress::Progress>(|t| {
        t.smuggler_flags = flags;
        t.smuggler_debt = debt;
        t.debt_days = days;
        t.smuggler_patience = patience;
    });
}

/// `loc_024ee`, the end of Duncan's talk by the answer: taken (below 2),
/// the amount chosen among his [`offers`], ready to be sent, or, asked
/// about a debt ([`g::ANSWER_MODE`]), the debt paid; refused, the
/// smuggler owed remembers it ([`super::smuggler_trade::talk_ended`]).
pub fn duncan_answered(w: &mut World) {
    use super::{progress::Progress, smuggler_trade as st};
    let answer = w.get::<Economy>().answer;
    let about_debt = w.byte(g::ANSWER_MODE) != 0;
    if answer < st::answer::REFUSE {
        if !about_debt {
            let k = st::offer_taken(w.get::<Progress>().answer_count);
            w.update::<Economy>(|e| e.shipment_chosen = e.shipment_offers[k as usize]);
            w.set_word(g::SHIPMENT_READY, 0xffff);
            return;
        }
        let si = current_smuggler(w);
        let debt = w.word(si + 0x0e);
        w.set_word(si + 0x0e, 0);
        w.update::<Progress>(|t| t.debts = t.debts.wrapping_sub(1));
        w.update::<Economy>(|e| e.spice = e.spice.wrapping_sub(debt));
        w.set_word(g::SPICE_PAID, w.word(g::SPICE_PAID).wrapping_add(debt));
    } else if about_debt {
        let si = current_smuggler(w);
        w.set_byte(si + 2, st::talk_ended(w.byte(si + 2), answer));
    }
}

/// `loc_077d7`: the troop `t` takes equipment of kind `kind` at its place
/// when the place's spare of it (`loc_07f27`) is at least 1 (2 for kind 1
/// at the last place): the equipment it had noted for the troop talked
/// about, the kind's bit (80h >> kind) set. Whether it took it.
pub fn take_equipment(w: &mut World, t: u16, kind: u16) -> Option<bool> {
    use super::world::troop;
    let p = w.word(t + troop::LOCATION);
    super::native_moves::spare_check(w, p)?;
    let least = 1 + (kind == 1 && p == w.word(g::LAST_PLACE)) as u8;
    if w.byte(g::LOCATION_SPARE_EQUIPMENT.wrapping_add(kind)) < least {
        return Some(false);
    }
    let bits = w.byte(t + troop::EQUIPMENT);
    w.update::<super::topic_troop::TopicTroop>(|r| r.equipment_gained = bits);
    let bit = if kind & 0x1f < 8 { 0x80u8 >> (kind & 0x1f) } else { 0 };
    w.set_byte(t + troop::EQUIPMENT, bits | bit);
    Some(true)
}

/// For the check of `loc_077d7`: the troop shown (zoomed map: [1954h]).
pub fn take_equipment_check(w: &mut World, kind: u16) -> Option<()> {
    if w.byte(0x46eb) < 0x80 {
        return nm("the shown troop from the character list");
    }
    let t = super::native_troops::troop_number(w.byte(g::SHOWN_TROOP));
    take_equipment(w, t, kind).map(|_| ())
}

/// The talk opened with the person `n` here (its present bit, or for the
/// troop told about its troop), then its button: `loc_090bd`'s choice of
/// handler. The Harkonnen leader's (`loc_09584`) and the others' (5A03h)
/// are not modelled.
pub fn ask(w: &mut World, n: u16) -> Option<()> {
    let si = g::CHARACTERS + 0x10 * n;
    let here = if n == 0x0e {
        w.word(g::CHARACTER_14_TROOP) != 0 && w.word(si + 2) & 0xff == 0x80
    } else {
        let p = w.get::<super::progress::Progress>().present;
        n < 16 && p & (1 << n) != 0
    };
    if !here {
        return nm("asking one not here");
    }
    super::native_script::start_speaker_pub(w, n);
    w.set_word(0x47c4, n);
    let f = w.byte(si + 0x0f);
    match n {
        0x0e => ask_troop(w),
        0x0c | 0x0f => nm("the leader's or a troop's talk button"),
        _ if f & 0x80 != 0 => nm("the talk button of one who cannot come"),
        _ if f & 0x40 != 0 => ask_to_leave(w),
        _ => ask_to_come(w),
    }
}

/// `loc_095c1`: the troop told about asked to join: the talk's reason
/// [23h] 2 when the Harkonnens' army ([0ACh]) is 1000 up and a quarter of 64h less
/// [29h] is above [36h], else 0; then [`ask_to_come`].
fn ask_troop(w: &mut World) -> Option<()> {
    let mut ah = 0;
    if w.word(0xac) >= 0x3e8 {
        if let Some(al) = 0x64u8.checked_sub(w.byte(0x29)) {
            if al >> 2 > w.byte(0x36) {
                ah = 2;
            }
        }
    }
    w.set_byte(0x23, ah);
    ask_to_come(w)
}

/// `loc_095e2`: asked to come: allowed ([47A5h] FFh), the speaker's
/// sentence 5 (an entry may refuse), [1Bh] one up, [23h] 0; allowed, the
/// speaker [47A2h] comes: the troop told about joins (`loc_0961b`), any
/// other enters the party (bit 40h, its time 0 stamped `loc_0956d`, its
/// bit in [10h]).
fn ask_to_come(w: &mut World) -> Option<()> {
    w.set_byte(0x47a5, 0xff);
    super::native_script::speaker_sentence(w, 5)?;
    w.set_byte(0x1b, w.byte(0x1b).wrapping_add(1));
    w.set_byte(0x23, 0);
    if w.byte(0x47a5) != 0xff {
        return Some(());
    }
    let si = w.word(0x47a2);
    let cl = w.byte(si + 0x0e);
    if cl == 0x0e {
        return troop_comes(w);
    }
    w.set_byte(si + 0x0f, w.byte(si + 0x0f) | 0x40);
    stamp_record_time(w, si, 0);
    let bit = if cl & 0x1f < 16 { 1u16 << (cl & 0x1f) } else { 0 };
    w.set_word(0x10, w.word(0x10) | bit);
    // The talk's end (`loc_09849`): one in the party gets a gauge.
    take_gauge(w, cl)
}

/// `loc_09673`: the person `n` put on a gauge ([1152h], the first free;
/// nothing when it has one). Both taken by others (the first one's
/// leaving, `release_record`) is not modelled. (Its marker at 2222h on:
/// display.)
fn take_gauge(w: &mut World, n: u8) -> Option<()> {
    let (first, second) = (w.byte(g::SPEAKER_SLOTS), w.byte(g::SPEAKER_SLOTS + 1));
    if first == n || second == n {
        return Some(());
    }
    if first == 0xff {
        w.set_byte(g::SPEAKER_SLOTS, n);
    } else if second == 0xff {
        w.set_byte(g::SPEAKER_SLOTS + 1, n);
    } else {
        return nm("a gauge for a third in the party");
    }
    Some(())
}

/// `loc_09655`: the person `n` off its gauge (the second emptied, or the
/// first given the second's).
fn drop_gauge(w: &mut World, n: u8) {
    let (first, second) = (w.byte(g::SPEAKER_SLOTS), w.byte(g::SPEAKER_SLOTS + 1));
    if second == n {
        w.set_byte(g::SPEAKER_SLOTS + 1, 0xff);
    } else if first == n {
        w.set_byte(g::SPEAKER_SLOTS + 1, 0xff);
        w.set_byte(g::SPEAKER_SLOTS, second);
    }
}

/// `loc_09556`, `loc_09655`: the person of the record `si` out of the
/// party: its flag, its time 2 stamped, its bit off, off its gauge.
fn leave_party(w: &mut World, si: u16) {
    w.set_byte(si + 0x0f, w.byte(si + 0x0f) & 0xbf);
    stamp_record_time(w, si, 2);
    let n = w.byte(si + 0x0e);
    w.set_word(0x10, w.word(0x10) & 0xfffeu16.rotate_left((n & 0x0f) as u32));
    drop_gauge(w, n);
}

/// `loc_0961b`: the troop told about ([4756h]) joins (`loc_066ce`); the
/// place's people listed again (`loc_03093`; the action list,
/// `loc_02efb`, is display); troop 8E0h's motivation and [36h] 18h up;
/// the slot talked of ([476Ch]) its slot among 4758h's (7 when none).
/// (The talk's button and the panel's fade: display.)
fn troop_comes(w: &mut World) -> Option<()> {
    let si = w.word(g::CHARACTER_14_TROOP);
    troop_joins(w, si)?;
    let first = w.word(0x47aa);
    super::native_travel::set_up_place(w)?;
    w.set_word(0x47aa, first);
    if si == 0x8e0 {
        w.set_byte(si + 0x15, w.byte(si + 0x15).wrapping_add(0x18));
        w.set_byte(0x36, w.byte(0x36).wrapping_add(0x18));
    }
    let k = (0..8u16).find(|&k| w.word(g::CHARACTER_15_TROOPS + 2 * k) == si).unwrap_or(7);
    w.set_byte(0x476c, k as u8);
    Some(())
}

/// `loc_09533`: asked to leave: allowed, the speaker's sentence 6, [1Bh]
/// one up; allowed, the speaker [47A2h] leaves the party (Stilgar's
/// (kind 7) in phase 5Dh at a place with a troop held, `loc_01e01`:
/// [0F9h] 10h up, and its byte 0 2), its time 2 stamped, its bit off.
fn ask_to_leave(w: &mut World) -> Option<()> {
    w.set_byte(0x47a5, 0xff);
    super::native_script::speaker_sentence(w, 6)?;
    w.set_byte(0x1b, w.byte(0x1b).wrapping_add(1));
    if w.byte(0x47a5) != 0xff {
        return Some(());
    }
    let si = w.word(0x47a2);
    if held_troop_with(w, si)? {
        w.set_byte(0xf9, w.byte(0xf9).wrapping_add(0x10));
    }
    leave_party(w, si);
    Some(())
}

/// `loc_01e01`: in phase 5Dh, for kind 7 at a place: its byte 0 set to 2,
/// and whether a troop there is held (word 12h bit 400h).
fn held_troop_with(w: &mut World, si: u16) -> Option<bool> {
    use super::world::{place, troop};
    if w.get::<super::progress::Progress>().phase != 0x5d || w.byte(si + 0x0e) != 7 {
        return Some(false);
    }
    let bx = w.word(si + 2);
    if bx & 0xff != 0x80 {
        return Some(false);
    }
    w.set_byte(si, 2);
    let p = ((bx >> 8) as u16 * place::SIZE).wrapping_add(0xe4);
    let mut n = w.byte(p + place::FIRST_TROOP);
    let mut k = 0;
    while n != 0 {
        let t = super::native_troops::troop_number(n);
        if t + troop::SIZE > super::world::STORY_END || k > 0x100 {
            return nm("a walk past the tables");
        }
        k += 1;
        if w.word(t + troop::WORD_12) & 0x400 != 0 {
            return Some(true);
        }
        n = w.byte(t + troop::NEXT);
    }
    Some(false)
}

/// `loc_0956d`: the record `si`'s time `bx` (word 8 + it) set to now,
/// unless its other time (`bx` ^ 2) is less than 2 ago.
fn stamp_record_time(w: &mut World, si: u16, bx: u16) {
    let other = w.word(si + 8 + (bx ^ 2));
    if w.time().wrapping_sub(other) >= 2 {
        w.set_word(si + 8 + bx, w.time());
    }
}

/// A click on the person `n` here (`loc_09215`, its record's handler,
/// the stubs at 92F2h): the leader (0Ch) and the troops (0Fh) not
/// modelled; the troop told about described first (`loc_031f6`); then
/// `loc_093aa`: the talker, the speaker started (`loc_093df`),
/// and the talk (`loc_09472`). (The portrait, the lips, the screen and
/// the number part's [47E1h]: display.)
pub fn talk(w: &mut World, n: u16) -> Option<()> {
    if n >= 0x10 || w.get::<super::progress::Progress>().present & (1 << n) == 0 && n < 0x0c {
        return nm("talking to one not here");
    }
    match n {
        0x0c | 0x0f => return nm("the leader's or a troop's talk"),
        0x0d | 0x0e if w.word(g::CHARACTERS + 0x10 * n + 2) & 0xff != 0x80 => return nm("talking to one not here"),
        0x0e => super::native_script::describe_troop(w, w.word(g::CHARACTER_14_TROOP))?,
        _ => {}
    }
    w.set_word(0x47c4, n);
    super::native_script::start_speaker_pub(w, n);
    super::native_script::talk_on(w).map(|_| ())
}

/// The policy's talks: at a place, each of its rooms holding someone
/// (below 0Ch, out of the party) walked to in turn (`room`), there each
/// person present clicked, then its text clicked on while it says more
/// (8 lines at most).
pub fn talk_to_all(w: &mut World) -> Option<()> {
    use super::player::PlayerAt;
    let pl = w.get::<PlayerAt>();
    if pl.y & 0xff != 0x80 {
        return talk_here(w);
    }
    let mut rooms: Vec<u8> = Vec::new();
    for n in 0..0x0cu16 {
        let si = g::CHARACTERS + 0x10 * n;
        let (x, y) = (w.word(si), w.word(si + 2));
        if y == pl.y && x >> 8 == pl.x >> 8 && w.byte(si + 0x0f) & 0x40 == 0 && !rooms.contains(&(x as u8)) {
            rooms.push(x as u8);
        }
    }
    talk_here(w)?;
    for r in rooms {
        if r as u16 == w.get::<PlayerAt>().x & 0xff {
            continue;
        }
        if busy(w) {
            break;
        }
        super::native_travel::move_room(w, r)?;
        if w.get::<PlayerAt>().x & 0xff != r as u16 || w.byte(g::GAME_ENDING) != 0 {
            break;
        }
        talk_here(w)?;
    }
    Some(())
}

/// The policy's talks in the room the player is in: each person present
/// talked to, then asked along while a gauge is free.
fn talk_here(w: &mut World) -> Option<()> {
    for n in 0..0x0cu16 {
        if w.get::<super::progress::Progress>().present & (1 << n) == 0 {
            continue;
        }
        talk(w, n)?;
        for _ in 0..8 {
            if !talk_next(w)? {
                break;
            }
        }
        // (see below for the troops)
        // Asked along while a gauge is free (one who can come: no bit
        // 80h, not in the party yet).
        let si = g::CHARACTERS + 0x10 * n;
        let f = w.byte(si + 0x0f);
        let free = w.byte(g::SPEAKER_SLOTS) == 0xff || w.byte(g::SPEAKER_SLOTS + 1) == 0xff;
        if free && f & 0xc0 == 0 {
            ask(w, n)?;
        }
    }
    // Your troops here (character 0Fh's slots), each talked to.
    let si = g::CHARACTERS + 0xf0;
    let pl = w.get::<super::player::PlayerAt>();
    if w.word(si) == pl.x && w.word(si + 2) == pl.y {
        for k in 0..(w.byte(g::CHARACTER_15_TROOP_COUNT) & 0x0f).min(8) {
            talk_troop(w, k)?;
            for _ in 0..8 {
                if !talk_next(w)? {
                    break;
                }
            }
        }
    }
    Some(())
}

/// `loc_0937e` / `loc_09381`: a click on your troop in slot `k` here
/// (character 0Fh's slots at 4758h; slot 8 is troop 8E0h's, [476Bh]):
/// the slot talked of ([476Ch]), the troop's phase 64h (`loc_01ebe`:
/// with bit 800h of word 12h in phases 60h..63h), the troop described
/// (`loc_031f6`), then `loc_093aa` as character 0Fh.
pub fn talk_troop(w: &mut World, k: u8) -> Option<()> {
    let si = g::CHARACTERS + 0xf0;
    let pl = w.get::<super::player::PlayerAt>();
    if w.word(si) != pl.x || w.word(si + 2) != pl.y {
        return nm("talking to a troop not here");
    }
    let mut k = if k >= 9 { 0 } else { k };
    if k == 8 {
        k = w.byte(g::CHARACTER_15_SPECIAL_SLOT).wrapping_sub(1);
        if k & 0x80 != 0 {
            k = 0;
        }
    }
    w.set_byte(0x476c, k);
    let t = w.word(g::CHARACTER_15_TROOPS + 2 * k as u16);
    if t < super::world::troop::FIRST || t + super::world::troop::SIZE > super::world::STORY_END {
        return nm("an empty troop slot");
    }
    if w.word(t + 0x12) & 0x800 != 0 && w.byte(g::GAME_PHASE).wrapping_sub(0x60) < 4 {
        super::native_script::set_game_phase(w, 0x64)?;
    }
    super::native_script::describe_troop(w, t)?;
    w.set_word(0x47c4, 0x0f);
    super::native_script::start_speaker_pub(w, 0x0f);
    super::native_script::talk_on(w).map(|_| ())
}

/// A click on the talk's text: the talk goes on from the entry pending
/// (`loc_09472`). Whether a line was said.
pub fn talk_next(w: &mut World) -> Option<bool> {
    let n = w.word(0x47c4);
    if n >= 0x10 {
        return nm("no talk going on");
    }
    super::native_script::talk_on(w)
}

/// The phases the game reaches through `set_game_phase` (121Fh, its
/// handler run); the others it reaches one up, by a talk's action 0Bh.
const SET_PHASES: [u8; 7] = [0x10, 0x30, 0x3c, 0x4c, 0x50, 0x60, 0x64];

/// The story moved on to phase `target`, artificially (not by playing):
/// each phase in turn as the game reaches it, a phase of [`SET_PHASES`]
/// through `set_game_phase` (its handler: its discoveries, its sequence,
/// its people moved), any other as action 0Bh does (`loc_0a219`: one up,
/// [0FFh] 0, the phase change's step, phase 1's start). What the talks
/// would have done on the way (their other actions, the flags their
/// conditions read, the troops joined) does not follow.
pub fn unlock_phase(w: &mut World, target: u8) -> Option<()> {
    while w.byte(g::GAME_PHASE) < target {
        let p = w.byte(g::GAME_PHASE) + 1;
        if SET_PHASES.contains(&p) {
            super::native_script::set_game_phase(w, p)?;
        } else {
            w.set_byte(g::GAME_PHASE, p);
            w.set_byte(0xff, 0);
            super::native_script::on_phase_change(w)?;
            if p == 1 {
                w.set_byte(0x100b, 1);
            }
        }
        // A sequence a handler started plays as the main loop would.
        super::native_seq::play_sequence(w)?;
    }
    Some(())
}

/// The player's hand taken: a sequence playing ([4774h]) or the game's
/// end due ([46D9h]).
fn busy(w: &World) -> bool {
    w.byte(0x4774) != 0 || w.byte(g::GAME_ENDING) != 0
}
