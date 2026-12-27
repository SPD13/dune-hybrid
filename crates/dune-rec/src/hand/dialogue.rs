//! Dialogue state: the talking character's mode bytes (47C2h, 47C4h,
//! 47DCh...), the phrase pointers, and small steps of the conversation.

use super::characters::character_id as who;
use super::characters::{CharacterAt, character_flag};
use super::game::location_flag;
use super::screen;
use super::draw;
use super::video;
use super::tasks;
use super::sprites;
use super::panels;
use super::mouse;
use super::gfx;
use super::frame;
use super::files;
use super::text;
use super::resources;
use super::story;
use super::sound;
use super::math;
use super::cursor;
use super::entry;
use super::globals as g;
use super::pure;
use super::{B, Ctx, W, characters, entered, game, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CF, CX, DI, DS, DX, ES, SI, SP, SS, ZF},
    rec::Bail,
};

mod code {
    pub const DIALOGUE_STEP: u16 = 0x9f9e;
}

/// `loc_096b5`: a dialogue step ([`code::DIALOGUE_STEP`]) on the phrase
/// at [AB84h], with the mode 80h and character 10h for the while (both kept).
pub fn say_phase_change_phrase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x96b5)?;
    let mut c = Ctx::new(m);
    c.run(start, 6)?;
    let (talker, mode) = (c.conversation().talker, c.conversation().mode_word());
    c.push(talker);
    c.push(mode);
    c.update_conversation(|t| t.talker = 0x10);
    c.update_conversation(|t| t.mode = 0x80);
    let phrase = c.word(g::PHASE_CHANGE_PHRASE);
    c.set_reg(SI, phrase);
    c.call(code::DIALOGUE_STEP, 0x96cf)?;
    c.run(0x96cf, 3)?;
    let mode = c.pop();
    c.update_conversation(|t| t.set_mode_word(mode));
    let talker = c.pop();
    c.update_conversation(|t| t.talker = talker);
    c.ret()
}

/// `loc_096d8`: the character AX talks: `say_sentence` 10h while [`g::TALKING`] is one up;
/// then [`g::TEXT_BOX_FLAGS`] and [`g::TALKING`] cleared.
pub fn talk_as(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x96d8)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let talker = c.reg(AX);
    c.update_conversation(|t| t.talker = talker);
    let talking = c.sentence().talking.wrapping_add(1);
    c.update_sentence(|t| t.talking = talking);
    c.set_reg(AX, 0x10);
    c.call(entry::SAY_SENTENCE, 0x96e5)?;
    c.run(0x96e5, 3)?;
    c.set_word(g::TEXT_BOX_FLAGS, 0);
    c.update_sentence(|t| t.talking = 0);
    c.ret()
}

/// [`talk_as`] called: the character AX talks.
pub(super) fn speak_as(c: &mut Ctx, character: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(AX, character);
    c.call(entry::TALK_AS, ret)
}

/// `loc_0970b`: the phrase AX (words from [`PHRASES`]) set up
/// (`speaker_text_setup`), then [`code::DIALOGUE_STEP`] with the mode 20h
/// for the while.
pub fn say_phrase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x970b)?;
    let mut c = Ctx::new(m);
    c.run(start, 4)?;
    let phrase = c.word(PHRASES.wrapping_add(c.reg(AX) << 1));
    c.set_reg(SI, phrase);
    say_with_mode_20(&mut c)
}

/// From 9716h (the end of `say_phrase` and `say_sentence`): SI's text set
/// up (`speaker_text_setup`), then a dialogue step with the mode 20h for
/// the while.
fn say_with_mode_20(c: &mut Ctx) -> Result<(), Bail> {
    c.call(entry::SPEAKER_TEXT_SETUP, 0x9716)?;
    c.run(0x9716, 4)?;
    let mode = c.conversation().mode_word();
    c.push(mode);
    c.update_conversation(|t| t.mode = 0x20);
    c.call(code::DIALOGUE_STEP, 0x9f97)?;
    c.run(0x9f97, 2)?;
    let mode = c.pop();
    c.update_conversation(|t| t.set_mode_word(mode));
    c.ret()
}

/// The phrases: words at -558Ah (AA76h), by number.
const PHRASES: u16 = 0xaa76;

/// `loc_098f5`: the text box, the head and the picture stop taking clicks:
/// [`g::PICTURE_FLAGS`], [`g::HEAD_BOX_FLAGS`], [`g::TEXT_BOX_FLAGS`]
/// cleared (AX 0).
pub fn clear_text_state(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x98f5)?;
    let mut c = Ctx::new(m);
    c.run(start, 5)?;
    c.set_reg(AX, 0);
    for at in [g::PICTURE_FLAGS, g::HEAD_BOX_FLAGS, g::TEXT_BOX_FLAGS] {
        c.set_word(at, 0);
    }
    c.ret()
}

/// `loc_09945`: the frame task `loc_099be` every 10h ticks.
pub fn add_two_heads_text_task(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9945)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    tasks::add_task(&mut c, entry::TWO_HEADS_TEXT_STEP, 0x10, 0x994e)?;
    c.run(0x994e, 1)?;
    c.ret()
}

/// `loc_09985`: `two_heads_text_step` until the low 3 bits of [47CEh]
/// are 0.
pub fn finish_two_heads_text(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9985)?;
    let mut c = Ctx::new(m);
    loop {
        let done = c.dialogue_text().left & 7 == 0;
        c.run(0x9985, 3)?;
        if done {
            return c.ret();
        }
        c.call(entry::TWO_HEADS_TEXT_STEP, 0x9985)?;
    }
}

/// `loc_09ef1`: `loc_09efd` with [`g::TALKING`] = AL for the while.
pub fn start_text_voice_talking(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9ef1)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let al = c.reg8(r8::AL);
    c.update_sentence(|t| t.talking = al);
    c.call(entry::START_TEXT_VOICE, 0x9ef7)?;
    c.run(0x9ef7, 2)?;
    c.update_sentence(|t| t.talking = 0);
    c.ret()
}

/// [`start_text_voice_talking`] called: the text voice with the talking character AL.
pub(super) fn talk_text_voice(c: &mut Ctx, talking: u8, ret: u16) -> Result<(), Bail> {
    c.set_reg8(r8::AL, talking);
    c.call(entry::START_TEXT_VOICE_TALKING, ret)
}

/// `loc_09f1c`: the lip sync set up (`setup_lip_sync_data_from_current`),
/// bit 10h of [47D1h], a random sentence (`random_sentence`), then its
/// strings skipped (`skip_strings` with AH 0), SI noted at [47C6h].
pub fn start_random_sentence(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9f1c)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_CURRENT, 0x9f1f)?;
    c.run(0x9f1f, 2)?;
    let b = c.dialogue_text().flags;
    c.update_dialogue_text(|t| t.flags = b | 0x10);
    c.call(entry::RANDOM_SENTENCE, 0x9f27)?;
    c.run(0x9f27, 2)?;
    c.set_reg8(r8::AH, 0);
    c.call(entry::SKIP_STRINGS, 0x9f2c)?;
    c.run(0x9f2c, 2)?;
    let at = c.reg(SI);
    c.update_dialogue_text(|t| t.next = at);
    c.ret()
}

/// `loc_09f82`: the text colour F0h and the tall font.
pub fn tall_font_colour_f0(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9f82)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_word(super::globals::TEXT_COLOUR, 0xf0);
    super::video::font_select_tall_font(c.m, 0xd068)
}

/// `loc_09556`: the record SI loses bit 40h of byte 0Fh, its time 2
/// stamped (`stamp_record_time` with BX 2), and its bit (number in byte
/// 0Eh) cleared in [10h] (AX the mask, CL the number).
pub fn release_record(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9556)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let record = c.reg(SI);
    let f = CharacterAt(record).flags(&mut c);
    CharacterAt(record).set_flags(&mut c, f & !character_flag::IN_PARTY);
    c.set_reg(BX, 2);
    c.call(entry::STAMP_RECORD_TIME, 0x9560)?;
    c.run(0x9560, 5)?;
    let record = c.reg(SI);
    let bit = CharacterAt(record).number(&mut c);
    c.set_reg8(r8::CL, bit);
    // `rol ax,cl` of FFFEh (the 8086 rotates by the count mod 16).
    let mask = 0xfffeu16.rotate_left((bit & 0x1f) as u32 % 16);
    c.set_reg(AX, mask);
    let v = c.progress().party & mask;
    c.update_progress(|t| t.party = v);
    c.ret()
}

/// `loc_0956d`: the record SI's time BX (word 8 + BX, written in DS) set
/// to the game time, unless its other time (BX xor 2, read in SS) is less
/// than 2 ago. AX how long ago, or now; BP the other's index.
pub fn stamp_record_time(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x956d)?;
    let mut c = Ctx::new(m);
    let (record, which) = (c.reg(SI), c.reg(BX));
    let other = which ^ 2;
    let now = game::game_time(&mut c);
    let then = c.word_in(SS, other.wrapping_add(record).wrapping_add(8));
    let ago = now.wrapping_sub(then);
    c.run(start, if ago < 2 { 7 } else { 9 })?;
    c.set_reg(BP, other);
    c.set_reg(AX, ago);
    if ago >= 2 {
        c.set_reg(AX, now);
        match characters::index(record) {
            Some(i) if which == 0 => c.update_character(i, |t| t.joined_at = now),
            Some(i) if which == 2 => c.update_character(i, |t| t.left_at = now),
            _ => c.set_word(which.wrapping_add(record).wrapping_add(8), now),
        }
    }
    c.ret()
}

/// The dialogue table: 4-byte entries from AA78h (SS), byte 2 its kinds.
const DIALOGUES: u16 = 0xaa78;

/// From B150: DI = the last of `left` (CX) entries of the code-segment
/// word list at `at` (SI; from SI + DX, then every 2; an entry's low 11 bits index
/// [`DIALOGUES`], 0 ends) whose kind bits BL are 0 or BH; ZF from
/// `or di, di`. Reads only: the registers it leaves and its cost.
fn scan_dialogues(c: &mut Ctx, mut at: u16, mut step: u16, mut left: u16) -> Scan {
    let [mask, kind] = c.reg(BX).to_le_bytes();
    let mut s = Scan { found: 0, at, step, left, bp: c.reg(BP), al: None, cost: 1 };
    loop {
        at = at.wrapping_add(step);
        step |= 2;
        let number = c.code_word(at) & 0x7ff;
        s.cost += 5;
        s.bp = number;
        if number == 0 {
            break;
        }
        let entry = (number << 2).wrapping_add(DIALOGUES);
        let kinds = c.byte_in(SS, entry.wrapping_add(2)) & mask;
        s.bp = entry;
        s.al = Some(kinds);
        s.cost += if kinds == 0 { 6 } else { 8 };
        if kinds == 0 || kinds == kind {
            s.found = at;
            left = left.wrapping_sub(1);
            s.cost += 2;
            if left == 0 {
                break;
            }
        }
    }
    s.at = at;
    s.step = step;
    s.left = left;
    s.cost += 2;
    s
}

/// What [`scan_dialogues`] leaves: DI, SI, DX, CX, BP, AL (when an entry
/// was looked at) and its instruction count.
struct Scan {
    found: u16,
    at: u16,
    step: u16,
    left: u16,
    bp: u16,
    al: Option<u8>,
    cost: u32,
}

/// The registers of a [`Scan`] set, and its exit's flags.
fn scan_done(c: &mut Ctx, s: &Scan) -> Result<(), Bail> {
    c.set_reg(DI, s.found);
    c.set_reg(SI, s.at);
    c.set_reg(DX, s.step);
    c.set_reg(CX, s.left);
    c.set_reg(BP, s.bp);
    if let Some(al) = s.al {
        c.set_reg8(r8::AL, al);
    }
    c.or(W, s.found, s.found); // the exit's flags
    c.ret()
}

/// `loc_0b150`: see [`scan_dialogues`].
pub fn scan_dialogues_from(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb150)?;
    let mut c = Ctx::new(m);
    let [at, step, left] = [SI, DX, CX].map(|r| c.reg(r));
    let scan = scan_dialogues(&mut c, at, step, left);
    c.run(start, scan.cost)?;
    scan_done(&mut c, &scan)
}

/// [`scan_dialogues_from`] called: whether a dialogue entry was found (DI = it).
pub(super) fn dialogue_found(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    Ok(!c.call_zf(0xb150, ret)?)
}

/// `loc_0b147`: [`scan_dialogues`] of the list at A8h (from AAh), for
/// the first match.
pub fn scan_dialogues_a8(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb147)?;
    let mut c = Ctx::new(m);
    let scan = scan_dialogues(&mut c, 0xa8, 2, 1);
    c.run(start, 3 + scan.cost)?;
    scan_done(&mut c, &scan)
}

/// `loc_0af00`: the dialogue buttons 4, 8 and 0Ch (the UI elements at
/// 2034h + them) off (bit 4000h) when there is no dialogue of that kind
/// (`scan_dialogues_a8` with BH the kind, BL 1Ch), else on. CX the last
/// kind.
pub fn mark_dialogue_buttons(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xaf00)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.set_reg8(r8::BH, 4);
    c.set_reg8(r8::BL, 0x1c);
    c.call(entry::SCAN_DIALOGUES_A8, 0xaf07)?;
    loop {
        let none = c.flag(ZF);
        let kind = c.reg8(r8::BH);
        let again = kind.wrapping_add(4) <= 0x0c;
        c.run(0xaf07, 11 + !none as u32 + if again { 2 } else { 1 })?;
        let off = if none { 0x4000 } else { 0 };
        c.set_reg(AX, off);
        c.set_reg(CX, kind as u16);
        let button = 0x2034 + kind as u16;
        c.set_reg(SI, button);
        let w = c.word(button) & !0x4000 | off;
        c.set_word(button, w);
        c.set_reg8(r8::BH, kind.wrapping_add(4));
        if !again {
            return c.ret();
        }
        c.set_reg8(r8::BL, 0x1c);
        c.call(entry::SCAN_DIALOGUES_A8, 0xaf07)?;
    }
}

/// `loc_0b126`: phrase AX (`get_phrase_or_command_string_si`) appended at
/// `append_at` (`expand_phrase`; with `format_interpolated_string` and
/// a space after unless it starts with one). SI kept.
pub fn append_phrase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xb126)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    c.save(&[SI]);
    let phrase = c.reg(AX);
    text::string_ptr(&mut c, phrase, 0xb12c)?;
    c.run(0xb12c, 3)?;
    let at = c.conversation().append_at;
    c.set_reg(DI, at);
    c.save(&[DI]);
    c.call(entry::EXPAND_PHRASE, 0xb134)?;
    let spaced = c.byte(c.reg(SI)) == 0x20;
    c.run(0xb134, if spaced { 3 } else { 4 })?;
    c.restore(&[DI]);
    if !spaced {
        c.call(entry::FORMAT_INTERPOLATED_STRING, 0xb13d)?;
        c.run(0xb13d, 3)?;
        let di = c.reg(DI).wrapping_sub(1);
        c.set_reg(DI, di);
        c.set_reg8(r8::AL, 0x20);
        c.stos(B);
    }
    c.run(0xb141, 3)?;
    let end = c.reg(DI);
    c.update_conversation(|t| t.append_at = end);
    c.restore(&[SI]);
    c.ret()
}


/// `loc_09702`: the sentence AX·8 + 4 (AX that) of [`PHRASES`], said as
/// in `say_phrase`.
pub fn say_sentence(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9702)?;
    let mut c = Ctx::new(m);
    c.run(start, 8)?;
    let sentence = c.reg(AX) << 3 | 4;
    c.set_reg(AX, sentence);
    let phrase = c.word(PHRASES.wrapping_add(sentence << 1));
    c.set_reg(SI, phrase);
    say_with_mode_20(&mut c)
}

/// `loc_0994f`: BP = the sentence offset for [47D0h]: 0 gives a random
/// one of 6 (`loc_0e3b7`) + [0F0h], else ([47D0h] - 1)·2 (AX too).
pub fn sentence_offset(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x994f)?;
    let mut c = Ctx::new(m);
    let k = c.dialogue_text().sentence_kind;
    if k == 0 {
        c.run(start, 5)?;
        c.set_reg8(r8::AL, 0);
        math::random_masked(&mut c, 6, 0x995c)?;
        c.run(0x995c, 3)?;
        let bp = c.reg(AX).wrapping_add(c.situation().sentence_bank);
        c.set_reg(BP, bp);
        return c.ret();
    }
    c.run(start, 8)?;
    let offset = (k - 1) as u16 * 2;
    c.set_reg(AX, offset);
    c.set_reg(BP, offset);
    c.ret()
}

/// `loc_0996c`: with the sentence kind ([47D0h]) set, SI past 20h zero-ended strings
/// at ES:SI (DS = ES for the while, then SS; AL, CX 0).
pub fn skip_32_strings(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x996c)?;
    let mut c = Ctx::new(m);
    if c.dialogue_text().sentence_kind == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    let step = c.string_step(B);
    let mut at = c.reg(SI);
    // `lodsb; or al,al; jne` per byte, `loop` per string.
    let mut cost = 8;
    for _ in 0..0x20 {
        loop {
            let b = c.byte_in(ES, at);
            at = at.wrapping_add(step);
            cost += 3;
            if b == 0 {
                break;
            }
        }
        cost += 1;
    }
    c.run(start, cost)?;
    let es = c.sreg(ES);
    c.push(es);
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.set_reg(SI, at);
    c.set_reg8(r8::AL, 0);
    c.set_reg(CX, 0);
    let ss = c.sreg(SS);
    c.push(ss);
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.ret()
}

/// [`skip_32_strings`] called: SI past 20h zero-ended strings (SI).
pub(super) fn past_32_strings(c: &mut Ctx, ret: u16) -> Result<u16, Bail> {
    c.call(entry::SKIP_32_STRINGS, ret)?;
    Ok(c.reg(SI))
}

/// `loc_09a60`: SI past AX zero-ended strings at ES:SI (`repne scasb`
/// each; none for AL 0), [47CEh] = 8. BX 0, AL 0. Callers read the flags
/// (its last `or` or `dec`).
pub fn skip_strings(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9a60)?;
    let mut c = Ctx::new(m);
    let count = c.reg(AX);
    if count & 0xff == 0 {
        c.run(start, 4)?;
        c.update_dialogue_text(|t| t.left = 8);
        return c.ret();
    }
    c.run(start, 7)?;
    c.set_reg(BX, count);
    c.set_reg(AX, count & 0xff00);
    c.set_reg(CX, 0xffff);
    let at = c.reg(SI);
    c.set_reg(DI, at);
    for left in (1..=count).rev() {
        // The emulator counts each of its iterations itself.
        c.m.cpu.string_op(&mut c.m.hw, 0xae, None, 0xf2);
        c.run(0x9a6f, if left == 1 { 5 } else { 3 })?;
        c.set_reg(BX, left - 1);
    }
    let end = c.reg(DI);
    c.set_reg(SI, end);
    c.update_dialogue_text(|t| t.left = 8);
    c.ret()
}

/// `loc_0908c`: when [0D83Ah] (AX) is past [4782h] and [479Eh] is 223Ch,
/// the driver's blit (far [38CDh]) of [`g::TEXT_SHEET`] at x 140h to the back
/// buffer ([0DBDAh]), 92h - [4793h] rows (CH FFh, BP D834h).
pub fn blit_dialogue_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x908c)?;
    let mut c = Ctx::new(m);
    let at = c.word(g::DIRTY_RECT_BOTTOM);
    let cost = if at <= c.phrase().sheet_top {
        4
    } else if c.text_box().shown != 0x223c {
        6
    } else {
        14
    };
    c.run(start, cost)?;
    c.set_reg(AX, at);
    if cost != 14 {
        return c.ret();
    }
    let rows = c.text_box().pen[1];
    c.set_reg(BX, 0x92u16.wrapping_sub(rows));
    c.set_reg(DX, 0);
    c.set_reg(CX, 0xff00 | rows & 0xff);
    c.set_reg(DI, 0x140);
    let sheet = c.word(g::TEXT_SHEET);
    c.set_reg(SI, sheet);
    let back = c.screen_buffers().active;
    c.set_sreg(ES, back);
    c.set_reg(BP, 0xd834);
    c.interp(0x90b8, 0x90bc)?;
    c.run(0x90bc, 1)?;
    c.ret()
}

/// `loc_08df0`: with bit 0 of the text box's style, it is cleared when one of the
/// [`LINES`] (count first, then 6-byte entries) has a first word and a
/// second of 1Eh or more. SI kept; CX the entries left, AX the last first
/// word.
pub fn check_dialogue_entries(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8df0)?;
    let mut c = Ctx::new(m);
    let flags = c.text_box().style;
    if flags & 1 == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    let step = c.string_step(W);
    let count = c.word(LINES);
    if count == 0 {
        // `loop` from 0 would go 65536 times: left to the interpreter.
        return Err(Bail);
    }
    let mut at = LINES.wrapping_add(step);
    let mut cost = 6;
    let (mut found, mut left, mut first) = (false, 0, 0);
    for k in 0..count {
        first = c.word(at);
        at = at.wrapping_add(step);
        cost += 3;
        if first != 0 {
            cost += 2;
            if c.word(at) >= 0x1e {
                cost += 3;
                found = true;
                left = count - k;
                break;
            }
        }
        at = at.wrapping_add(4);
        cost += 2;
    }
    c.run(start, cost + if found { 0 } else { 2 })?;
    c.save(&[SI]);
    if found {
        c.update_text_box(|t| t.style = flags & !1);
    }
    c.set_reg(AX, first);
    c.set_reg(CX, left);
    c.restore(&[SI]);
    c.ret()
}

/// `loc_093df`: the speaker AL (CL) starts talking: [47BEh] = AX with
/// AL·8; its bit in [0Eh] and [14h]; its record (FD8h + 10h·AL) at
/// the speaker and SI for `speaker_list_item`; [47BAh], [47B6h], [19h]
/// 0, the mode 80h.
pub fn start_speaker(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x93df)?;
    let mut c = Ctx::new(m);
    c.run(start, 16)?;
    let ax = c.reg(AX);
    let speaker = ax as u8;
    c.set_reg8(r8::CL, speaker);
    c.update_conversation(|t| t.group = ax & 0xff00 | (speaker << 3) as u16);
    // `shl ax,cl` of 1 (the count mod 32).
    let shift = speaker & 0x1f;
    let bit = if shift < 16 { 1u16 << shift } else { 0 };
    for at in [g::MET, g::TALKED_HERE] {
        let v = c.word(at) | bit;
        c.set_word(at, v);
    }
    let record = 0x10 * speaker as u16 + g::CHARACTERS;
    c.set_reg(AX, record);
    c.update_conversation(|t| t.speaker = record);
    c.set_reg(SI, record);
    c.update_conversation(|t| t.pending = 0);
    c.call(entry::SPEAKER_LIST_ITEM, 0x940c)?;
    c.run(0x940c, 4)?;
    c.update_conversation(|t| t.phrase_resume[0] = 0);
    c.update_conversation(|t| t.mode = 0x80);
    c.update_progress(|t| t.speaker_said_line = 0);
    c.ret()
}

/// [`start_speaker`] called: the speaker AL (CL) starts talking.
pub(super) fn start_speaking(c: &mut Ctx, speaker: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(AX, speaker);
    c.call(entry::START_SPEAKER, ret)
}


/// `loc_096f1`: the character AX talks; for sentence 0Eh first the troop [4756h]
/// described (`loc_031f6`); then [`say_sentence`].
pub fn say_numbered(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x96f1)?;
    let mut c = Ctx::new(m);
    let ax = c.reg(AX);
    let described = ax & 0xff == 0x0e;
    c.run(start, if described { 5 } else { 3 })?;
    c.update_conversation(|t| t.talker = ax);
    if described {
        let troop = c.word(g::CHARACTER_14_TROOP);
        story::tell_about_troop(&mut c, troop, 0x96ff)?;
        c.run(0x96ff, 1)?;
        c.set_reg(AX, 0x0e);
    }
    say_sentence(c.m, 0x9702)
}

/// `loc_09d6a`: the phrase list at SI run up to its 0 (ES the back
/// buffer, SS:[0DBD8h]): each entry (1 takes the next byte as AL, AH 1)
/// is the word AX - 2 of the table at SS:[47CCh], whose text goes to
/// `draw_dialogue_sprites` (SI kept, BP and AX the index). Callers read
/// the flags: `or al,al` on the 0.
pub fn say_phrase_list(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9d6a)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let back = c.word_in(SS, 0xdbd8);
    c.set_sreg(ES, back);
    loop {
        let entry = c.byte(c.reg(SI));
        if entry == 0 {
            c.run(0x9d6f, 5)?;
            c.lods(B, DS);
            c.set_reg(AX, 0);
            return c.ret();
        }
        c.run(0x9d6f, if entry == 1 { 15 } else { 13 })?;
        c.lods(B, DS);
        c.set_reg(AX, entry as u16);
        if entry == 1 {
            c.set_reg8(r8::AH, 1);
            c.lods(B, DS);
        }
        c.save(&[SI]);
        let index = c.reg(AX).wrapping_sub(2) << 1;
        c.set_reg(AX, index);
        c.set_reg(BP, index);
        let table = c.word_in(SS, 0x47cc);
        let text = table.wrapping_add(c.word(index.wrapping_add(table)));
        c.set_reg(SI, text);
        c.call(entry::DRAW_DIALOGUE_SPRITES, 0x9d90)?;
        c.run(0x9d90, 2)?;
        c.restore(&[SI]);
    }
}

/// `loc_09046`: in the picture [`g::TEXT_SHEET`] ([4793h] × [2240h] bytes; ES = DS)
/// each 0 next to a 0Fh (left, right, above, below; 140h a row) becomes
/// F0h (08h with [0EAh] above 0). The 0Fh found by `repne scasb`, whose
/// flags are returned at the end. Bails at entry for an empty picture.
pub fn outline_picture(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9046)?;
    let mut c = Ctx::new(m);
    let (rows, width) = (c.text_box().pen[1], c.word(g::PICTURE_BOX_WIDTH));
    let size = rows as u32 * width as u32;
    if size as u16 == 0 {
        return Err(Bail);
    }
    let thin = c.situation().event_kind as i8 > 0;
    c.run(start, 11 + thin as u32)?;
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(DX, (size >> 16) as u16);
    c.set_reg(CX, size as u16);
    let picture = c.word(g::TEXT_SHEET);
    c.set_reg(DI, picture);
    let colour: u8 = if thin { 8 } else { 0xf0 };
    c.set_reg(AX, (colour as u16) << 8 | 0x0f);
    c.set_reg(BX, 0);
    loop {
        // The next 0Fh (the emulator counts its iterations itself).
        c.m.cpu.string_op(&mut c.m.hw, 0xae, None, 0xf2);
        if !c.flag(ZF) {
            c.run(0x9065, 2)?;
            return c.ret();
        }
        let at = c.reg(DI);
        let around = [at.wrapping_sub(2), at, at.wrapping_sub(0x141), at.wrapping_add(0x13f)];
        let zero = around.map(|p| c.byte_in(ES, p) == 0);
        let cost = 1 + (0..3).map(|i| 2 + zero[i] as u32).sum::<u32>() + 3 + if zero[3] { 2 } else { 0 };
        c.run(0x9065, cost)?;
        for (p, z) in around.into_iter().zip(zero) {
            if z {
                c.m.cpu.write8(&mut c.m.hw, ES, p, colour);
            }
        }
    }
}

/// `loc_09bac`: the lip sync set up (`setup_lip_sync_data_from_current`;
/// SI kept), then [`dialogue_frame_rect`].
pub fn redraw_dialogue_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9bac)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.save(&[SI]);
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_CURRENT, 0x9bb0)?;
    c.run(0x9bb0, 1)?;
    c.restore(&[SI]);
    super::map::dialogue_frame_rect(c.m, 0x9bb1)
}

/// `loc_09f40`: for the character [`g::TALKER`] (number 2 with [`g::ENDGAME_STAGE`] 4
/// first `sum_three_records`; AX, SI kept): its record (FD8h + 10h·it)
/// at the speaker (AX); with the map not up ([`g::MAP_MODE`] 0) the front
/// buffer active and the text box at (28h, 10h), 10h × 10h; then
/// [`tall_font_colour_f0`]. CL 10h.
pub fn speaker_text_setup(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9f40)?;
    let mut c = Ctx::new(m);
    let talker = c.conversation().talker;
    let k = c.economy().endgame_stage;
    let sums = talker == who::THUFIR_HAWAT && k == 4;
    c.run(start, if talker != who::THUFIR_HAWAT { 3 } else if !sums { 5 } else { 8 })?;
    c.set_reg(AX, talker);
    if sums {
        c.save(&[AX, SI]);
        c.call(entry::SUM_THREE_RECORDS, 0x9f54)?;
        c.run(0x9f54, 2)?;
        c.restore(&[AX, SI]);
    }
    let map_up = c.map_view().mode != 0;
    c.run(0x9f56, if map_up { 6 } else { 7 })?;
    c.set_reg8(r8::CL, 0x10);
    let record = (c.reg(AX) & 0xff) * 0x10 + g::CHARACTERS;
    c.set_reg(AX, record);
    c.update_conversation(|t| t.speaker = record);
    if !map_up {
        c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x9f6a)?;
        c.run(0x9f6a, 4)?;
        c.update_text_box(|t| t.margins[0] = 0x28);
        c.update_text_box(|t| t.margins[1] = 0x10);
        c.update_text_box(|t| t.margins[2] = 0x10);
        c.update_text_box(|t| t.margins[3] = 0x10);
    }
    tall_font_colour_f0(c.m, 0x9f82)
}


/// `loc_09908`: the dialogue text: SI = [47CAh] + the entry at
/// `sentence_offset`'s BP of the table at ES = [0DBB2h], past
/// the sentence kind ([47D0h])'s strings (`skip_32_strings`); [47D1h] C0h, [47CEh]
/// [478Ch]·4 (AX). [47C8h] = SI, swapped into [47C6h]: when that was
/// empty (SI 0), with the map not up ([0EAh] at most 0), `loc_0127c` for
/// [`g::TALKER`] (AX), and unless CF the frame task `two_heads_text_step`
/// (BP 10h). Callers read the flags of its exits.
pub fn start_dialogue_text(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9908)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let table = c.dialogue_text().sentences;
    c.set_reg(SI, table);
    let texts = c.word(g::SPRITE_SHEET + 2);
    c.set_sreg(ES, texts);
    c.call(entry::SENTENCE_OFFSET, 0x9913)?;
    c.run(0x9913, 8)?;
    c.update_dialogue_text(|t| t.flags = 0xc0);
    let n = (c.text_box().words as u16) << 2;
    c.set_reg(AX, n);
    c.update_dialogue_text(|t| t.left = n);
    let (si, bp) = (c.reg(SI), c.reg(BP));
    let text = si.wrapping_add(c.word_in(ES, bp.wrapping_add(si)));
    c.set_reg(SI, text);
    let text = past_32_strings(&mut c, 0x992a)?;
    let previous = c.dialogue_text().next;
    if previous != 0 {
        c.run(0x992a, 5)?;
        c.update_dialogue_text(|t| t.shown = text);
        c.update_dialogue_text(|t| t.next = text);
        c.set_reg(SI, previous);
        return c.ret();
    }
    let k = c.situation().event_kind;
    let map_up = k as i8 > 0;
    c.run(0x992a, if map_up { 7 } else { 8 })?;
    c.update_dialogue_text(|t| t.shown = text);
    c.update_dialogue_text(|t| t.next = text);
    c.set_reg(SI, 0);
    if map_up {
        return c.ret();
    }
    let talker = c.conversation().talker;
    c.set_reg(AX, talker);
    if story::four_in_phases_15_to_1f(&mut c, 0x9943)? {
        c.run(0x9943, 2)?;
        return c.ret();
    }
    c.run(0x9943, 4)?;
    tasks::add_task(&mut c, entry::TWO_HEADS_TEXT_STEP, 0x10, 0x994e)?;
    c.run(0x994e, 1)?;
    c.ret()
}

/// `loc_094f3`: for a [`g::TALKER`] below 10h: [18h] = byte 0Fh of its
/// record the speaker, [16h] (AX) = the game time - its word 8 (0Ah
/// without bit 40h of that byte); SI kept. Then before phase 64h, for one
/// below 9, `loc_02e98` for the location [11DBh] if any (DI).
pub fn speaker_mood(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x94f3)?;
    let mut c = Ctx::new(m);
    let talker = c.conversation().talker;
    if talker >= 0x10 {
        c.run(start, 3)?;
        return c.ret();
    }
    let record = c.conversation().speaker;
    let flags = CharacterAt(record).flags(&mut c);
    let out_of_party = flags & character_flag::IN_PARTY == 0;
    c.run(start, 13 + out_of_party as u32)?;
    c.save(&[SI]);
    c.set_reg(SI, record);
    c.update_progress(|t| t.speaker_flags = flags);
    let then = c.word(record.wrapping_add(if out_of_party { 0x0a } else { 8 }));
    let since = game::game_time(&mut c).wrapping_sub(then);
    c.set_reg(AX, since);
    c.update_progress(|t| t.speaker_time_since = since);
    c.restore(&[SI]);
    if c.progress().phase >= 0x64 {
        c.run(0x9519, 3)?;
        return c.ret();
    }
    if talker >= 9 {
        c.run(0x9519, 5)?;
        return c.ret();
    }
    let place = c.word(g::ATTACK_TARGET);
    c.run(0x9519, 8)?;
    c.set_reg(DI, place);
    if place == 0 {
        return c.ret();
    }
    c.call(entry::NOTE_POINT, 0x9532)?;
    c.run(0x9532, 1)?;
    c.ret()
}

/// `loc_09f31`: SI = the sentence AX of the speaker [47BEh] (its group of
/// 8) from [`PHRASES`], then [`speaker_text_setup`].
pub fn speaker_sentence(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9f31)?;
    let mut c = Ctx::new(m);
    c.run(start, 5)?;
    let sentence = (c.conversation().group & 0xfff8).wrapping_add(c.reg(AX));
    let text = c.word(PHRASES.wrapping_add(sentence << 1));
    c.set_reg(SI, text);
    speaker_text_setup(c.m, 0x9f40)
}

/// `loc_09b09`: for a sentence record [`g::NUMBER_RECORD`] of 38h or more:
/// the digits of [20h] (of [9Dh] when the record is not exactly 38h) by
/// `decimal_digits` (queued in BL, DH, DL, CH, CL, FFh after the last),
/// each stored at [0DBB0h] (DI, on) as the word 5 + it (6 + it from the
/// first non-zero one on) of the table there (ES = [0DBB2h]).
pub fn number_words(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9b09)?;
    let mut c = Ctx::new(m);
    let record = c.sentence().number_record;
    let kind = c.word(record);
    if kind < 0x38 {
        c.run(start, 4)?;
        c.set_reg(SI, record);
        return c.ret();
    }
    c.run(start, if kind == 0x38 { 6 } else { 8 })?;
    c.set_reg(SI, record);
    let number = if kind == 0x38 { c.progress().smuggler_debt } else { c.economy().smuggler_price as u16 };
    c.set_reg(AX, number);
    let (_, tens_units) = text::decimal_parts(&mut c, 0x9b1f)?;
    c.run(0x9b1f, 4)?;
    c.set_reg(CX, tens_units);
    let (table, texts) = (c.word(g::SPRITE_SHEET), c.word(g::SPRITE_SHEET + 2));
    c.set_reg(SI, table);
    c.set_sreg(ES, texts);
    c.set_reg(DI, table);
    let mut base = 5u16;
    c.set_reg(BP, base);
    loop {
        let digit = c.reg(BX) & 0x0f;
        c.run(0x9b2a, if digit != 0 { 14 } else { 13 })?;
        if digit != 0 {
            base = 6;
            c.set_reg(BP, base);
        }
        let index = (digit + base) << 1;
        let word = c.word_in(ES, index.wrapping_add(table));
        c.set_reg(AX, word);
        c.stos(W);
        // The next digit: BL ← DH ← DL ← CH ← CL ← FFh.
        let (cx, dx) = (c.reg(CX), c.reg(DX));
        let next = dx >> 8;
        c.set_reg(BX, index & 0xff00 | next);
        c.set_reg(DX, (dx & 0xff) << 8 | cx >> 8);
        c.set_reg(CX, (cx & 0xff) << 8 | 0xff);
        if next == 0xff {
            break;
        }
    }
    c.run(0x9b48, 1)?;
    c.ret()
}

/// `loc_09ab4`: the sentence's number part ([`g::NUMBER_PART`], AL): when set
/// but not yet begun, it begins (bit 80h): `number_words`, SI the entry
/// [47E2h] (AX, BP) of the text [47CAh] (table ES), [47CEh] 14h, CF set.
/// Begun with bit 1: [`g::NUMBER_PART`] = 80h, `loc_0d075`, and for a record
/// below 38h its four words to `font_draw_interpolated_string` (CX, DX,
/// BX; AX the first), the tall font, `loc_0dbb2`, `loc_0c4dd`. CF clear
/// but where it begins (callers read CF).
pub fn sentence_number_part(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9ab4)?;
    let mut c = Ctx::new(m);
    let part = c.sentence().number_part;
    if part == 0 {
        c.run(start, 4)?;
        c.set_reg8(r8::AL, 0);
        return c.ret_cf(false);
    }
    if part & 0x80 == 0 {
        c.run(start, 6)?;
        c.set_reg8(r8::AL, part);
        c.update_sentence(|t| t.number_part = part | 0x80);
        c.call(entry::NUMBER_WORDS, 0x9ac5)?;
        c.run(0x9ac5, 8)?;
        let entry = c.sentence().number_entry as u16;
        c.set_reg(AX, entry);
        c.set_reg(BP, entry);
        let base = c.dialogue_text().sentences;
        let text = base.wrapping_add(c.word_in(ES, entry.wrapping_add(base)));
        c.set_reg(SI, text);
        c.update_dialogue_text(|t| t.left = 0x14);
        return c.ret_cf(true);
    }
    let draws = part & 1 != 0;
    c.run(start, if draws { 8 } else { 7 })?;
    c.set_reg8(r8::AL, part >> 1);
    if !draws {
        return c.ret_cf(false);
    }
    c.update_sentence(|t| t.number_part = 0x80);
    c.call(entry::FONT_SELECT_SMALL_FONT, 0x9ae7)?;
    let record = c.sentence().number_record;
    let kind = c.word(record);
    c.run(0x9ae7, if kind >= 0x38 { 4 } else { 12 })?;
    c.set_reg(SI, record);
    if kind >= 0x38 {
        return c.ret_cf(false);
    }
    // Its four words (`lodsw` each) after the kind.
    let mut words = [0u16; 4];
    for w in &mut words {
        *w = c.lods(W, DS);
    }
    panels::draw_interpolated_at(&mut c, words[0], words[1], words[2], words[3], 0x9afe)?;
    c.run(0x9afe, 1)?;
    c.call(entry::FONT_SELECT_TALL_FONT, 0x9b01)?;
    c.run(0x9b01, 1)?;
    c.call(entry::CALL_RESTORE_CURSOR, 0x9b04)?;
    c.run(0x9b04, 1)?;
    c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, 0x9b07)?;
    c.run(0x9b07, 2)?;
    c.ret_cf(false)
}

/// [`sentence_number_part`] called: whether the sentence's number part begins here.
pub(super) fn number_part_begins(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    c.call_cf(0x9ab4, ret)
}

/// `loc_09b49`: when the number part has begun ([`g::NUMBER_PART`] 80h): the
/// lip sync set up (`setup_lip_sync_data_from_current`; SI kept), SI the
/// entry [47E2h] + 2 (AX, BP) of the text [47CAh] (table ES =
/// [0DBB2h]), [`g::NUMBER_PART`] = 81h, and the frame tasks run
/// (`wait_processing_frame_tasks_interruptable`, BP 99F6h, AX 0Ch; ES
/// kept) until the text at [47C6h] ends (FFh). [`g::NUMBER_PART`] cleared
/// (with [47E2h]).
pub fn speak_number_part(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9b49)?;
    let mut c = Ctx::new(m);
    let part = {
        let t = c.sentence();
        (t.number_entry as u16) << 8 | t.number_part as u16
    };
    if part & 0xff != 0x80 {
        c.run(start, 5)?;
        c.set_reg(AX, part);
        c.update_sentence(|t| (t.number_part, t.number_entry) = (0 as u8, (0u16 >> 8) as u8));
        return c.ret();
    }
    c.run(start, 6)?;
    c.set_reg(AX, part);
    c.save(&[SI]);
    c.push(part);
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_CURRENT, 0x9b55)?;
    c.run(0x9b55, 10)?;
    let part = c.pop();
    let entry = (part >> 8).wrapping_add(2);
    c.set_reg(AX, entry);
    c.set_reg(BP, entry);
    let base = c.dialogue_text().sentences;
    let texts = c.word(g::SPRITE_SHEET + 2);
    c.set_sreg(ES, texts);
    let text = base.wrapping_add(c.word_in(ES, entry.wrapping_add(base)));
    c.set_reg(SI, text);
    c.update_sentence(|t| t.number_part = 0x81);
    loop {
        c.run(0x9b6e, 4)?;
        let es = c.sreg(ES);
        c.push(es);
        frame::draw_then_wait(&mut c, 0x99f6, 0x0c, 0x9b78)?;
        let es = c.word_in(SS, c.reg(SP));
        let at = c.dialogue_text().next;
        let ended = c.byte_at_seg(es, at) == 0xff;
        c.run(0x9b78, 4)?;
        c.pop();
        c.set_sreg(ES, es);
        c.set_reg(SI, at);
        if ended {
            break;
        }
    }
    c.run(0x9b83, 3)?;
    c.restore(&[SI]);
    c.update_sentence(|t| (t.number_part, t.number_entry) = (0 as u8, (0u16 >> 8) as u8));
    c.ret()
}

/// `loc_09a7b`: SI the text of the sentence the sentence kind ([47D0h]) - 1 (else
/// 5, 6 for Chani (character 7) from phase C8h, with BX 0F38h for 0F18h) plus
/// [0F0h] (BP the entry, AX its offset) of [47CAh] in ES = [0DBB2h]; then
/// `rand_masked` with BX.
pub fn random_sentence(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9a7b)?;
    let mut c = Ctx::new(m);
    let kind = c.dialogue_text().sentence_kind;
    let talker = c.conversation().talker;
    let late = c.progress().phase >= 0xc8;
    let cost = if kind != 0 {
        4
    } else if talker != who::CHANI {
        8
    } else if !late {
        10
    } else {
        11
    };
    c.run(start, cost + 9)?;
    let sentence = if kind != 0 {
        c.set_reg(BX, 0x0f18);
        kind
    } else {
        c.set_reg(BX, 0x0f38);
        if talker == who::CHANI && late { 6 } else { 5 }
    };
    let offset = (sentence - 1) as u16 * 2;
    c.set_reg(AX, offset);
    let entry = offset.wrapping_add(c.situation().sentence_bank);
    c.set_reg(BP, entry);
    let base = c.dialogue_text().sentences;
    let texts = c.word(g::SPRITE_SHEET + 2);
    c.set_sreg(ES, texts);
    let text = base.wrapping_add(c.word_in(ES, entry.wrapping_add(base)));
    c.set_reg(SI, text);
    super::math::rand_masked(c.m, 0xe3b7)
}

/// `loc_08c8a`: when [479Eh] (taken, cleared) is 2 or more: on the map
/// screen ([28E7h]) the picture 4C60h back to [0DBDEh] (far [391Dh], BP
/// 1BE2h; its word 8 then 0), the rect SI to the screen (`loc_0c446`),
/// with dialogue text [47C8h] the frame redrawn ([4540h] 0,
/// `redraw_dialogue_frame`), and `loc_0c4dd`.
pub fn close_dialogue_box(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8c8a)?;
    let mut c = Ctx::new(m);
    close_box_at(&mut c)
}

fn close_box_at(c: &mut Ctx) -> Result<(), Bail> {
    let shown = c.text_box().shown;
    if shown < 2 {
        c.run(0x8c8a, 5)?;
        c.update_text_box(|t| t.shown = 0);
        c.set_reg(AX, shown);
        // `cmp ax,2`: its flags are returned (callers read them).
        c.cmp(W, shown, 2);
        return c.ret();
    }
    let on_map = c.byte(g::TALK_MODE) != 0;
    c.run(0x8c8a, if on_map { 10 } else { 8 })?;
    c.update_text_box(|t| t.shown = 0);
    c.set_reg(AX, shown);
    c.set_reg(SI, 0x1470);
    if on_map {
        // The map picture back under the box (the driver's far [391Dh]).
        c.set_reg(BP, g::TEXT_BOX);
        c.set_reg(SI, 0x4c60);
        let es = c.screen_buffers().second;
        c.set_sreg(ES, es);
        c.interp(0x8ca9, 0x8cad)?;
        c.run(0x8cad, 3)?;
        c.set_reg(SI, g::TEXT_BOX);
        c.set_word(g::TEXT_BOX_FLAGS, 0);
    }
    c.call(entry::COPY_RECT_FB2_TO_FB1_AT_SI, 0x8cb8)?;
    let text = c.dialogue_text().shown;
    c.run(0x8cb8, if text != 0 { 5 } else { 4 })?;
    c.set_reg(SI, text);
    if text != 0 {
        c.set_word(g::HEAD_SPRITES_DRAWN, 0);
        c.call(entry::REDRAW_DIALOGUE_FRAME, 0x8cc9)?;
        c.run(0x8cc9, 1)?;
    }
    c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, 0x8ccc)?;
    c.run(0x8ccc, 1)?;
    c.ret()
}


/// `loc_0a0f1`: on the map screen in mode 2, a record SI with bit 10h of
/// byte 2 makes it mode 1; one without closes the dialogue box
/// ([`close_dialogue_box`]). Callers read the flags of its tests.
pub fn map_mode_2_record(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa0f1)?;
    let mut c = Ctx::new(m);
    let mode = c.byte(g::TALK_MODE);
    if mode != 2 {
        c.run(start, 3)?;
        return c.ret();
    }
    let b = c.byte(c.reg(SI).wrapping_add(2));
    if b & 0x10 != 0 {
        c.run(start, 6)?;
        c.set_byte(g::TALK_MODE, 1);
        return c.ret();
    }
    c.run(start, 5)?;
    close_box_at(&mut c)
}

/// `loc_08e9e`: a line's spacing stored at ES:DI (3 words): DL (its gaps
/// + 1), then BX / (DL - 1) + 6 and the remainder (BX + 6 and 0 for DL 1;
/// 0, 0 for DL 0). DL added to [478Ch]; DH one more, DL 0, BX = [478Fh].
pub fn store_spacing(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8e9e)?;
    let mut c = Ctx::new(m);
    let (dx, width) = (c.reg(DX), c.reg(BX));
    let count = dx & 0xff;
    let (each, rest) = if count == 0 {
        (0, 0)
    } else if count == 1 {
        (width.wrapping_add(6), 0)
    } else {
        let gaps = count - 1;
        ((width / gaps).wrapping_add(6), width % gaps)
    };
    c.run(start, if count == 0 { 11 } else if count == 1 { 22 } else { 23 })?;
    for w in [count, each, rest] {
        c.set_reg(AX, w);
        c.stos(W);
    }
    let n = c.text_box().words.wrapping_add(count as u8);
    c.update_text_box(|t| t.words = n);
    c.set_reg(DX, (((dx >> 8) as u8).wrapping_add(1) as u16) << 8);
    let next = c.text_box().width;
    c.set_reg(BX, next);
    if count != 0 {
        // The `push dx` / `pop dx` around the division leaves its word.
        c.below_sp(1, dx);
    }
    c.ret()
}

/// `loc_09b8b`: the dialogue text dropped: `loc_0a7a5`, [47C3h], [47CEh]
/// 0, bit 80h of [47D1h] cleared, [47C6h] taken (cleared, AX); when there
/// was one, its frame task `two_heads_text_step` removed. Callers read the
/// flags (`or ax,ax`).
pub fn drop_dialogue_text(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9b8b)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::LIP_SYNC_STOP, 0x9b8e)?;
    let text = c.dialogue_text().next;
    c.run(0x9b8e, if text != 0 { 9 } else { 8 })?;
    c.update_conversation(|t| t.two_heads = 0);
    c.update_dialogue_text(|t| t.left = 0);
    let b = c.dialogue_text().flags;
    c.update_dialogue_text(|t| t.flags = b & 0x7f);
    c.update_dialogue_text(|t| t.next = 0);
    c.set_reg(AX, text);
    // `or ax,ax`: its flags are returned, also through
    // `remove_frame_task` when that finds no task.
    if text == 0 {
        return c.ret();
    }
    c.set_reg(SI, 0x99be);
    super::tasks::remove_frame_task(c.m, 0xda5f)
}

/// `loc_09655`: the speaker SI's number (byte 0Eh, CL) taken off the two
/// gauges at [`g::SPEAKER_SLOTS`]: the second becomes FFh, or the first takes the
/// second's and that becomes FFh; its marker (+10D0h) cleared and the
/// gauges redrawn ([`draw_gauges`]). DI the gauge, AL its new value.
pub fn drop_speaker_gauge(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9655)?;
    let mut c = Ctx::new(m);
    let speaker = c.byte(c.reg(SI).wrapping_add(0x0e));
    let (first, second) = (c.byte(g::SPEAKER_SLOTS), c.byte(g::SPEAKER_SLOTS + 1));
    c.set_reg8(r8::CL, speaker);
    if second != speaker && first != speaker {
        c.run(start, 9)?;
        c.set_reg(DI, g::SPEAKER_SLOTS);
        c.set_reg8(r8::AL, 0xff);
        return c.ret();
    }
    let in_second = second == speaker;
    c.run(start, if in_second { 8 } else { 12 })?;
    let (gauge, value) = if in_second {
        (g::SPEAKER_SLOTS + 1, 0xff)
    } else {
        c.set_byte(g::SPEAKER_SLOTS + 1, 0xff);
        (g::SPEAKER_SLOTS, second)
    };
    c.set_reg(DI, gauge);
    c.set_reg8(r8::AL, value);
    c.set_byte(gauge, value);
    c.set_byte(gauge.wrapping_add(0x10d0), 0);
    super::screens::draw_gauges(c.m, 0xd763)
}


/// `loc_098e6`: `clear_text_state` (AX 0) into [47C8h], [47AAh] and
/// [`g::BOX_SHOWN`], then [`drop_dialogue_text`].
pub fn reset_dialogue(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x98e6)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::CLEAR_TEXT_STATE, 0x98e9)?;
    c.run(0x98e9, 4)?;
    let ax = c.reg(AX);
    c.update_dialogue_text(|t| t.shown = ax);
    c.update_conversation(|t| t.first_speaker = ax);
    c.update_text_box(|t| t.shown = ax);
    drop_dialogue_text(c.m, 0x9b8b)
}

/// `sub_30b9`: for a speaker record SI without bit 40h of byte 0Fh (the
/// first such becomes [47AAh]): [`speaker_entries_at`].
pub fn add_speaker(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x30b9)?;
    let mut c = Ctx::new(m);
    if CharacterAt(c.reg(SI)).flags(&mut c) & character_flag::IN_PARTY != 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    let first = c.conversation().first_speaker == 0;
    speaker_entries_at(&mut c, start, 4 + first as u32, |c| {
        if first {
            let record = c.reg(SI);
            c.update_conversation(|t| t.first_speaker = record);
        }
    })
}

/// `sub_3120`: [`speaker_entries_at`] for a speaker SI with bit 40h of
/// byte 0Fh.
pub fn add_speaker_40(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x3120)?;
    let mut c = Ctx::new(m);
    if CharacterAt(c.reg(SI)).flags(&mut c) & character_flag::IN_PARTY == 0 {
        c.run(start, 3)?;
        return c.ret();
    }
    speaker_entries_at(&mut c, start, 2, |_| {})
}

/// From `loc_030ca` (`pre` instructions before, done by `head`): the
/// speaker SI's entries stored at ES:DI, 2 words each: its phrase (78h +
/// its number, byte 0Eh; AL, CL the number) and its place (word 4); its
/// bit in [12h]. For the Fremen chiefs (0Fh) also [476Ah] - 1 more (phrases 88h on,
/// the same place; CX the count), and from phase 5 the entry [476Bh] - 1
/// - [476Ah] (signed, from DI) made phrase 8Fh.
fn speaker_entries_at(c: &mut Ctx, at: u16, pre: u32, head: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    let record = c.reg(SI);
    let speaker = CharacterAt(record).number(c);
    let place = CharacterAt(record).on_click(c);
    let (k, last) = (c.byte(g::CHARACTER_15_TROOP_COUNT), c.byte(g::CHARACTER_15_SPECIAL_SLOT));
    let phase = c.progress().phase;
    let more = (k as u16).wrapping_sub(1);
    let extra = if (more as i16) > 0 { more } else { 0 };
    let mut cost = pre + 12;
    if speaker != who::FREMEN_CHIEF as u8 {
        cost += 1;
    } else {
        cost += 6 + if extra > 0 { 4 + 6 * extra as u32 } else { 0 };
        cost += if phase < 5 { 1 } else if last == 0 { 4 } else { 13 };
    }
    c.run(at, cost)?;
    head(c);
    c.set_reg8(r8::AL, speaker);
    c.set_reg8(r8::CL, speaker);
    c.set_reg(AX, 0x78 + speaker as u16);
    c.stos(W);
    // `shl ax,cl` of 1 (the count mod 32).
    let shift = speaker & 0x1f;
    let bit = if shift < 16 { 1u16 << shift } else { 0 };
    let v = c.progress().present | bit;
    c.update_progress(|t| t.present = v);
    c.set_reg(AX, place);
    c.stos(W);
    if speaker != who::FREMEN_CHIEF as u8 {
        return c.ret();
    }
    c.set_reg(CX, more);
    if extra > 0 {
        c.save(&[SI]);
        c.set_reg(SI, place);
        for i in 0..extra {
            let phrase = 0x88 + i;
            c.set_reg(AX, phrase);
            c.stos(W);
            c.set_reg(AX, place);
            c.stos(W);
            c.set_reg(AX, phrase);
            c.set_reg(CX, extra - 1 - i);
        }
        c.restore(&[SI]);
    }
    if phase < 5 {
        return c.ret();
    }
    c.set_reg8(r8::AL, last);
    if last == 0 {
        return c.ret();
    }
    c.save(&[DI]);
    let slot = ((last.wrapping_sub(1).wrapping_sub(k) as i8 as i16) << 2) as u16;
    c.set_reg(AX, slot);
    let di = c.reg(DI);
    c.set_word(di.wrapping_add(slot), 0x8f);
    c.restore(&[DI]);
    c.ret()
}

/// `loc_09cc6`: the sprite entry at SI (sprite, x, y bytes; placed at
/// 1BF0h's x, y) added to the bounding rect at SS:[`g::DIRTY_RECT`]; its size
/// from the sprite table [0DBB0h] in [0DBB2h] (width 9 bits, height a
/// byte). DX, BX its far corner; AX the height. SI, DS kept.
pub fn grow_dialogue_rect(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9cc6)?;
    let mut c = Ctx::new(m);
    let entry = c.reg(SI);
    let step = c.string_step(B);
    let sprite = c.byte(entry);
    let x = (c.byte(entry.wrapping_add(step)) as u16).wrapping_add(c.word(g::HEAD_ORIGIN_X));
    let y = (c.byte(entry.wrapping_add(step.wrapping_mul(2))) as u16).wrapping_add(c.word(g::HEAD_ORIGIN_Y));
    let (table, seg) = (c.word(g::SPRITE_SHEET), c.word(g::SPRITE_SHEET + 2));
    let index = (sprite as u16).wrapping_sub(1).wrapping_shl(1);
    let header = table.wrapping_add(c.word_at(seg, index.wrapping_add(table)));
    let width = c.word_at(seg, header) & 0x1ff;
    let height = c.word_at(seg, header.wrapping_add(c.string_step(W))) & 0xff;
    let (x1, y1) = (x.wrapping_add(width), y.wrapping_add(height));
    let rect: [u16; 4] = std::array::from_fn(|k| c.word_in(SS, g::DIRTY_RECT + 2 * k as u16));
    let grows = [rect[0] >= x, rect[1] >= y, rect[2] < x1, rect[3] < y1];
    c.run(start, 33 + grows.iter().map(|&g| g as u32).sum::<u32>())?;
    c.save(&[SI]);
    let ds = c.sreg(DS);
    c.push(ds);
    for (k, v) in [x, y, x1, y1].into_iter().enumerate() {
        if grows[k] {
            c.set_word_in(SS, g::DIRTY_RECT + 2 * k as u16, v);
        }
    }
    c.set_reg(DX, x1);
    c.set_reg(BX, y1);
    c.set_reg(AX, height);
    c.set_reg(BP, g::DIRTY_RECT);
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.restore(&[SI]);
    c.ret()
}


/// `loc_09673`: the speaker SI's number (byte 0Eh, CL) put on a gauge
/// ([`g::SPEAKER_SLOTS`]; the first free, DI). Nothing when it has one already.
/// With both taken by others, the first one's speaker leaves: [23h] its
/// number + 64h (AL), `release_record`, and the second moves down. Its
/// marker (+10D0h) 10h and the gauges redrawn ([`draw_gauges`]).
pub fn add_speaker_gauge(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9673)?;
    let mut c = Ctx::new(m);
    let speaker = CharacterAt(c.reg(SI)).number(&mut c);
    let (first, second) = (c.byte(g::SPEAKER_SLOTS), c.byte(g::SPEAKER_SLOTS + 1));
    c.set_reg8(r8::CL, speaker);
    if first == speaker {
        c.run(start, 5)?;
        c.set_reg(DI, g::SPEAKER_SLOTS);
        return c.ret();
    }
    let gauge = if first == 0xff {
        c.run(start, 9)?;
        g::SPEAKER_SLOTS
    } else if second == speaker {
        c.run(start, 10)?;
        c.set_reg(DI, g::SPEAKER_SLOTS + 1);
        return c.ret();
    } else if second == 0xff {
        c.run(start, 14)?;
        g::SPEAKER_SLOTS + 1
    } else {
        c.run(start, 22)?;
        c.set_reg(DI, g::SPEAKER_SLOTS);
        c.save(&[CX]);
        c.set_reg8(r8::CL, first);
        let leaving = 0x10 * first as u16 + g::CHARACTERS;
        c.set_reg(SI, leaving);
        let note = CharacterAt(leaving).number(&mut c).wrapping_add(0x64);
        c.set_reg(AX, leaving & 0xff00 | note as u16);
        c.update_progress(|t| t.talk_reason = note);
        c.call(entry::RELEASE_RECORD, 0x96a4)?;
        c.run(0x96a4, 7)?;
        c.restore(&[CX]);
        let moved = c.byte(g::SPEAKER_SLOTS + 1);
        c.set_reg8(r8::AL, moved);
        c.set_byte(g::SPEAKER_SLOTS, moved);
        g::SPEAKER_SLOTS + 1
    };
    c.set_reg(DI, gauge);
    let speaker = c.reg8(r8::CL);
    c.set_byte(gauge, speaker);
    c.set_byte(gauge.wrapping_add(0x10d0), 0x10);
    super::screens::draw_gauges(c.m, 0xd763)
}

/// `loc_08e16`: the text at SI broken into lines of the width [478Fh]
/// (BX the room left, DL the words on the line, DH the lines): each line's
/// spacing stored from [`LINES`] + 2 on (`store_spacing`). CR ends a
/// line (its entry then 6, 0), spaces are skipped, a word takes its width
/// (`word_width`, CX) + 6; one that doesn't fit goes on the next line, or
/// with the room only short by its trailing 6, ends this one. At the end
/// (a byte with bit 7) the last line, an empty entry, and the line count
/// at [`LINES`]; C8h there for a word that fits no line. ES = DS.
pub fn break_lines(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8e16)?;
    let mut c = Ctx::new(m);
    c.run(start, 7)?;
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.update_text_box(|t| t.words = 0);
    c.set_reg(DI, LINES + 2);
    let width = c.text_box().width;
    c.set_reg(BX, width);
    c.set_reg(DX, 0);
    let words_on_line = |c: &Ctx| c.reg(DX) & 0xff;
    let add_word = |c: &mut Ctx| {
        let dx = c.reg(DX);
        c.set_reg(DX, dx & 0xff00 | (dx as u8).wrapping_add(1) as u16);
    };
    loop {
        let ch = c.byte(c.reg(SI));
        if ch & 0x80 != 0 {
            c.run(0x8e28, 3)?;
            c.set_reg8(r8::AL, ch);
            break;
        }
        if ch == 0x0d {
            c.run(0x8e28, 6)?;
            c.set_reg8(r8::AL, ch);
            c.call(entry::STORE_SPACING, 0x8e3c)?;
            c.run(0x8e3c, 5)?;
            let di = c.reg(DI);
            c.set_word(di.wrapping_sub(4), 6);
            c.set_word(di.wrapping_sub(2), 0);
            let dx = c.reg(DX);
            c.set_reg(DX, dx & 0xff00);
            let si = c.reg(SI).wrapping_add(1);
            c.set_reg(SI, si);
            continue;
        }
        if ch == 0x20 {
            c.run(0x8e28, 9)?;
            c.set_reg8(r8::AL, ch);
            let si = c.reg(SI).wrapping_add(1);
            c.set_reg(SI, si);
            continue;
        }
        c.run(0x8e28, 8)?;
        c.set_reg8(r8::AL, ch);
        let word = text::word_width_px(&mut c, 0x8e4e)?;
        if word == 0 {
            c.run(0x8e4e, 2)?;
            continue;
        }
        c.run(0x8e4e, 3)?;
        let need = word.wrapping_add(6);
        c.set_reg(CX, need);
        // Place it: on this line, or end the line and try again.
        loop {
            let room = c.reg(BX);
            if room >= need {
                c.run(0x8e55, 4)?;
                c.set_reg(BX, room - need);
                add_word(&mut c);
                break;
            }
            let short = room.wrapping_sub(need).wrapping_add(6);
            if short & 0x8000 == 0 {
                // Only its trailing space doesn't fit: it ends the line.
                c.run(0x8e55, 6)?;
                c.set_reg(BX, short);
                add_word(&mut c);
                c.call(entry::STORE_SPACING, 0x8e67)?;
                c.run(0x8e67, 1)?;
                break;
            }
            c.run(0x8e55, 8)?;
            if words_on_line(&c) == 0 {
                c.set_reg(BX, short);
                c.set_word(LINES, 0xc8);
                return c.ret();
            }
            c.set_reg(BX, short.wrapping_add(need));
            c.call(entry::STORE_SPACING, 0x8e72)?;
            c.run(0x8e72, 1)?;
        }
    }
    let last_line = words_on_line(&c) != 0;
    c.run(0x8e74, if last_line { 3 } else { 2 })?;
    if last_line {
        c.call(entry::STORE_SPACING, 0x8e7b)?;
    }
    c.run(0x8e7b, 8)?;
    let di = c.reg(DI);
    for (k, v) in [(-4i16, 6u16), (-2, 0), (0, 0), (2, 0)] {
        c.set_word(di.wrapping_add(k as u16), v);
    }
    let lines = c.reg(DX) >> 8;
    c.set_reg(DX, lines);
    c.set_word(LINES, lines);
    c.ret()
}

/// `loc_09123`: the sentence AL picked for a speaker: [47D0h] = its
/// variant (AL 0Dh by the current location's first byte; 0Eh and up by
/// the speaker's record, its byte split in threes into 0Fh or 11h
/// choices; from 11h by the time and [0F4h]), AL the sentence, AH 0.
pub fn pick_sentence(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9123)?;
    let mut c = Ctx::new(m);
    let al0 = c.reg8(r8::AL);
    let dx = c.reg(DX);
    let mut n;
    let (mut al, mut ah) = (al0, 0u8);
    let mut si = None;
    let mut di = None;
    let mut pushed = false;
    if al0 >= 0x11 {
        let t = c.game_time() << 2;
        ah = (t >> 8) as u8;
        n = 2 + 5;
        if ah >= 8 {
            ah = 8;
            n += 1;
        }
        ah <<= 1;
        if c.situation().desert_fatigue >= 0x10 {
            ah = ah.wrapping_add(1);
        }
        al = 0x2d;
        ah = ah.wrapping_add(1);
        n += 6 + 1 + 3;
    } else {
        n = 2 + 3;
        if al0 < 0x0d {
            n += 3;
        } else if al0 == 0x0d {
            let d = c.word(g::PLACE);
            di = Some(d);
            ah = (c.byte(d) >> 1).wrapping_add(1);
            n += 1 + 5 + 3;
        } else {
            let mut s = c.word(g::CHARACTER_14_TROOP);
            n += 1 + 3;
            let mut go = true;
            if al0 != 0x0e {
                n += 2;
                if c.progress().phase == 0xc8 {
                    n += 3;
                    go = false;
                } else {
                    let a = (c.byte(g::CHARACTER_15_SLOT) as u16) << 1;
                    ah = (a >> 8) as u8;
                    s = c.word(a.wrapping_add(g::CHARACTER_15_TROOPS));
                    n += 4;
                }
            }
            si = Some(s);
            if go {
                pushed = true;
                let ax = (ah as u16) << 8 | c.byte(s) as u16;
                let (mut q, r) = ((ax / 3) as u8, (ax % 3) as u8);
                n += 7;
                let dl = if r == 0 { 0x0f } else { 0x11 };
                n += (r != 0) as u32;
                n += 2;
                while q >= dl {
                    q -= dl;
                    n += 4;
                }
                ah = q.wrapping_add(1);
                al = r.wrapping_add(0x0e);
                n += 3 + 1 + 3;
            }
        }
    }
    c.run(start, n)?;
    if let Some(d) = di {
        c.set_reg(DI, d);
    }
    if let Some(s) = si {
        c.set_reg(SI, s);
    }
    if pushed {
        c.below_sp(1, dx);
    }
    c.update_dialogue_text(|t| t.sentence_kind = ah);
    c.set_reg(AX, al as u16);
    c.ret()
}

/// [`pick_sentence`] called: the sentence picked for the speaker (AX; AH 0).
pub(super) fn picked_sentence(c: &mut Ctx, ret: u16) -> Result<u16, Bail> {
    c.call(entry::PICK_SENTENCE, ret)?;
    Ok(c.reg(AX))
}

/// `open_talking_head_resource`: resource AX + 2 opened
/// (`open_resource_by_index`).
pub fn open_talking_head_resource(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x920f)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let resource = c.reg(AX).wrapping_add(2);
    c.set_reg(AX, resource);
    super::resources::open_resource_by_index(c.m, 0xc13e)
}

/// [`open_talking_head_resource`] called: resource AX + 2 opened.
pub(super) fn open_head_resource(c: &mut Ctx, head: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(AX, head);
    c.call(entry::OPEN_TALKING_HEAD_RESOURCE, ret)
}

/// `loc_098b2`: unless [47C3h], the dialogue text closed: [4540h] 0, bits
/// C0h of [47D1h] cleared, [47C8h] taken (AX); when there was one, the
/// text frame 1BF0h emptied (its word 8 and [1C06h] 0) and redrawn
/// (`loc_0c446`, `draw_head_if_needed_and_update_screen_rect_at_si`),
/// then [`drop_dialogue_text`].
pub fn close_dialogue_text(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x98b2)?;
    let mut c = Ctx::new(m);
    let two = c.conversation().two_heads;
    if two != 0 {
        c.run(start, 3)?;
        c.cmp(B, two as u16, 0);
        return c.ret();
    }
    let text = c.dialogue_text().shown;
    c.run(start, if text == 0 { 9 } else { 12 })?;
    c.set_word(g::HEAD_SPRITES_DRAWN, 0);
    let b = c.dialogue_text().flags;
    c.update_dialogue_text(|t| t.flags = b & 0x3f);
    c.update_dialogue_text(|t| t.shown = 0);
    c.set_reg(AX, text);
    c.or(W, text, text);
    if text == 0 {
        return c.ret();
    }
    c.set_reg(SI, 0x1bf0);
    c.set_word(g::HEAD_BOX_FLAGS, 0);
    c.set_word(g::PICTURE_FLAGS, 0);
    c.call(entry::COPY_RECT_FB2_TO_FB1_AT_SI, 0x98dc)?;
    c.run(0x98dc, 2)?;
    draw::draw_head_and_update_rect(&mut c, 0x1bf0, 0x98e2)?;
    c.run(0x98e2, 1)?;
    drop_dialogue_text(c.m, 0x9b8b)
}

/// `loc_0978e`: the dialogue scene redrawn: `loc_04aca`; for a character
/// talking ([`g::TALKER`] not FFFFh, AX): `loc_091a0`, `start_dialogue_text`,
/// the box 1BE2h (`loc_0c477`) while [`g::BOX_SHOWN`], the text frame
/// ([47C8h]: [4540h] 0, `redraw_dialogue_frame`; `loc_09025` for the box
/// 223Ch); then the palette (`loc_0c0f4`) and [`update_game_area_on_screen`]. Callers read
/// the flags.
pub fn redraw_dialogue_scene(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x978e)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::HOLD_TRAVEL, 0x9791)?;
    let talker = c.conversation().talker;
    c.run(0x9791, 4)?;
    c.set_reg(AX, talker);
    if talker == 0xffff {
        c.set_flag(CF, talker < 0xffff);
        return c.ret();
    }
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x979c)?;
    c.run(0x979c, 1)?;
    c.call(entry::START_DIALOGUE_TEXT, 0x979f)?;
    let boxed = c.text_box().shown != 0;
    c.run(0x979f, if boxed { 4 } else { 2 })?;
    if boxed {
        screen::copy_rect_to_fb2(&mut c, g::TEXT_BOX, 0x97ac)?;
    }
    let text = c.dialogue_text().shown;
    c.run(0x97ac, if text != 0 { 5 } else { 4 })?;
    c.set_reg(SI, text);
    if text != 0 {
        c.set_word(g::HEAD_SPRITES_DRAWN, 0);
        c.call(entry::REDRAW_DIALOGUE_FRAME, 0x97bd)?;
        let big = c.text_box().shown == 0x223c;
        c.run(0x97bd, 3)?;
        if big {
            c.call(entry::DRAW_TEXT_SHEET, 0x97c8)?;
            c.run(0x97c8, 1)?;
        }
    }
    c.call(entry::UPDATE_SCREEN_PALETTE, 0x97cb)?;
    c.run(0x97cb, 1)?;
    super::draw::update_game_area_on_screen(c.m, 0xc4dd)
}

/// `loc_099da` (a frame task): the dialogue text's next step, after the
/// lip sync is set up (`setup_lip_sync_data_from_current`). Only while the
/// text runs (bit 80h of the text's flags, AL). Its phrases are at
/// the next ([47C6h]) in [0DBB2h], the phrases left ([47CEh]) to go:
/// - a phrase is framed (`dialogue_frame_rect`; [47C8h] the one shown),
///   and unless the frame is closed (13Fh) its box drawn
///   (`blit_dialogue_frame`, `restore_mouse_if_rect_intersects` over the
///   rect, `draw_head_if_needed_and_update_screen_rect_at_si`), then
///   [`draw_mouse_cursor_if_needed`];
/// - at a list's end (FFh) the next sentence of [47CAh]
///   (`sentence_offset`, `skip_32_strings`), or, the count done, bit 10h:
/// - then while the count is not above 0 the number part
///   (`sentence_number_part`, CF: a phrase to show) or a new random
///   sentence (`random_sentence`; AH set: done) whose strings it skips
///   (`skip_strings`).
pub fn dialogue_text_step(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x99da)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_CURRENT, 0x99dd)?;
    let flags = c.dialogue_text().flags;
    if flags & 0x80 == 0 {
        c.run(0x99dd, 4)?;
        c.set_reg8(r8::AL, flags);
        return c.ret();
    }
    enum Step {
        Phrase,
        Show,
        ListEnd,
        Counted,
    }
    let mut step = if flags & 0x10 != 0 {
        c.run(0x99dd, 5)?;
        Step::Counted
    } else {
        c.run(0x99dd, 7)?;
        let at = c.dialogue_text().next;
        c.set_reg(SI, at);
        let texts = c.word(g::SPRITE_SHEET + 2);
        c.set_sreg(ES, texts);
        Step::Phrase
    };
    c.set_reg8(r8::AL, flags);
    loop {
        step = match step {
            Step::Phrase => {
                let ended = c.byte_in(ES, c.reg(SI)) == 0xff;
                c.run(0x99f0, 2)?;
                if ended { Step::ListEnd } else { Step::Show }
            }
            Step::Show => {
                c.run(0x99f6, 3)?;
                let left = c.dialogue_text().left.wrapping_sub(1);
                c.update_dialogue_text(|t| t.left = left);
                let at = c.reg(SI);
                c.update_dialogue_text(|t| t.shown = at);
                c.call(entry::DIALOGUE_FRAME_RECT, 0x9a01)?;
                let closed = c.word(g::DIRTY_RECT) == 0x13f;
                c.run(0x9a01, 4)?;
                let at = c.reg(SI);
                c.update_dialogue_text(|t| t.next = at);
                if closed {
                    return c.ret();
                }
                c.call(entry::BLIT_DIALOGUE_FRAME, 0x9a10)?;
                c.run(0x9a10, 2)?;
                mouse::hide_mouse_over(&mut c, g::DIRTY_RECT, 0x9a16)?;
                c.run(0x9a16, 1)?;
                c.call(entry::DRAW_HEAD_IF_NEEDED_AND_UPDATE_SCREEN_RECT_AT_SI, 0x9a19)?;
                c.run(0x9a19, 1)?;
                return super::mouse::draw_mouse_cursor_if_needed(c.m, 0xdb67);
            }
            Step::ListEnd => {
                if c.dialogue_text().left & 0x8000 != 0 {
                    c.run(0x9a1d, 3)?;
                    let b = c.dialogue_text().flags;
                    c.update_dialogue_text(|t| t.flags = b | 0x10);
                    Step::Counted
                } else {
                    c.run(0x9a1d, 5)?;
                    let table = c.dialogue_text().sentences;
                    c.set_reg(SI, table);
                    let texts = c.word(g::SPRITE_SHEET + 2);
                    c.set_sreg(ES, texts);
                    c.call(entry::SENTENCE_OFFSET, 0x9a2f)?;
                    c.run(0x9a2f, 2)?;
                    let (si, bp) = (c.reg(SI), c.reg(BP));
                    let next = si.wrapping_add(c.word_in(ES, bp.wrapping_add(si)));
                    c.set_reg(SI, next);
                    let at = past_32_strings(&mut c, 0x9a35)?;
                    c.run(0x9a35, 2)?;
                    c.update_dialogue_text(|t| t.next = at);
                    Step::Phrase
                }
            }
            Step::Counted => {
                let more = c.dialogue_text().left as i16 > 0;
                let (at, texts) = (c.dialogue_text().next, c.word(g::SPRITE_SHEET + 2));
                c.run(0x9a40, if more { 4 } else { 5 })?;
                c.set_reg(SI, at);
                c.set_sreg(ES, texts);
                if more {
                    Step::Show
                } else {
                    let number_part_begins = number_part_begins(&mut c, 0x9a52)?;
                    c.run(0x9a52, if number_part_begins { 1 } else { 2 })?;
                    if !number_part_begins {
                        c.call(entry::RANDOM_SENTENCE, 0x9a57)?;
                        let done = c.reg8(r8::AH) != 0;
                        c.run(0x9a57, 3)?;
                        if done {
                            return c.ret();
                        }
                        c.call(entry::SKIP_STRINGS, 0x9a5e)?;
                        c.run(0x9a5e, 1)?;
                    }
                    Step::Show
                }
            }
        };
    }
}

/// `loc_080df`: a phrase AX shown over the map: on the back buffer
/// `draw_text_box_frame`, the box 2244h raised (y + 26h from 32h, height 19h;
/// both restored after), the tall font colour, [`show_phrase`]; outside
/// [4774h] the voice's phrase [4780h] += 10Ah + [0D810h] and `loc_09efd`;
/// front buffer, [4720h] 18F3h, [4722h] 0, `loc_0541f`, [1BEAh] 0.
pub fn show_phrase_on_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x80df)?;
    let mut c = Ctx::new(m);
    phrase_on_map_at(&mut c, start, 0, |_| {})
}

fn phrase_on_map_at(c: &mut Ctx, at: u16, pre: u32, ops: impl FnOnce(&mut Ctx)) -> Result<(), Bail> {
    c.run(at, pre + 2)?;
    ops(c);
    c.save(&[AX]);
    c.call(entry::SET_SCREEN_AS_ACTIVE_FRAMEBUFFER, 0x80e3)?;
    c.run(0x80e3, 1)?;
    c.call(entry::DRAW_TEXT_BOX_FRAME, 0x80e6)?;
    // The box 2244h raised for the while: its y and height pushed.
    let (y, height) = (c.word(g::MAP_BOX + 2), c.word(g::MAP_BOX + 6));
    let raised = y >= 0x32;
    c.run(0x80e6, if raised { 12 } else { 11 })?;
    let phrase = c.pop();
    c.set_reg(BX, phrase);
    c.set_reg(SI, g::MAP_BOX);
    let new_y = if raised { y + 0x26 } else { y };
    c.set_reg(AX, new_y);
    c.push(y);
    c.push(height);
    c.push(phrase);
    c.set_word(g::MAP_BOX + 2, new_y);
    c.set_word(g::MAP_BOX + 6, 0x19);
    c.call(entry::TALL_FONT_COLOUR_F0, 0x8105)?;
    c.run(0x8105, 2)?;
    let phrase = c.pop();
    c.set_reg(AX, phrase);
    c.call(entry::SHOW_PHRASE, 0x8109)?;
    let timed = c.sequence().playing == 0;
    c.run(0x8109, if timed { 6 } else { 5 })?;
    if timed {
        let more = 0x10au16.wrapping_add(c.word(g::PHRASE_GROUP_14_FIRST));
        c.set_reg(AX, more);
        let t = c.phrase().voice.wrapping_add(more);
        c.update_phrase(|v| v.voice = t);
        c.call(entry::START_TEXT_VOICE, 0x811e)?;
        c.run(0x811e, 3)?;
    }
    let height = c.pop();
    c.set_word(g::MAP_BOX + 6, height);
    let y = c.pop();
    c.set_word(g::MAP_BOX + 2, y);
    c.call(entry::SET_FB1_AS_ACTIVE_FRAMEBUFFER, 0x8129)?;
    c.run(0x8129, 3)?;
    c.set_word(g::PLACE_VIEW_LAST_BOX, 0x18f3);
    c.set_byte(g::PLACE_VIEW_STRENGTH, 0);
    c.call(entry::OPEN_PLACE_VIEW, 0x8137)?;
    c.run(0x8137, 2)?;
    c.set_word(g::TEXT_BOX_FLAGS, 0);
    c.ret()
}


/// `loc_088af`: the phrase AX (none for 0) shown: [4780h] = it, [47E0h]
/// 0. Over the map (bit 40h of [`g::MAP_MODE`], then dropped):
/// [`show_phrase_on_map`]. Else it is fetched
/// (`get_phrase_or_command_string_si`) and expanded (`expand_phrase`,
/// `format_interpolated_string` into A6B0h). On the map screen
/// ([`g::TALK_MODE`] 2 and up) out of [46D9h] the box 1BE2h is reset (its
/// flag at 1C06h from [0FBh]); else, unless it starts with a control
/// code, laid out (`layout_text`). Callers read the flags.
pub fn show_phrase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x88af)?;
    let mut c = Ctx::new(m);
    let phrase = c.reg(AX);
    if phrase == 0 {
        c.run(start, 3)?;
        c.set_flag(CF, false);
        return c.ret();
    }
    let mode = c.map_view().mode;
    let note = move |c: &mut Ctx| {
        c.update_phrase(|t| t.voice = phrase);
        c.update_sentence(|t| t.voice_part = 0);
    };
    if mode & 0x40 != 0 {
        return phrase_on_map_at(&mut c, start, 8, |c| {
            note(c);
            c.update_map_view(|t| t.mode = mode & !0x40);
        });
    }
    c.run(start, 8)?;
    note(&mut c);
    text::string_ptr(&mut c, phrase, 0x88cf)?;
    c.run(0x88cf, 1)?;
    c.call(entry::EXPAND_PHRASE, 0x88d2)?;
    show_text_88d2(&mut c)
}

/// `loc_09efd`: the voice for the text: [47DDh] = [`g::TALKING`]; when
/// `load_voc_and_lipsync_data` (AX [4780h], BX [`g::TALKER`]) starts one
/// (CF): `start_random_sentence` for a character below 10h, the lip sync set up
/// (`setup_lip_sync_data_from_current`), the lip-sync task A7C2h
/// (`add_frame_task`, BP 0), [0DC2Bh] 1, the driver's voice start (far
/// [3991h] with SI 3811h), [0DC2Ch] the time (AX), [0DC2Eh] 8000h, and
/// `loc_0a82e` when `loc_0a814` says so (CF).
pub fn start_text_voice(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9efd)?;
    let mut c = Ctx::new(m);
    c.run(start, 5)?;
    let talking = c.sentence().talking;
    c.set_reg8(r8::AL, talking);
    c.update_sentence(|t| t.voice_talking = talking);
    let phrase = c.phrase().voice;
    c.set_reg(AX, phrase);
    let talker = c.conversation().talker;
    c.set_reg(BX, talker);
    c.call(entry::LOAD_VOC_AND_LIPSYNC_DATA, 0x9f0d)?;
    if !c.flag(pc::cpu::CF) {
        c.run(0x9f0d, 2)?;
        return c.ret();
    }
    if c.conversation().talker < 0x10 {
        c.run(0x9f0d, 4)?;
        c.call(entry::START_RANDOM_SENTENCE, 0x9f19)?;
        c.run(0x9f19, 2)?;
    } else {
        c.run(0x9f0d, 5)?;
    }
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_CURRENT, 0xa75f)?;
    c.run(0xa75f, 3)?;
    tasks::add_task(&mut c, entry::LIP_SYNC_FRAME_TASK, 0, 0xa768)?;
    c.run(0xa768, 2)?;
    c.set_byte(g::VOC_PCM_PLAYING, 1);
    c.set_reg(SI, 0x3811);
    c.interp(0xa770, 0xa774)?;
    c.run(0xa774, 1)?;
    let time = c.timer();
    c.set_reg(AX, time);
    c.run(0xa777, 3)?;
    c.set_word(g::LIPSYNC_TIME, time);
    c.set_word(g::LIPSYNC_TIME_LOW, 0x8000);
    let again = sound::next_lipsync(&mut c, 0xa783)?;
    c.run(0xa783, 2)?;
    if !again {
        return c.ret();
    }
    c.call(entry::SET_LIPSYNC_DATA_TO_AL, 0xa788)?;
    c.run(0xa788, 1)?;
    c.ret()
}

/// `loc_098af`: [`close_dialogue_box`], then [`close_dialogue_text`].
pub fn close_dialogue(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x98af)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::CLOSE_DIALOGUE_BOX, 0x98b2)?;
    close_dialogue_text(c.m, 0x98b2)
}

/// `loc_09c2d`: the dialogue rect reset (13Fh, C7h, 0, 0) and grown by
/// the head sprites shown and kept ([`HEAD_SPRITES`],
/// [`HEAD_SPRITES_KEPT`]) each missing from the other
/// ([`rects_missing`]), then clamped.
pub fn diff_rects(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9c2d)?;
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    c.run(start, 10)?;
    for (at, v) in [0x13fu16, 0xc7, 0, 0].into_iter().enumerate() {
        c.set_word(g::DIRTY_RECT + 2 * at as u16, v);
    }
    let ds = c.sreg(DS);
    c.set_reg(AX, ds);
    c.set_sreg(ES, ds);
    c.set_reg(SI, HEAD_SPRITES_KEPT);
    c.set_reg(DI, HEAD_SPRITES);
    c.call(entry::RECTS_MISSING, 0x9c4e)?;
    c.run(0x9c4e, 2)?;
    c.set_reg(SI, HEAD_SPRITES);
    c.set_reg(DI, HEAD_SPRITES_KEPT);
    rects_missing_at(&mut c, 0x9c54)
}

/// `loc_09c54`: each 3-byte entry of the list SI (a count word, then the
/// entries) not in the list ES:DI grows the dialogue rect
/// (`grow_dialogue_rect`); then the rect's bottom [0D83Ah] lowered to the
/// voice's line (unless one plays, or [47E1h] 81h, or speaker 9 / 0Ch;
/// to 4Ch for [47E1h] 80h), [0D834h] 13Fh when that is above its top.
/// Bails on an empty list (the loop would run 65536 times) or with DF.
pub fn rects_missing(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9c54)?;
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    rects_missing_at(&mut c, start)
}

/// [`rects_missing`] from `start`: the entries of the list SI (a count
/// word, then 3 bytes each) looked up in the list at DI (its size read in
/// DS each round, its entries compared in ES) by a `cmpsw` and
/// a `cmpsb` (the two compares' `lahf` bytes `and`ed, AX); each one
/// missing grows the rect ([`grow_dialogue_rect`], with SI on the entry,
/// DI past the list, CX 0, and the outer count and the list on the
/// stack). Then [`rects_tail`].
fn rects_missing_at(c: &mut Ctx, start: u16) -> Result<(), Bail> {
    let list = c.reg(DI);
    let mut si = c.reg(SI);
    let count = c.word(si);
    // `mov cx, [di]`: the size in DS (the entries compared in ES).
    let size = c.word(list);
    if count == 0 || size == 0 {
        // `loop` from 0 would go 65536 times: left to the interpreter.
        c.m.cpu.ip = start;
        return Err(Bail);
    }
    si = si.wrapping_add(2);
    let (mut from, mut cost) = (start, 2u32);
    // The stretch's pushes (`Some`) and pops (`None`), done after its
    // `run`.
    let mut stacked: Vec<Option<u16>> = Vec::new();
    // What those pushes wrote (linear address, byte; a pop leaves them):
    // the lists may run over the stack, and the original reads them there.
    let ss = c.sreg(SS);
    let mut sp = c.reg(SP);
    let mut pushed: Vec<(u32, u8)> = Vec::new();
    let lin = |seg: u16, off: u16| ((seg as u32) << 4).wrapping_add(off as u32) & 0xf_ffff;
    let read = |c: &mut Ctx, pushed: &[(u32, u8)], seg: usize, off: u16| -> u8 {
        let a = lin(c.sreg(seg), off);
        pushed.iter().rev().find(|p| p.0 == a).map_or_else(|| c.byte_in(seg, off), |p| p.1)
    };
    let (mut di, mut ax) = (list, c.reg(AX));
    for left in (1..=count).rev() {
        cost += 4;
        // `push cx; push di`, then the list's size read again.
        for v in [left, list] {
            sp = sp.wrapping_sub(2);
            pushed.push((lin(ss, sp), v as u8));
            pushed.push((lin(ss, sp.wrapping_add(1)), (v >> 8) as u8));
        }
        let size = read(c, &pushed, DS, list) as u16 | (read(c, &pushed, DS, list.wrapping_add(1)) as u16) << 8;
        if size == 0 {
            // `loop` from 0 would go 65536 times: left to the interpreter.
            c.m.cpu.ip = from;
            return Err(Bail);
        }
        di = list.wrapping_add(2);
        let mut found = false;
        for _ in 0..size {
            let [a0, a1, a2] = [0u16, 1, 2].map(|i| read(c, &pushed, DS, si.wrapping_add(i)));
            let [b0, b1, b2] = [0u16, 1, 2].map(|i| read(c, &pushed, ES, di.wrapping_add(i)));
            let word_flags = pure::lahf_cmp(W, (a1 as u16) << 8 | a0 as u16, (b1 as u16) << 8 | b0 as u16);
            let byte_flags = pure::lahf_cmp(B, a2 as u16, b2 as u16);
            ax = (byte_flags as u16) << 8 | (word_flags & byte_flags) as u16;
            cost += 8;
            di = di.wrapping_add(3);
            if word_flags & byte_flags & 0x40 != 0 {
                found = true;
                si = si.wrapping_add(3);
                break;
            }
            cost += 2;
        }
        if !found {
            // Missing: the rect grown by it.
            cost += 1;
                    c.run(from, cost)?;
            replay_stack(c, &stacked);
            stacked.clear();
            c.push(left);
            c.push(list);
            c.set_reg(SI, si);
            c.set_reg(DI, di);
            c.set_reg(CX, 0);
            c.set_reg(AX, ax);
            c.call(entry::GROW_DIALOGUE_RECT, 0x9c72)?;
            si = c.reg(SI).wrapping_add(3);
            ax = c.reg(AX);
            (from, cost) = (0x9c72, 1);
            stacked.extend([None, None]);
            // The pushes are in memory now.
            pushed.clear();
            sp = c.reg(SP).wrapping_add(4);
        } else {
            stacked.extend([Some(left), Some(list), None, None]);
            sp = sp.wrapping_add(4);
        }
        cost += 3;
        di = list;
    }
    c.run(from, cost)?;
    replay_stack(c, &stacked);
    c.set_reg(SI, si);
    c.set_reg(DI, di);
    c.set_reg(CX, 0);
    c.set_reg(AX, ax);
    rects_tail(c)
}

/// The pushes and pops a stretch of [`rects_missing_at`] made, in order.
fn replay_stack(c: &mut Ctx, stacked: &[Option<u16>]) {
    for op in stacked {
        match *op {
            Some(v) => c.push(v),
            None => {
                c.pop();
            }
        }
    }
}

/// `loc_09c54` from 9C79h: the rect's bottom lowered to the voice's line
/// (`loc_0abcc`, the lip sync frame's [0DC28h] + 2), unless the voice's line
/// part [`g::NUMBER_PART`] is 81h or none plays or the speaker is 9 or 0Ch;
/// the rect's right edge 13Fh when that is not below its top. Then
/// [`rects_tail_9ca6`].
fn rects_tail(c: &mut Ctx) -> Result<(), Bail> {
    if c.sentence().number_part == 0x81 {
        c.run(0x9c79, 2)?;
        return rects_tail_9ca6(c);
    }
    c.run(0x9c79, 3)?;
    if !sound::voc_playing(c, 0x9c83)? {
        c.run(0x9c83, 1)?;
        return rects_tail_9ca6(c);
    }
    let talker = c.conversation().talker;
    if matches!(talker as u8, 9 | 0x0c) {
        c.run(0x9c83, if talker as u8 == 9 { 5 } else { 7 })?;
        c.set_reg(AX, talker);
        return c.ret();
    }
    let sync = c.word(g::LIPSYNC_TABLE);
    let line = c.word(sync.wrapping_add(2));
    let [top, bottom] = [g::DIRTY_RECT + 2, g::DIRTY_RECT + 6].map(|a| c.word(a));
    if line >= bottom {
        c.run(0x9c83, 10)?;
        c.set_reg(SI, sync);
        c.set_reg(AX, line);
        return rects_tail_9ca6(c);
    }
    let above = (line as i16) <= (top as i16);
    c.run(0x9c83, if above { 15 } else { 13 })?;
    c.set_reg(SI, sync);
    c.set_reg(AX, line);
    c.set_word(g::DIRTY_RECT + 6, line);
    if above {
        c.set_word(g::DIRTY_RECT, 0x13f);
        return c.ret();
    }
    rects_tail_9ca6(c)
}

/// From 9CA6h: for [`g::NUMBER_PART`] 80h the bottom up to 4Ch (and the
/// right edge 13Fh when that is not below the top).
fn rects_tail_9ca6(c: &mut Ctx) -> Result<(), Bail> {
    if c.sentence().number_part != 0x80 {
        c.run(0x9ca6, 3)?;
        return c.ret();
    }
    let [top, bottom] = [g::DIRTY_RECT + 2, g::DIRTY_RECT + 6].map(|a| c.word(a));
    if 0x4c >= bottom {
        c.run(0x9ca6, 6)?;
        c.set_reg(AX, 0x4c);
        return c.ret();
    }
    let below = 0x4c > (top as i16);
    c.run(0x9ca6, if below { 9 } else { 10 })?;
    c.set_reg(AX, 0x4c);
    c.set_word(g::DIRTY_RECT + 6, 0x4c);
    if !below {
        c.set_word(g::DIRTY_RECT, 0x13f);
    }
    c.ret()
}

/// `loc_099be`: with [47C3h] set, the talking heads 7 and 2Dh opened, each
/// in the other game state (`swap_game_state` around), a text step
/// between; then the text step ([`dialogue_text_step`]).
pub fn two_heads_text_step(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x99be)?;
    let mut c = Ctx::new(m);
    if c.conversation().two_heads == 0 {
        c.run(start, 2)?;
        return dialogue_text_step(c.m, 0x99da);
    }
    c.run(start, 3)?;
    c.call(entry::SWAP_GAME_STATE, 0x99c8)?;
    c.run(0x99c8, 2)?;
    open_head_resource(&mut c, who::CHANI, 0x99ce)?;
    c.run(0x99ce, 1)?;
    c.call(entry::DIALOGUE_TEXT_STEP, 0x99d1)?;
    c.run(0x99d1, 1)?;
    c.call(entry::SWAP_GAME_STATE, 0x99d4)?;
    c.run(0x99d4, 2)?;
    open_head_resource(&mut c, who::PAUL_HEAD, 0x99da)?;
    dialogue_text_step(c.m, 0x99da)
}

/// `loc_097cf`: the end of a dialogue line (lip sync stopped). With a
/// speaker ([`g::TALKER`] not FFFFh): the speaker the speaker marked talked
/// to (+0Fh bit 20h set, 4 cleared), [`g::NUMBER_PART`] 0, the dialogue box
/// closed (`loc_08c8a`). With the head held ([`g::HEAD_ANIMATION_BLOCKED`]) the panel
/// redrawn on the front buffer and its buttons ([11CAh] 0 meanwhile),
/// `loc_037f4`, `loc_0c4dd`, [11CAh] 0. Else by the line state: bit 7
/// ends the dialogue (the speaker's gauge off with bit 40h of +0Fh, then
/// [`line_end_9858`]); else the gauge, and at a Harkonnen place ([`g::HARKONNEN_PLACE`])
/// the text redrawn ([`text_redraw_9840`]), or with bit 0 of
/// the line state clear the view and head back up ([`view_back_9879`]).
pub fn line_done(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x97cf)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::LIP_SYNC_STOP, 0x97d2)?;
    if c.conversation().talker == 0xffff {
        c.run(0x97d2, 3)?;
        return c.ret();
    }
    let held = c.travel().screen_kind != 0;
    let speaker = c.conversation().speaker;
    let bits = CharacterAt(speaker).flags(&mut c);
    c.run(0x97d2, 9)?;
    c.set_reg(SI, speaker);
    let bits = (bits | 0x20) & 0xfb;
    match characters::index(speaker) {
        Some(i) => c.update_character(i, |t| t.flags = bits),
        None => CharacterAt(speaker).set_flags(&mut c, bits),
    }
    c.update_sentence(|t| (t.number_part, t.number_entry) = (0 as u8, (0u16 >> 8) as u8));
    c.call(entry::CLOSE_DIALOGUE_BOX, if held { 0x97f5 } else { 0x980f })?;
    if held {
        // The panel redrawn on the front buffer (`loc_098b2` through
        // `loc_0c097`; it reads the flags `loc_08c8a` left).
        c.run(0x97f5, 2)?;
        gfx::draw_on_front_buffer(&mut c, entry::CLOSE_DIALOGUE_TEXT, 0x97fb)?;
        c.run(0x97fb, 4)?;
        let buttons = c.travel().held;
        c.update_travel(|t| t.held = 0);
        let ax = c.reg(AX) & 0xff00 | buttons as u16;
        c.set_reg(AX, ax);
        c.push(ax);
        c.call(entry::PANEL_BUTTONS, 0x9805)?;
        c.run(0x9805, 4)?;
        let ax = c.pop();
        c.set_reg(AX, ax);
        c.update_travel(|t| t.held = ax as u8);
        c.call(entry::DRAW_FLIGHT_ROOM, 0x4ac1)?;
        c.run(0x4ac1, 1)?;
        c.call(entry::UPDATE_GAME_AREA_ON_SCREEN, 0x4ac4)?;
        c.run(0x4ac4, 2)?;
        c.update_travel(|t| t.held = 0);
        return c.ret();
    }
    let state = c.conversation().line_state;
    let speaker = c.conversation().speaker;
    let gauge = CharacterAt(speaker).flags(&mut c) & character_flag::IN_PARTY != 0;
    if state & 0x80 != 0 {
        c.run(0x980f, 6 + gauge as u32)?;
        c.set_reg(SI, speaker);
        c.set_word(g::PICTURE_FLAGS, 0);
        if gauge {
            c.call(entry::ADD_SPEAKER_GAUGE, 0x9858)?;
        }
        return line_end_9858(&mut c);
    }
    let harkonnen = c.progress().harkonnen_place != 0;
    c.run(0x980f, if harkonnen { 10 } else { 8 })?;
    c.set_reg(SI, speaker);
    if harkonnen {
        // The gauge's or `loc_09655`'s return comes back to the text
        // redraw.
        c.set_reg(AX, 0x9840);
        c.push(0x9840);
    }
    if gauge {
        if !harkonnen {
            return add_speaker_gauge(c.m, 0x9673);
        }
        c.pop();
        c.call(entry::ADD_SPEAKER_GAUGE, 0x9840)?;
        return text_redraw_9840(&mut c);
    }
    c.call(entry::DROP_SPEAKER_GAUGE, 0x9831)?;
    let harkonnen_now = c.progress().harkonnen_place != 0;
    let keep_view = c.conversation().line_state & 1 != 0;
    if harkonnen_now || keep_view {
        c.run(0x9831, if harkonnen_now { 3 } else { 5 })?;
        if !harkonnen {
            return c.ret();
        }
        c.pop();
        return text_redraw_9840(&mut c);
    }
    if harkonnen {
        // To the view with 9840h still pushed: left to the original.
        c.m.cpu.ip = 0x9831;
        return Err(Bail);
    }
    c.run(0x9831, 4)?;
    view_back_9879(&mut c)
}


/// `loc_09840`: the text dropped, the game area to the screen,
/// `loc_0c4dd`.
fn text_redraw_9840(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x9840, 1)?;
    c.call(entry::DROP_DIALOGUE_TEXT, 0x9843)?;
    c.run(0x9843, 1)?;
    c.call(entry::COPY_GAME_AREA_TO_SCREEN_FB2_TO_FB1, 0x9846)?;
    c.run(0x9846, 1)?;
    super::draw::update_game_area_on_screen(c.m, 0xc4dd)
}

/// From 9858h: the dialogue state cleared (the kept head sprites, the
/// box, the text's flags but bits 6 and 7, [47C8h], bit 7 of
/// the line state) and its text dropped; from stage 64h to 73h the scene
/// redrawn on the front buffer (`loc_037b2` through `loc_0c097`),
/// `loc_036d3` and a wait of C8h, again; else the view back
/// ([`view_back_9879`]).
fn line_end_9858(c: &mut Ctx) -> Result<(), Bail> {
    for _ in 0..100 {
        c.run(0x9858, 7)?;
        c.set_reg(AX, 0);
        c.set_word(HEAD_SPRITES_KEPT, 0);
        c.update_text_box(|t| t.shown = 0);
        let flags = c.dialogue_text().flags;
        c.update_dialogue_text(|t| t.flags = flags & 0x3f);
        c.update_dialogue_text(|t| t.shown = 0);
        let state = c.conversation().line_state;
        c.update_conversation(|t| t.line_state = state & 0x7f);
        c.call(entry::DROP_DIALOGUE_TEXT, 0x9870)?;
        let stage = c.progress().talk_reason.wrapping_sub(0x64);
        if stage >= 0x10 {
            c.run(0x9870, 4)?;
            c.set_reg8(r8::AL, stage);
            return view_back_9879(c);
        }
        c.run(0x9870, 6)?;
        c.set_reg8(r8::AL, stage);
        c.cmp(B, stage as u16, 0x10); // `loc_0c097` reads the flags
        gfx::draw_on_front_buffer(c, entry::DRAW_ROOM, 0x989e)?;
        c.run(0x989e, 1)?;
        c.call(entry::HANDLE_FLAG_23, 0x98a1)?;
        c.run(0x98a1, 2)?;
        files::wait_ticks_with_tasks(c, 0xc8, 0x98a7)?;
        c.run(0x98a7, 2)?;
        c.set_word(g::PICTURE_FLAGS, 0);
    }
    c.m.cpu.ip = 0x9858;
    Err(Bail)
}

/// From 9879h: the view back: `loc_02efb`, with the head not held
/// `reset_dialogue_then_set_up_place`, `loc_037b2`, the buffers and palette, `gfx_call_25`,
/// `loc_0c4dd`, the head up.
fn view_back_9879(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x9879, 1)?;
    c.call(entry::BUILD_ACTION_LIST, 0x987c)?;
    let held = c.travel().screen_kind != 0;
    c.run(0x987c, 3)?;
    if !held {
        c.call(entry::RESET_DIALOGUE_THEN_SET_UP_PLACE, 0x9886)?;
        c.run(0x9886, 1)?;
    }
    c.call(entry::DRAW_ROOM, 0x9889)?;
    for (at, to) in [(0x9889u16, 0xc412u16), (0x988c, 0xc0f4), (0x988f, 0x1834), (0x9892, 0xc4dd)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    c.run(0x9895, 1)?;
    super::ui::ui_head_animate_up(c.m, 0x17e6)
}

/// `loc_09f9e`: say the first usable entry of the dialogue list SI (4
/// bytes each, FFFFh ends it: CF): one not yet said (bit 7 of its flags,
/// unless bit 6 or it matches the mask (the mode)) whose condition holds
/// (`evaluate_condition_ax`, condition id from bytes 1 and 2). Its flags
/// word goes to [`g::ENTRY_FLAGS`] and its phrase (word 2, bytes swapped, low
/// 10 bits + 800h) is shown: through the text buffer (a phrase starting
/// with a code of 80h or more cuts the buffer back one entry) or directly
/// ([`show_phrase`], not with [0C6h]). Then `loc_0c85b`; unless a phrase
/// runs (`phrase_resume`) its action (low 4 bits: the table at
/// CS:A107h), for bits 0Ch the entry noted in the CS list [`NOTED`], the
/// entry marked said, [19h] FFh, and SI past it (FFFFh when
/// `last_entry` was set). Outside the map views for a speaker below
/// 10h: the portrait brought (before the phrase) and the scene redrawn,
/// `loc_02ebf` with [4774h], and with no [0EAh] above 0 the voice started
/// and the hook [`g::DIALOGUE_ENTRY_HOOK`] (reset to F66h) run. [`g::TALK_MODE`] =
/// [28E8h] unless [0FBh] is negative. CF clear.
pub fn say_dialogue_entry(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x9f9e, "dialogue step", |w, r| { let _ = &r; super::native_script::say_entry_check(w, r.si) }, say_dialogue_entry_frame)
}

fn say_dialogue_entry_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    
    entered(start, 0x9f9e)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let list = c.reg(SI);
    c.update_phrase(|t| t.part = list);
    c.call(entry::SPEAKER_MOOD, 0x9fa5)?;
    c.run(0x9fa5, 1)?;
    c.update_conversation(|t| t.append_at = TEXT_BUFFER);
    // The first entry to say.
    let mut found = false;
    for _ in 0..4000 {
        let entry = c.reg(SI);
        let head = c.word(entry);
        if head == 0xffff {
            c.run(0x9fab, 5)?;
            c.set_reg(AX, head);
            return c.ret_cf(true);
        }
        let [flags, condition] = head.to_le_bytes();
        let mask = c.conversation().mode;
        let said_once = flags & 0x80 != 0 && flags & 0x40 == 0;
        let tests = if flags & 0x80 == 0 { 0 } else if flags & 0x40 != 0 { 2 } else { 4 };
        if said_once && flags & mask != 0 {
            c.run(0x9fab, 5 + tests + 2)?;
            c.set_reg(AX, head & 0xff00 | (flags & mask) as u16);
            c.set_reg(SI, entry.wrapping_add(4));
            continue;
        }
        let high = c.byte(entry.wrapping_add(2)).rotate_left(2) & 3;
        c.run(0x9fab, 5 + tests + 7)?;
        c.push(entry);
        c.set_reg(AX, (high as u16) << 8 | condition as u16);
        let holds = resources::condition_holds(&mut c, 0x9fd0)?;
        c.run(0x9fd0, if holds { 2 } else { 4 })?;
        let entry = c.pop();
        if holds {
            c.set_reg(SI, entry);
            found = true;
            break;
        }
        c.set_reg(SI, entry.wrapping_add(4));
    }
    if !found {
        c.m.cpu.ip = 0x9fab;
        return Err(Bail);
    }
    // The portrait first, outside the map views.
    let map_view = c.map_view().mode != 0;
    let talker = c.conversation().talker;
    if map_view {
        c.run(0x9fd8, 2)?;
    } else if talker >= 0x10 {
        c.run(0x9fd8, 5)?;
        c.set_reg(AX, talker);
    } else {
        c.run(0x9fd8, 8)?;
        c.set_reg(AX, talker);
        let entry = c.reg(SI);
        c.push(entry);
        c.push(talker);
        c.call(entry::MAP_MODE_2_RECORD, 0x9fec)?;
        c.run(0x9fec, 1)?;
        c.call(0x1803, 0x9fef)?;
        c.run(0x9fef, 1)?;
        c.call(entry::BRING_PORTRAIT, 0x9ff2)?;
        c.run(0x9ff2, 2)?;
        let talker = c.pop();
        c.set_reg(AX, talker);
        c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x9ff6)?;
        c.run(0x9ff6, 1)?;
        let entry = c.pop();
        c.set_reg(SI, entry);
    }
    // The phrase.
    let entry = c.reg(SI);
    let append = c.conversation().append_at;
    let entry_flags = c.word(entry);
    let phrase = c.word(entry.wrapping_add(2)).swap_bytes() & 0x3ff | 0x800;
    c.run(0x9ff7, 10)?;
    c.push(entry);
    c.update_sentence(|t| t.entry_flags = entry_flags);
    c.set_reg(SI, entry.wrapping_add(4));
    c.set_reg(AX, phrase);
    c.set_reg(DI, append);
    if append != TEXT_BUFFER {
        c.run(0xa00f, 2)?;
        let at = text::string_ptr(&mut c, phrase, 0xa014)?;
        if c.byte_in(ES, at) >= 0x80 {
            // A code first: the buffer cut back one entry.
            c.run(0xa014, 7)?;
            let entry = c.pop().wrapping_sub(4);
            c.set_reg(AX, entry);
            c.push(entry);
            let di = c.reg(DI);
            c.set_byte(di.wrapping_sub(1), 0xff);
        } else {
            c.run(0xa014, 3)?;
            c.call(entry::EXPAND_PHRASE, 0xa029)?;
            c.run(0xa029, 1)?;
            c.call(entry::FORMAT_INTERPOLATED_STRING, 0xa02c)?;
        }
        c.run(0xa02c, 2)?;
        lay_out_text(&mut c, TEXT_BUFFER, 0xa032)?;
        c.run(0xa032, 1)?;
    } else {
        let book = c.economy().book != 0;
        c.run(0xa034, if book { 2 } else { 3 })?;
        if !book {
            c.call(entry::SHOW_PHRASE, 0xa03e)?;
        }
    }
    c.run(0xa03e, 1)?;
    let entry = c.pop();
    c.set_reg(SI, entry);
    entry_said_a03f(&mut c)
}

/// [`say_dialogue_entry`] called: whether an entry of the dialogue list was said.
pub(super) fn entry_said(c: &mut Ctx, ret: u16) -> Result<bool, Bail> {
    Ok(!c.call_cf(0x9f9e, ret)?)
}

/// From A03Fh (`say_dialogue_entry`'s end, which `loc_0a03f` jumps to):
/// `loc_0c85b`; unless a phrase runs the entry's action and marks; the
/// scene and the voice; [`g::TALK_MODE`]; CF clear.
pub(super) fn entry_said_a03f(c: &mut Ctx) -> Result<(), Bail> {
    use pc::cpu::{CF, CS};
    c.run(0xa03f, 1)?;
    c.call(entry::SCHEDULE_HEAD_ZOOM, 0xa042)?;
    // The entry's action and marks, unless a phrase runs.
    if c.conversation().phrase_resume[0] != 0 {
        c.run(0xa042, 2)?;
    } else {
        let entry = c.reg(SI);
        let action = c.byte(entry) & 0x0f;
        c.run(0xa042, if action != 0 { 12 } else { 5 })?;
        c.set_reg8(r8::AL, action);
        if action != 0 {
            c.push(entry);
            let offset = (action as u16 - 1) * 2;
            c.set_reg(AX, offset);
            // The action's flags are those of `add bx, ax` (an indirect
            // call: its target could read them).
            let at = c.add(W, 0xa107, offset);
            c.set_reg(BX, at);
            let handler = c.word_in(CS, at);
            c.call(handler, 0xa05d)?;
            c.run(0xa05d, 1)?;
            let entry = c.pop();
            c.set_reg(SI, entry);
        }
        let entry = c.reg(SI);
        let kind = c.byte(entry.wrapping_add(2)) & 0x0c;
        let flags = c.byte(entry);
        let note = kind != 0 && flags & 0x80 == 0;
        let last = c.conversation().last_entry;
        let tests = if kind == 0 { 0 } else if flags & 0x80 != 0 { 2 } else { 15 };
        c.run(0xa05e, 3 + tests + 7 + (last != 0) as u32)?;
        c.set_reg8(r8::AL, kind);
        if note {
            // Noted in the CS list: the entry's number, the speaker in
            // bits 11 to 15.
            let talker = (c.conversation().talker as u8) << 3;
            c.set_reg8(r8::BL, talker);
            let number = entry.wrapping_sub(DIALOGUES) >> 2 | (talker as u16) << 8;
            c.set_reg(AX, number);
            super::book::own(c);
            let noted = c.word(NOTED);
            c.set_reg(BP, noted);
            c.set_word_in(CS, noted, number);
            c.set_word_in(CS, noted.wrapping_add(2), 0);
            c.set_word(NOTED, noted.wrapping_add(2));
        }
        c.update_progress(|t| t.speaker_said_line = 0xff);
        c.set_byte(entry, flags | 0x80);
        c.set_reg(SI, entry.wrapping_add(4));
        c.update_conversation(|t| t.last_entry = 0);
        c.set_reg8(r8::AL, last);
        if last != 0 {
            c.set_reg(SI, 0xffff);
        }
    }
    // Outside the map views: the scene and the voice.
    let map_view = c.map_view().mode != 0;
    if map_view || c.conversation().talker >= 0x10 {
        c.run(0xa0aa, if map_view { 2 } else { 4 })?;
    } else {
        c.run(0xa0aa, 6)?;
        let entry = c.reg(SI);
        c.push(entry);
        c.call(entry::REDRAW_DIALOGUE_SCENE, 0xa0bc)?;
        let redraw = c.sequence().playing != 0;
        c.run(0xa0bc, if redraw { 5 } else { 3 })?;
        let entry = c.pop();
        c.set_reg(SI, entry);
        if redraw {
            c.push(entry);
            c.call(entry::INSTALL_CURRENT_UI_LIST, 0xa0c8)?;
            c.run(0xa0c8, 1)?;
            let entry = c.pop();
            c.set_reg(SI, entry);
        }
        let quiet = (c.situation().event_kind as i8) > 0;
        c.run(0xa0c9, if quiet { 2 } else { 3 })?;
        if !quiet {
            c.call(entry::SAVE_REGS, 0xa0d3)?;
            c.run(0xa0d3, 1)?;
            c.call(entry::START_TEXT_VOICE, 0xa0d6)?;
            c.run(0xa0d6, 3)?;
            let hook = c.word(g::DIALOGUE_ENTRY_HOOK);
            c.set_word(g::DIALOGUE_ENTRY_HOOK, 0xf66);
            c.set_reg(AX, hook);
            c.call(hook, 0xa0df)?;
            c.run(0xa0df, 1)?;
            c.call(entry::RESTORE_REGS, 0xa0e2)?;
        }
    }
    let map_ui = c.situation().map_interface;
    c.run(0xa0e2, if map_ui & 0x80 != 0 { 4 } else { 6 })?;
    if map_ui & 0x80 == 0 {
        let screen = c.byte(g::TALK_MODE_SAVED);
        c.set_reg8(r8::AL, screen);
        c.set_byte(g::TALK_MODE, screen);
    }
    c.cmp(B, map_ui as u16, 0); // the exit's flags
    c.set_flag(CF, false);
    c.ret()
}

/// The text buffer a dialogue's phrases are put together in.
const TEXT_BUFFER: u16 = 0xa6b0;
/// The next free word of the noted entries' list (in CS).
const NOTED: u16 = 0x11bd;

/// `loc_09761`: the speaker AX ([`g::TALKER`]; 0Eh describes the troop
/// [4756h] first) starts its dialogue: its list (entry 8 · AX + 7 of
/// the table [`PHRASES`]), the text set up, the mask (the mode) 80h, then
/// the first entry said ([`say_dialogue_entry`]).
pub fn start_speaker_dialogue(m: &mut Machine, start: u16) -> Result<(), Bail> {
    super::world::checked(m, start, 0x9761, "speaker dialogue", |w, r| { let _ = &r; super::native_script::speaker_dialogue(w, r.ax) }, start_speaker_dialogue_frame)
}

fn start_speaker_dialogue_frame(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9761)?;
    let mut c = Ctx::new(m);
    let talker = c.reg(AX);
    let troop = talker as u8 == 0x0e;
    c.run(start, if troop { 5 } else { 3 })?;
    c.update_conversation(|t| t.talker = talker);
    let talker = if troop {
        let troop = c.word(g::CHARACTER_14_TROOP);
        story::tell_about_troop(&mut c, troop, 0x976f)?;
        c.run(0x976f, 1)?;
        c.set_reg(AX, 0x0e);
        0x0e
    } else {
        talker
    };
    let group = talker << 3 | 7;
    let list = c.word(PHRASES.wrapping_add(group << 1));
    c.run(0x9772, 8)?;
    c.set_reg(AX, group);
    c.set_reg(SI, list);
    c.call(entry::SPEAKER_TEXT_SETUP, 0x9786)?;
    c.run(0x9786, 2)?;
    c.update_conversation(|t| t.mode = 0x80);
    say_dialogue_entry(c.m, 0x9f9e)
}

/// `sub_9468`: the dialogue's next line, unless the cursor's UI is the
/// list 1FFEh (`loc_0d41b`; CF clear then): see [`next_line_from_9472`].
pub fn next_dialogue_line(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9468)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    let ui = cursor::current_ui_list(&mut c, 0x946b)?;
    if ui == 0x1ffe {
        c.run(0x946b, 3)?;
        c.set_flag(pc::cpu::CF, false); // its callers read CF alone
        return c.ret();
    }
    c.run(0x946b, 2)?;
    next_line_from_9472(&mut c)
}

/// `sub_9468` from 9472h: the text set up, [226Dh] 0Ah, [1Bh] 0; from
/// the pending list `pending` (else entry (the group) of the table
/// [`PHRASES`]) the first sayable entry ([`say_dialogue_entry`]; the
/// speaker's number told first), the list kept in `pending` and the
/// panel faded; when a list runs out the next of its group of 4
/// ((the group) up); with none left the screen left (speaker 0Dh: from the
/// group of 8 again, mask 20h). A phrase cut short goes on instead
/// ([`phrase_goes_on`]).
pub(super) fn next_line_from_9472(c: &mut Ctx) -> Result<(), Bail> {
    
    c.run(0x9472, 1)?;
    c.call(entry::SPEAKER_TEXT_SETUP, 0x9475)?;
    let [resume, segment] = c.conversation().phrase_resume;
    if resume != 0 {
        return phrase_goes_on(c, resume, segment);
    }
    let pending = c.conversation().pending;
    c.run(0x9475, if pending == 0 { 8 } else { 7 })?;
    c.set_byte(g::BOOK_BOX_WORD_8, 0x0a);
    c.update_progress(|t| t.requests = 0);
    c.set_reg(SI, pending);
    // From a group's number (9492h) or a list (949Ah).
    let mut list = pending != 0;
    if !list {
        let group = c.conversation().group;
        c.set_reg(SI, group);
    }
    for _ in 0..1000 {
        if !list {
            let group = c.reg(SI);
            let first = c.word(PHRASES.wrapping_add(group << 1));
            c.run(0x9492, 3)?;
            c.set_reg(AX, group);
            c.set_reg(SI, first);
        }
        list = false;
        let at = c.reg(SI);
        c.run(0x949a, if at != 0xffff { 3 } else { 2 })?;
        if at != 0xffff {
            c.call(entry::SPEAK_NUMBER_PART, 0x94a2)?;
            c.run(0x94a2, 1)?;
            let entry_said = entry_said(c, 0x94a5)?;
            let next = c.reg(SI);
            if entry_said {
                c.run(0x94a5, 3)?;
                c.update_conversation(|t| t.pending = next);
                return fade_panel_tail(c.m);
            }
            // The list ran out: the next of its group of 4.
            let group = c.conversation().group.wrapping_add(1);
            c.run(0x94a5, 8)?;
            c.update_conversation(|t| t.pending = next);
            c.update_conversation(|t| t.group = group);
            c.set_reg(SI, group);
            c.set_reg(AX, group & 3);
            if group & 3 != 0 {
                continue;
            }
        }
        // 94B9h: the group ran out.
        if c.conversation().talker != who::SMUGGLER {
            c.run(0x94b9, 3)?;
            return super::screens::leave_and_fade(c.m, 0xd2e2);
        }
        let at = c.reg(SI);
        let group = if at == 0xffff { c.conversation().group } else { at } & 0xfff8;
        c.run(0x94b9, 8 + (at == 0xffff) as u32)?;
        c.set_reg(SI, group);
        c.update_conversation(|t| t.group = group);
        c.update_conversation(|t| t.mode = 0x20);
    }
    c.m.cpu.ip = 0x9492;
    Err(Bail)
}


/// 94DDh: the phrase cut short, at `segment`:`resume`, shown on from there
/// ([`format_and_show`]) with the next part of its voice, the entry's
/// effects ([`super::tails::apply_dialogue_line`]), then as any entry said.
fn phrase_goes_on(c: &mut Ctx, resume: u16, segment: u16) -> Result<(), Bail> {
    c.run(0x9475, 4 + 2)?;
    c.set_byte(g::BOOK_BOX_WORD_8, 0x0a);
    c.update_progress(|t| t.requests = 0);
    c.set_reg(SI, resume);
    c.set_sreg(DS, segment);
    c.call(entry::FORMAT_AND_SHOW, 0x94e4)?;
    c.run(0x94e4, 3)?;
    let pending = c.conversation().pending;
    c.set_reg(SI, pending);
    let voice = c.word(g::VOICE_PHRASE);
    c.set_word(g::VOICE_PHRASE, voice.wrapping_add(0x1000));
    let over = c.call_cf(0xa03f, 0x94f1)?;
    if over {
        // Not met: it leaves CF clear.
        c.m.cpu.ip = 0x94f1;
        return Err(Bail);
    }
    c.run(0x94f1, 1 + 3)?;
    let next = c.reg(SI);
    c.update_conversation(|t| t.pending = next);
    if c.conversation().phrase_resume[0] == 0 && super::world::checking() {
        super::world::phrase_over(c.m);
    }
    fade_panel_tail(c.m)
}

/// `jmp loc_0d280` from 94DAh.
fn fade_panel_tail(m: &mut Machine) -> Result<(), Bail> {
    super::screens::fade_panel(m, 0xd280)
}

/// `sub_945b`: with a box shown ([`g::BOX_SHOWN`]) the next line
/// ([`next_dialogue_line`]); else the speaker [`g::TALKER`] started afresh
/// ([`phrase_93aa`]).
pub fn dialogue_line(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x945b)?;
    let mut c = Ctx::new(m);
    if c.text_box().shown != 0 {
        c.run(start, 2)?;
        return next_dialogue_line(c.m, 0x9468);
    }
    let talker = c.conversation().talker;
    c.run(start, 4)?;
    c.set_reg(AX, talker);
    phrase_93aa(&mut c)
}

/// `loc_09f8b`: [`say_dialogue_entry`] with the mask [47C2h] 20h
/// meanwhile.
pub fn say_entry_mask_20(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9f8b)?;
    let mut c = Ctx::new(m);
    c.run(start, 3)?;
    let v = c.conversation().mode_word();
    c.push(v);
    c.update_conversation(|t| t.mode = 0x20);
    c.call(entry::SAY_DIALOGUE_ENTRY, 0x9f97)?;
    c.run(0x9f97, 2)?;
    let v = c.pop();
    c.update_conversation(|t| t.set_mode_word(v));
    c.ret()
}

/// `loc_0b039`: the book page for the entry at CS:[[`g::BOOK_POSITION`]]: [0C6h]
/// bits 1, 2 cleared; into the text buffer (`append_at`) the heading
/// (`find_chapter_video` code's top 5 bits + F3h) and the entry's phrase (its
/// record at AA7Ah + 4 · low 11 bits, kept in [477Ch]); the text ended
/// and shown, its frame (2408h), the portrait; a mark (sprite 4 of 32h)
/// when the text ends above 8Ah; except on the first page (AAh) the
/// heading phrase 103h + bits 2..3 of the record; the page number
/// ((entry - AAh) / 2 + 1, a leading 0 blank) at (132h, 3) in colour
/// 53h; and with [243Eh] the icons 2412h at it - 0Bh ([1C30h] 80h, else
/// 0).
pub fn book_page(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::CS;
    entered(start, 0xb039)?;
    let mut c = Ctx::new(m);
    let mode = c.economy().book;
    let page = c.word(g::BOOK_POSITION);
    let entry = c.word_in(CS, page);
    c.run(start, 8)?;
    c.update_economy(|t| t.book = mode & 0xf9);
    c.update_conversation(|t| t.append_at = TEXT_BUFFER);
    c.push(TEXT_BUFFER);
    c.set_reg(SI, entry);
    c.set_reg(AX, entry);
    c.call(entry::FIND_CHAPTER_VIDEO, 0xb052)?;
    // The heading: phrase F3h + the top 5 bits of the code found.
    c.run(0xb052, 7)?;
    let heading = (c.reg(AX) >> 11) + 0xf3;
    c.set_reg(AX, heading);
    c.call(entry::APPEND_PHRASE, 0xb062)?;
    // The entry's phrase.
    let entry = c.reg(SI);
    let record = (entry & 0x7ff) << 2;
    let record = record.wrapping_add(0xaa7a);
    let phrase = c.word(record);
    c.run(0xb062, 12)?;
    c.update_phrase(|t| t.part = record);
    let buffer = c.pop();
    c.set_reg(SI, buffer);
    c.push(phrase);
    let phrase = phrase.swap_bytes();
    c.set_reg(AX, phrase & 0xff | (phrase >> 8 & 3 | 8) << 8);
    c.call(entry::APPEND_PHRASE, 0xb080)?;
    let end = c.conversation().append_at;
    c.run(0xb080, 3)?;
    c.set_reg(DI, end);
    c.set_byte(end.wrapping_sub(1), 0xff);
    c.call(entry::TEXT_8B11_UNLESS_COMMAND, 0xb08b)?;
    c.run(0xb08b, 2)?;
    gfx::outline_rect(&mut c, 0x2408, 0xb091)?;
    c.run(0xb091, 1)?;
    c.call(entry::UI_DRAW_HEAD_AND_SHOULDERS, 0xb094)?;
    // The mark, when the text ends high enough.
    let text_end = c.font_pen().at[1];
    let middle = (0x8cu16.wrapping_sub(text_end) >> 1).wrapping_add(text_end);
    let mark = middle < 0x8a;
    c.run(0xb094, if mark { 10 } else { 7 })?;
    c.set_reg(AX, text_end);
    c.set_reg(BX, middle);
    if mark {
        c.set_reg(DX, 0x93);
        resources::open_resource(&mut c, 0x32, 0xb0af)?;
        c.run(0xb0af, 2)?;
        c.set_reg(AX, 4);
        c.call(entry::DRAW_SPRITE_CLOBBERING_BX_DX, 0xb0b5)?;
    }
    // The heading phrase, but on the first page.
    let first = c.word(g::BOOK_POSITION) == 0xaa;
    c.run(0xb0b5, if first { 3 } else { 11 })?;
    let record = c.pop();
    c.set_reg(AX, record);
    if !first {
        let string = ((record & 0x0c) >> 2) + 0x103;
        text::draw_string_at(&mut c, string, 0xfa, 0x8b, 0x64, 0xb0d4)?;
    }
    c.run(0xb0d4, 3)?;
    video::set_draw_position(&mut c, 0x132, 3, 0xb0dd)?;
    // The page number, two digits (a leading 0 blank).
    let number = ((c.word(g::BOOK_POSITION).wrapping_sub(0xaa) >> 1).wrapping_add(1)) as u8;
    let (tens, units) = (number / 10, number % 10);
    c.run(0xb0dd, if tens == 0 { 13 } else { 12 })?;
    c.set_word(super::globals::TEXT_COLOUR, 0x53);
    let tens = if tens == 0 { b' ' } else { b'0' + tens };
    let digits = u16::from_le_bytes([tens, b'0' + units]);
    c.set_reg(AX, digits);
    c.push(digits);
    c.call(entry::SMALL_FONT_GLYPH, 0xb0fd)?;
    c.run(0xb0fd, 3)?;
    let digits = c.pop();
    c.set_reg(AX, digits & 0xff00 | digits >> 8);
    c.call(entry::SMALL_FONT_GLYPH, 0xb103)?;
    // The icons.
    let icons = c.word(g::CHAPTER_VIDEO);
    c.run(0xb103, if icons != 0 { 11 } else { 5 })?;
    c.set_byte(g::BOOK_VIDEO_BUTTON_FLAGS, 0);
    c.set_reg(AX, icons);
    if icons == 0 {
        c.set_flag(CF, false); // the exit's flags
        return c.ret();
    }
    c.set_byte(g::BOOK_VIDEO_BUTTON_FLAGS, 0x80);
    c.set_reg(SI, 0x2412);
    let x = icons.wrapping_sub(0x0b);
    c.set_reg(AX, x);
    for at in [0x2412u16, 0x2418, 0x241e] {
        c.set_word(at, x);
    }
    c.call(entry::DRAW_ICONS_LIST_AT_SI, 0xb125)?;
    c.run(0xb125, 1)?;
    c.ret()
}


/// `loc_08ccd`: the text box for the phrase SI: [4799h] 9, colour F0h,
/// then the box (BP, on the stack segment) and its margins
/// (the text box's margins: left, right, top, bottom) by the situation: the map
/// views 2244h (the troop's description `loc_079ee` first unless
/// [46EFh]); no speaker 224Ch; the book ([0C6h]) 2265h in colour 64h
/// (`loc_0d082`); in the intro ([227Dh]) 2275h in colour 6, no margins;
/// without [`g::TALK_MODE`] 223Ch in colour 0Fh ([4799h] 1); else the
/// first of the 3 boxes from 2224h whose height takes the broken lines
/// (`break_lines`, [`LINES`] lines of 0Ah plus the margins), a smaller
/// one kept by a coin toss, and with none fitting the last one, its top
/// and bottom margins dropped, returned with its lines unbroken again
/// (AX the old bottom margin). Else the lines broken for the box's width
/// less the margins ([`box_8ddb`]). CF clear.
pub fn text_box_for(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x8ccd)?;
    let mut c = Ctx::new(m);
    let map_view = c.map_view().mode != 0;
    let talker = c.conversation().talker;
    let book = c.economy().book != 0;
    let intro = c.byte(g::CINEMATIC) != 0;
    let screen = c.byte(g::TALK_MODE) != 0;
    if map_view {
        let described = c.map_selection().selected != 0;
        c.run(start, if described { 6 } else { 7 })?;
        text_defaults(&mut c);
        if !described {
            c.call(entry::SAVE_REGS, 0x8ce9)?;
            c.run(0x8ce9, 3)?;
            let es = c.sreg(ES);
            c.push(es);
            let troop = c.map_selection().shown;
            c.set_reg(SI, troop);
            c.call(entry::OPEN_PLACE_PANEL, 0x8cf1)?;
            c.run(0x8cf1, 2)?;
            let es = c.pop();
            c.set_sreg(ES, es);
            c.call(entry::RESTORE_REGS, 0x8cf5)?;
        }
        c.run(0x8cf5, 2)?;
        c.set_reg(BP, g::MAP_BOX);
        return box_8ddb(&mut c);
    }
    if talker == 0xffff {
        c.run(start, 15)?;
        text_defaults(&mut c);
        margins(&mut c, [0x48, 0x10, 8, 8]);
        c.set_reg(BP, 0x224c);
        return box_8ddb(&mut c);
    }
    if book {
        c.run(start, 18)?;
        text_defaults(&mut c);
        c.set_reg(BP, 0x2265);
        margins(&mut c, [0x3c, 0x32, 0x0a, 0x0a]);
        c.set_byte(super::globals::TEXT_COLOUR, 0x64);
        c.call(entry::FONT_SELECT_TALL_FONT_WITH_SPRITES, 0x8d40)?;
        c.run(0x8d40, 1)?;
        return box_8ddb(&mut c);
    }
    if intro {
        c.run(start, 18)?;
        text_defaults(&mut c);
        c.set_byte(super::globals::TEXT_COLOUR, 6);
        c.set_reg(BP, 0x2275);
        c.set_reg(AX, 0);
        c.update_text_box(|t| t.margins = [0; 4]);
        return box_8ddb(&mut c);
    }
    if !screen {
        c.run(start, 23)?;
        text_defaults(&mut c);
        c.update_text_box(|t| t.style = 1);
        c.set_byte(super::globals::TEXT_COLOUR, 0x0f);
        c.set_reg(BP, 0x223c);
        c.set_reg(AX, 0x10);
        c.update_text_box(|t| t.margins = [0x10, 0x10, 1, 0]);
        return box_8ddb(&mut c);
    }
    // The first of the 3 boxes the lines fit in.
    c.run(start, 14)?;
    text_defaults(&mut c);
    let mut frame = 0x2224u16;
    c.set_reg(BP, frame);
    c.set_reg(CX, 3);
    loop {
        c.run(0x8d90, 7)?;
        width_478f(&mut c, frame);
        let (text, left) = (c.reg(SI), c.reg(CX));
        c.push(text);
        c.push(left);
        c.call(entry::BREAK_LINES, 0x8da3)?;
        let lines = c.byte(LINES);
        let [_, _, top, bottom] = c.text_box().margins;
        let need = (lines as u16 * 10).wrapping_add(top).wrapping_add(bottom);
        let fits = need < c.word_in(SS, frame.wrapping_add(6));
        let left = c.word_in(SS, c.reg(SP)).wrapping_sub(1);
        let last = !fits && left == 0;
        c.run(0x8da3, 9 + if fits { 1 } else { 2 } + if last { 6 } else { 0 })?;
        c.pop();
        c.pop();
        c.set_reg(SI, text);
        c.set_reg(CX, left);
        c.set_reg(AX, need);
        if fits {
            // Kept, unless it's the largest and a coin toss says the next.
            // (`dec cx`'s ZF stays exact: a stop at 8DCEh resumes the
            // original at its `je`.)
            c.dec(W, left.wrapping_add(1));
            c.run(0x8dce, 3)?;
            if left == 0 {
                c.set_flag(pc::cpu::CF, false); // the exit's flags (`clc`)
                return c.ret();
            }
            if math::rand_masked_zero(&mut c, 1, 0x8dd6)? {
                c.run(0x8dd6, 3)?;
                c.set_flag(pc::cpu::CF, false); // the exit's flags (`clc`)
                return c.ret();
            }
            c.run(0x8dd6, 2)?;
            c.set_reg(BP, frame.wrapping_add(8));
            return box_8ddb(&mut c);
        }
        if last {
            c.update_text_box(|t| t.margins[2..].fill(0));
            c.set_reg(AX, bottom);
            c.set_reg(BP, frame);
            c.set_flag(pc::cpu::CF, false); // `or`: its callers read CF alone
            return c.ret();
        }
        frame = frame.wrapping_add(8);
        c.set_reg(BP, frame);
    }
}

/// The first two steps of [`text_box_for`]: [4799h] 9, the text colour
/// F0h.
fn text_defaults(c: &mut Ctx) {
    c.update_text_box(|t| t.style = 9);
    c.set_word(super::globals::TEXT_COLOUR, 0xf0);
}

/// The margins set as the original does (`mov ax, left`, then `mov al`
/// for each of the others: AH stays 0; the last two are the same).
fn margins(c: &mut Ctx, values: [u16; 4]) {
    c.update_text_box(|t| t.margins = values);
    c.set_reg(AX, values[3]);
}

/// The width for the box BP less the margins into [478Fh].
fn width_478f(c: &mut Ctx, frame: u16) {
    let width = c.word_in(SS, frame.wrapping_add(4));
    let [left, right, ..] = c.text_box().margins;
    let inner = width.wrapping_sub(left).wrapping_sub(right);
    c.set_reg(AX, inner);
    c.update_text_box(|t| t.width = inner);
}

/// From 8DDBh: the lines broken for the box BP ([`break_lines`] with its
/// inner width); CF clear.
fn box_8ddb(c: &mut Ctx) -> Result<(), Bail> {
    let frame = c.reg(BP);
    c.run(0x8ddb, 6)?;
    width_478f(c, frame);
    let text = c.reg(SI);
    c.push(text);
    c.call(entry::BREAK_LINES, 0x8ded)?;
    c.run(0x8ded, 3)?;
    let text = c.pop();
    c.set_reg(SI, text);
    c.set_flag(pc::cpu::CF, false); // the exit's flags (`clc`)
    c.ret()
}

/// `setup_lip_sync_data_from_current`: [`setup_lip_sync_data_from_sprite_sheet`]
/// for the speaker [`g::TALKER`], if any.
pub fn setup_lip_sync_data_from_current(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9197)?;
    let mut c = Ctx::new(m);
    let talker = c.conversation().talker;
    if talker == 0xffff {
        c.run(start, 4)?;
        c.set_reg(AX, talker);
        return c.ret();
    }
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    c.run(start, 3)?;
    c.set_reg(AX, talker);
    lip_sync_setup_at(&mut c)
}

/// `setup_lip_sync_data_from_sprite_sheet`: the talking head for the
/// speaker AX ([0F0h] 0, 0Ah for 0Ch with bit 10h of [10A7h]): its
/// sentence set (`pick_sentence`); a new head ([22A6h]) closes the text
/// first and opens its resource ([`open_talking_head_resource`]), its
/// text width (22A8h table) into the three boxes 2224h.., the speaker
/// box 1BF0h from the sheet's first sprite, and the lip sync tables
/// ([47CCh], [47CAh], [47D2h]). Bails with DF set.
pub fn setup_lip_sync_data_from_sprite_sheet(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x91a0)?;
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    lip_sync_setup_at(&mut c)
}

/// From 91A0h: the head for the speaker AX (see
/// [`setup_lip_sync_data_from_sprite_sheet`]).
fn lip_sync_setup_at(c: &mut Ctx) -> Result<(), Bail> {
    use super::globals::SPRITE_SHEET;
    let talker = c.reg(AX);
    let alt = talker == who::HARKONNEN && c.character(who::HARKONNEN as usize).flags & 0x10 != 0;
    c.run(0x91a0, if talker != who::HARKONNEN { 4 } else if alt { 7 } else { 6 })?;
    c.update_situation(|t| t.sentence_bank = if alt { 0x0a } else { 0 });
    let head = picked_sentence(c, 0x91bb)?;
    if head == c.word(g::LOADED_HEAD) {
        c.run(0x91bb, 2)?;
        return open_talking_head_resource(c.m, 0x920f);
    }
    // A new head: the text closed, its resource opened.
    c.run(0x91bb, 4)?;
    c.push(head);
    c.call(entry::CLOSE_DIALOGUE_TEXT, 0x91c5)?;
    c.run(0x91c5, 4)?;
    let head = c.pop();
    c.set_reg(AX, head);
    c.set_word(g::LOADED_HEAD, head);
    c.set_reg(SI, head);
    c.call(entry::OPEN_TALKING_HEAD_RESOURCE, 0x91ce)?;
    // Its text width into the three boxes from 2224h.
    c.run(0x91ce, 28)?;
    let head = c.reg(SI);
    let width = c.byte(head.wrapping_add(0x22a8)) as u16;
    c.set_reg(AX, width);
    for at in [0x2224u16, 0x222c, 0x2234] {
        c.set_word(at, width);
    }
    let ds = c.sreg(DS);
    c.push(ds);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    // The speaker box (1BF0h) from the sheet's first sprite: the 4
    // words after its header.
    let (table, sheet) = (c.word(SPRITE_SHEET), c.word(SPRITE_SHEET + 2));
    c.set_sreg(DS, sheet);
    let count = c.word(table);
    let sprite = table.wrapping_add(c.word(table.wrapping_add(count).wrapping_sub(2))).wrapping_add(4);
    for k in 0..4 {
        let w = c.word(sprite.wrapping_add(k * 2));
        c.set_word_in(ES, 0x1bf0 + k * 2, w);
    }
    // The lip sync tables: [47CCh] (on SS) after the box, [47CAh] the
    // next block, [47D2h] the block its last word points to.
    let after = sprite.wrapping_add(8);
    c.set_word_in(SS, 0x47cc, after.wrapping_add(2));
    let block = after.wrapping_add(c.word(after));
    let count = c.word(block);
    let last = block.wrapping_add(c.word(block.wrapping_add(count).wrapping_sub(2)));
    c.set_reg(AX, after.wrapping_add(2));
    c.set_reg(BX, count);
    c.set_reg(SI, block);
    c.set_reg(DI, last);
    let ds = c.pop();
    c.set_sreg(DS, ds);
    c.update_dialogue_text(|t| t.sentences = block);
    c.update_dialogue_text(|t| t.sentences_last = last);
    c.ret()
}


/// `loc_090bd`: the dialogue list 1F7Eh's second item (+6 the phrase BX,
/// +8 its handler DX) for the speaker SI (its number in byte 0Eh, AL):
/// with bit 1000h of [12h] (not for 0Ch) and bit 10h of [10A7h]: 9Ch,
/// 9584h. Else 0Fh: 93h, 5A03h; 0Eh: 96h (97h with bit 10h of [0Ah]),
/// 95C1h; others by their flags (byte 0Fh, CL): 4091h moving (bit 80h,
/// with 5A03h), else 91h, 95E2h, or with bit 40h 92h, 9533h. Then a
/// redraw asked (`loc_0d316`, BP the list) and the list installed with
/// the handler 97CFh.
pub fn speaker_list_item(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x90bd)?;
    let mut c = Ctx::new(m);
    let record = c.reg(SI);
    let speaker = CharacterAt(record).number(&mut c);
    let flags = CharacterAt(record).flags(&mut c);
    let special = speaker != who::HARKONNEN as u8 && c.progress().present & 0x1000 != 0;
    let (mut phrase, mut handler) = (c.reg(BX), c.reg(DX));
    let mut by_flags = false;
    let mut cost = 3 + if speaker != who::HARKONNEN as u8 { 2 } else { 0 };
    if special {
        cost += 4;
        (phrase, handler) = (0x9c, 0x9584);
    }
    if !(special && c.character(who::HARKONNEN as usize).flags & 0x10 == 0) {
        cost += 4;
        (phrase, handler) = (0x93, 0x5a03);
        if speaker != who::FREMEN_CHIEF as u8 {
            cost += 2;
            if speaker == 0x0e {
                cost += 4;
                (phrase, handler) = (0x96, 0x95c1);
                if c.progress().event_flags & 0x10 != 0 {
                    cost += 2;
                    phrase = 0x97;
                }
            } else {
                cost += 4;
                by_flags = true;
                phrase = 0x4091;
                if flags & 0x80 == 0 {
                    cost += 4;
                    (phrase, handler) = (0x91, 0x95e2);
                    if flags & character_flag::IN_PARTY != 0 {
                        cost += 2;
                        (phrase, handler) = (0x92, 0x9533);
                    }
                }
            }
        }
    }
    c.run(start, cost + 4)?;
    if by_flags {
        c.set_reg8(r8::CL, flags);
    }
    c.set_reg8(r8::AL, speaker);
    c.set_reg(BX, phrase);
    c.set_reg(DX, handler);
    c.set_reg(BP, 0x1f7e);
    c.set_word_in(SS, 0x1f84, phrase);
    c.set_word_in(SS, 0x1f86, handler);
    c.call(entry::ASK_REDRAW, 0x911d)?;
    c.run(0x911d, 2)?;
    c.set_reg(BX, 0x97cf);
    super::cursor::install_ui_list_unhighlighted(c.m, 0xd338)
}

/// `loc_09215`: a click in the dialogue: in the action list 1F0Eh (the
/// head not held) on a speaker (`loc_09285`, CF; CL its record) its
/// record's handler ([`record_handler_9234`]), from 0Fh the phrase
/// CL - 0Fh ([`phrase_9381`]); 2Fh goes on at `loc_042e9` (not ported:
/// bails). Off the speakers in the first room of a place (not a
/// palace's, by day) below y 98h the move up (`ui_click_room_up`). In the
/// speaker list 1F7Eh (`loc_092c9`): the current speaker [`g::TALKER`]
/// again goes to the next line ([`dialogue_line`]); another the panel
/// reset and its handler.
pub fn dialogue_click(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::CF;
    entered(start, 0x9215)?;
    let mut c = Ctx::new(m);
    c.run(0x9215, 1)?;
    let list = cursor::current_ui_list(&mut c, 0x9218)?;
    if list == 0x1f0e {
        let held = c.travel().screen_kind;
        c.run(0x9218, 5)?;
        if held != 0 {
            c.set_flag(CF, false); // its callers read CF alone
            return c.ret();
        }
        if !cursor::on_dialogue_place(&mut c, 0x9228)? {
            // Off the speakers: the move up, in the first room of a place
            // (not a palace's, by day) below y 98h.
            let room = c.progress().room;
            let y = c.reg(BX);
            let place = c.progress().place_kind;
            let harkonnen = c.progress().harkonnen_place;
            let cost = if room != 1 {
                4
            } else if y >= 0x98 {
                6
            } else if place == 0x21 {
                8
            } else {
                10
            };
            c.run(0x9228, cost)?;
            if cost == 10 && harkonnen == 0 {
                return super::story::room_move(c.m, 0x3f15);
            }
            // The exit's CF (its callers read CF alone), the last test's:
            // only `cmp room, 1` can set it.
            c.set_flag(CF, cost == 4 && room == 0);
            return c.ret();
        }
        let record = c.reg8(r8::CL);
        if record == 0x2f {
            c.m.cpu.ip = 0x9228;
            return Err(Bail);
        }
        if record < 0x0f {
            c.run(0x9228, 5)?;
            return record_handler_9234(&mut c);
        }
        c.run(0x9228, 8)?;
        c.set_reg8(r8::CL, record - 0x0f);
        c.set_reg8(r8::AL, record - 0x0f);
        return phrase_9381(&mut c);
    }
    if list != 0x1f7e {
        c.run(0x9218, 5)?;
        c.set_flag(CF, list < 0x1f7e); // `cmp`: its callers read CF alone
        return c.ret();
    }
    c.run(0x9218, 5)?;
    if !cursor::in_dialogue_rect(&mut c, 0x9251)? {
        c.run(0x9251, 2)?;
        return c.ret();
    }
    let speaker = c.reg(CX);
    if speaker == c.conversation().talker {
        c.run(0x9251, 4)?;
        return dialogue_line(c.m, 0x945b);
    }
    c.run(0x9251, 5)?;
    c.push(speaker);
    c.call(entry::LEAVE_SCREENS, 0x9260)?;
    c.run(0x9260, 2)?;
    let speaker = c.pop();
    c.set_reg(CX, speaker);
    record_handler_9234(&mut c)
}

/// `loc_09234`: the handler of the record CL (+4 of FD8h + 10h · CL).
fn record_handler_9234(c: &mut Ctx) -> Result<(), Bail> {
    let record = c.reg8(r8::CL) as u16;
    c.run(0x9234, 5)?;
    // The handler is reached by an indirect jump: the flags of the
    // address's `add` go with it.
    let at = c.add(W, record * 0x10, g::CHARACTERS);
    c.set_reg(AX, at);
    c.set_reg(SI, at);
    let to = CharacterAt(at).on_click(c);
    c.jump(to)
}

/// `loc_09381`: the phrase AL (0 from 9; 8 is the one before [476Bh],
/// 0 when none) of the table 4758h: [476Ch] noted, its record's phase
/// (`loc_01ebe`) and the troop described (`loc_031f6`), then the
/// phrase 0Fh said ([`phrase_93aa`]).
fn phrase_9381(c: &mut Ctx) -> Result<(), Bail> {
    let asked = c.reg8(r8::AL);
    let asked = if asked >= 9 { None } else { Some(asked) };
    let last = c.byte(g::CHARACTER_15_SPECIAL_SLOT).wrapping_sub(1);
    let phrase = match asked {
        Some(8) if last & 0x80 == 0 => last,
        Some(8) | None => 0,
        Some(k) => k,
    };
    let cost = 2 + asked.is_none() as u32 + 2 + if asked == Some(8) { 3 + (last & 0x80 != 0) as u32 } else { 0 } + 7;
    let record = c.word(g::CHARACTER_15_TROOPS + phrase as u16 * 2);
    c.run(0x9381, cost)?;
    c.set_byte(g::CHARACTER_15_SLOT, phrase);
    c.set_reg(AX, phrase as u16 * 2);
    c.set_reg(SI, record);
    c.call(entry::PHASE_64_FOR_RECORD, 0x93a5)?;
    c.run(0x93a5, 1)?;
    c.call(entry::DESCRIBE_TROOP, 0x93a8)?;
    c.run(0x93a8, 1)?;
    c.set_reg8(r8::AL, 0x0f);
    phrase_93aa(c)
}

/// `loc_093aa`: the speaker AL starts afresh: [`g::NUMBER_PART`] 0,
/// [`g::TALKER`] AL, its lips and head (`setup_lip_sync_data_from_sprite_sheet`,
/// `loc_03af9`, `..._from_current`, `loc_09908`), the text [47C8h]
/// (`loc_09bac`, the kept head sprites dropped), the frame
/// (`loc_01834`, `loc_0c0f4`, `loc_0c4dd`), its dialogue group
/// (`loc_093df`); then the next line ([`next_line_from_9472`]).
fn phrase_93aa(c: &mut Ctx) -> Result<(), Bail> {
    let talker = c.reg(AX) & 0xff;
    c.run(0x93aa, 5)?;
    c.set_reg(AX, talker);
    c.update_sentence(|t| (t.number_part, t.number_entry) = (0 as u8, (0u16 >> 8) as u8));
    c.push(talker);
    c.update_conversation(|t| t.talker = talker);
    c.call(entry::SETUP_LIP_SYNC_DATA_FROM_SPRITE_SHEET, 0x93b9)?;
    for (at, to) in [(0x93b9u16, 0x3af9u16), (0x93bc, 0x9197), (0x93bf, 0x9908)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    let text = c.dialogue_text().shown;
    c.run(0x93c2, 3)?;
    c.set_reg(SI, text);
    c.set_word(HEAD_SPRITES_KEPT, 0);
    c.call(entry::REDRAW_DIALOGUE_FRAME, 0x93cf)?;
    for (at, to) in [(0x93cfu16, 0x1834u16), (0x93d2, 0xc0f4), (0x93d5, 0xc4dd)] {
        c.run(at, 1)?;
        c.call(to, at + 3)?;
    }
    c.run(0x93d8, 2)?;
    let talker = c.pop();
    start_speaking(c, talker, 0x93dc)?;
    c.run(0x93dc, 1)?;
    next_line_from_9472(c)
}

/// `loc_08b11`: the text SI laid out in its box: the old box closed
/// (`loc_08c8a`), the new one placed ([`text_box_for`]; CF: no room,
/// done), drawn ([`draw_speech_bubble`], [`check_dialogue_entries`]) and
/// the pen at the text box's pen. The lines ([`LINES`]: a count, then per line its
/// word count, offset and spacing) are placed by the text box's style: bits 2-3
/// spread them (4: the line height the line height from the room
/// the room; 8 / 0Ch: the block centred, 8 halved), bit 1 centres each
/// line by its offset, bit 0 spaces words by the line's spacing (not on
/// the last line; once cleared, by the first line). Each line: its words
/// (space / CR runs end a word, a negative byte the line), 1 swaps the
/// colour pair [`TEXT_COLOUR`](super::globals::TEXT_COLOUR), 6 / 8 the
/// font switches (`loc_0d075` / `loc_0d068`), others are drawn (the font
/// routine [2518h]); words spaced by DX ([479Ch] of them one wider).
/// Lines step by the line height (taken from the room); at the end the
/// pen kept, SI back on the last byte, and for the picture box 223Ch its
/// outline ([`outline_picture`]) and the front buffer made current.
pub fn layout_text(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::CF;
    entered(start, 0x8b11)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let text = c.reg(SI);
    c.push(text);
    c.call(entry::CLOSE_DIALOGUE_BOX, 0x8b15)?;
    c.run(0x8b15, 2)?;
    let text = c.pop();
    c.set_reg(SI, text);
    c.call(entry::TEXT_BOX_FOR, 0x8b19)?;
    if c.flag(CF) {
        c.run(0x8b19, 2)?;
        return c.ret();
    }
    c.run(0x8b19, 2)?;
    c.call(entry::DRAW_SPEECH_BUBBLE, 0x8b1e)?;
    c.run(0x8b1e, 1)?;
    c.call(entry::CHECK_DIALOGUE_ENTRIES, 0x8b21)?;
    let [x, y] = c.text_box().pen;
    c.run(0x8b21, 3)?;
    video::set_draw_position(&mut c, x, y, 0x8b2c)?;
    // The lines spread over the box.
    let spread = c.text_box().style & 0x0c;
    let count = c.word_in(SS, LINES);
    let room = c.text_box().room;
    match spread {
        0 => {
            c.run(0x8b2c, 5)?;
            c.set_reg(BP, LINES);
            c.update_text_box(|t| t.line_height = 0x0a);
            c.set_reg8(r8::AL, 0);
        }
        4 => {
            // The room shared between the lines (one line: centred).
            let gaps = count.wrapping_sub(1);
            let room = room.wrapping_sub(8);
            c.run(0x8b2c, if gaps != 0 { 16 } else { 18 })?;
            c.set_reg(BP, LINES);
            c.update_text_box(|t| t.line_height = 0x0a);
            c.set_reg(BX, gaps);
            if gaps != 0 {
                c.set_reg(AX, room / gaps);
                c.set_reg(DX, room % gaps);
                c.update_text_box(|t| t.line_height = room / gaps);
            } else {
                c.set_reg(AX, room >> 1);
                let x = c.font_pen().at[0];
                c.set_reg(DX, x);
                let y = c.font_pen().at[1].wrapping_add(room >> 1);
                c.set_reg(BX, y);
                c.call(entry::FONT_SET_DRAW_POSITION, 0x8b64)?;
                c.run(0x8b64, 1)?;
            }
        }
        _ => {
            // The block's height (the room from now on) centred in the
            // room (8: the space halved; 0Ch: at the bottom).
            let height = (count & 0xff) * 10;
            let space = room.saturating_sub(height);
            let space = if spread == 8 { space >> 1 } else { space };
            c.run(0x8b2c, 14 + (room < height) as u32 + 3 + (spread == 8) as u32 + 3)?;
            c.set_reg(BP, LINES);
            c.update_text_box(|t| t.line_height = 0x0a);
            // `pushf` / `popf` around the height: the word stays below SP.
            c.cmp(B, spread as u16, 8);
            let flags = c.m.cpu.flags();
            c.push(flags);
            c.pop();
            c.set_reg(AX, height);
            c.update_text_box(|t| t.room = height);
            let x = c.font_pen().at[0];
            c.set_reg(DX, x);
            let y = c.font_pen().at[1].wrapping_add(space);
            c.set_reg(BX, y);
            c.call(entry::FONT_SET_DRAW_POSITION, 0x8b8b)?;
        }
    }
    // The lines.
    c.run(0x8b8b, 2)?;
    c.set_reg(DX, count);
    c.set_reg(BP, LINES + 2);
    for _ in 0..0x100 {
        let line = c.reg(BP);
        let [words, offset, spacing] = [0u16, 2, 4].map(|k| c.word_in(SS, line.wrapping_add(k)));
        let left = c.reg(DX);
        c.run(0x8b91, if words == 0 { 8 } else { 7 })?;
        c.push(left);
        c.set_reg(CX, words);
        c.set_reg(DX, offset);
        c.set_reg(BX, spacing);
        c.set_reg(BP, line.wrapping_add(6));
        if words != 0 {
            line_8ba3(&mut c, words, offset, spacing)?;
        }
        // The pen to the next line.
        let height = c.text_box().line_height;
        let room = c.text_box().room;
        let [x, y] = c.font_pen().line;
        c.run(0x8c47, if room < height { 8 } else { 7 })?;
        c.set_reg(DX, x);
        c.set_reg(BX, y.wrapping_add(height));
        c.set_reg(AX, height);
        c.update_text_box(|t| t.room = room.saturating_sub(height));
        c.call(entry::FONT_SET_DRAW_POSITION, 0x8c63)?;
        let sp = c.reg(SP);
        let left = c.word_in(SS, sp).wrapping_sub(1);
        c.run(0x8c63, if left != 0 { 4 } else { 3 })?;
        c.pop();
        c.set_reg(DX, left);
        if left == 0 {
            // The pen kept, SI back on the last byte.
            let boxed = c.text_box().shown;
            let [x, y] = c.font_pen().line;
            c.run(0x8c6a, 8)?;
            c.set_reg(DX, x);
            c.set_reg(BX, y);
            c.update_text_box(|t| t.pen[0] = x);
            c.update_text_box(|t| t.pen[1] = y);
            let text = c.reg(SI).wrapping_sub(1);
            c.set_reg(SI, text);
            if boxed != 0x223c {
                return c.ret();
            }
            c.call(entry::OUTLINE_PICTURE, 0x8c86)?;
            c.run(0x8c86, 1)?;
            return super::video::set_fb1_as_active_framebuffer(c.m, 0xc07c);
        }
    }
    c.m.cpu.ip = 0x8b91;
    Err(Bail)
}

/// [`layout_text`] called: the text SI laid out in its box.
pub(super) fn lay_out_text(c: &mut Ctx, text: u16, ret: u16) -> Result<(), Bail> {
    c.set_reg(SI, text);
    c.call(entry::LAYOUT_TEXT, ret)
}

/// The text's lines as [`break_lines`] leaves them: a count, then 6
/// bytes each (its words, offset, spacing).
const LINES: u16 = 0xa9d0;

/// `loc_08ba3`: a line of CX words with the offset DX / spacing BX (see
/// [`layout_text`]).
fn line_8ba3(c: &mut Ctx, words: u16, offset: u16, spacing: u16) -> Result<(), Bail> {
    let style = c.text_box().style;
    if style & 2 != 0 {
        // Centred: the pen moved by half of what the words leave.
        let gaps = (words as u8).wrapping_sub(1);
        let width = if gaps != 0 { (offset as u8).wrapping_mul(gaps) } else { offset as u8 };
        let width = width.wrapping_add(spacing as u8);
        let k = gaps as u16;
        let shift = (offset & 0xff00 | width as u16).wrapping_sub(k << 1).wrapping_sub(k << 2) >> 1;
        c.run(0x8ba3, 2 + 4 + (gaps != 0) as u32 + 12)?;
        c.set_reg(AX, k << 2);
        c.set_reg(DX, shift);
        let x = c.font_pen().at[0].wrapping_add(shift);
        c.update_font_pen(|t| t.at[0] = x);
        c.update_text_box(|t| t.style = style & 0xfe);
    } else {
        c.run(0x8ba3, 2)?;
    }
    // Spacing by the line's own, but on the last line or without bit 0.
    let sp = c.reg(SP);
    let left = c.word_in(SS, sp);
    let style = c.text_box().style;
    let plain = left == 1 || style & 1 == 0;
    c.run(0x8bd1, 4 + if left == 1 { 0 } else { 2 } + if plain { 2 } else { 0 } + 1)?;
    c.set_reg(AX, left);
    if plain {
        c.set_reg(DX, 6);
        c.set_reg(BX, 0);
    }
    let wide = c.reg(BX);
    c.update_text_box(|t| t.wider_gaps = wide);
    let mut words = words;
    loop {
        let at = c.reg(SI);
        let ch = c.byte(at);
        if ch & 0x80 != 0 {
            c.run(0x8be9, 3)?;
            c.lods(B, DS);
        } else {
            match ch {
                b' ' | b'\r' => {
                    c.run(0x8be9, if ch == b' ' { 5 } else { 7 })?;
                    c.lods(B, DS);
                    skip_blanks_8c19(c)?;
                }
                6 | 8 => {
                    let (to, back, cost) = if ch == 6 { (0xd075u16, 0x8c12u16, 10) } else { (0xd068, 0x8c17, 12) };
                    c.run(0x8be9, cost)?;
                    c.lods(B, DS);
                    c.call(to, back)?;
                    c.run(back, 1)?;
                    continue;
                }
                1 => {
                    let colours = c.word(super::globals::TEXT_COLOUR).rotate_left(8);
                    c.run(0x8be9, 17)?;
                    c.lods(B, DS);
                    c.set_reg(AX, colours);
                    c.set_word(super::globals::TEXT_COLOUR, colours);
                    continue;
                }
                _ => {
                    let draw = c.word(super::globals::FONT_DRAW);
                    c.run(0x8be9, 14)?;
                    c.lods(B, DS);
                    c.cmp(B, ch as u16, 1); // the font routine is called with these
                    c.call(draw, 0x8c45)?;
                    c.run(0x8c45, 1)?;
                    continue;
                }
            }
        }
        // 8C26h: a word ends.
        words = words.wrapping_sub(1);
        if words == 0 {
            c.run(0x8c26, 2)?;
            c.set_reg(CX, 0);
            return Ok(());
        }
        let wider = c.text_box().wider_gaps;
        let gap = c.reg(DX);
        let x = c.font_pen().at[0].wrapping_add(gap).wrapping_add((wider != 0) as u16);
        c.run(0x8c26, if wider != 0 { 11 } else { 9 })?;
        c.set_reg(CX, words);
        if wider != 0 {
            c.update_text_box(|t| t.wider_gaps = wider - 1);
        }
        c.update_font_pen(|t| t.at[0] = x);
        // DX (the gap) pushed and popped around the sum: it stays below
        // SP.
        c.push(gap);
        c.pop();
    }
}

/// `loc_08c19`: the blanks after a word skipped (spaces and CRs), then
/// the word's end (`loc_08c26`, counted by the caller's loop).
fn skip_blanks_8c19(c: &mut Ctx) -> Result<(), Bail> {
    loop {
        let at = c.reg(SI);
        match c.byte(at) {
            b' ' => c.run(0x8c19, 4)?,
            b'\r' => c.run(0x8c19, 6)?,
            _ => return c.run(0x8c19, 4),
        }
        c.set_reg(SI, at.wrapping_add(1));
    }
}

/// `format_interpolated_string`: the phrase DS:SI copied to ES:DI (=
/// DS) with its codes expanded. Leading spaces skipped; bytes below 80h
/// copied. 80h + word and 81h-8Fh (the words at 11EBh) open another
/// phrase (`loc_08a3b`, `loc_0cf70`: its DS:SI, the current one kept on
/// a stack of 0Ch levels at SP); 90h-9Fh print the number at the byte's
/// address (92h a word, else its low byte; `loc_08acc`, `loc_08a23`,
/// leading zeros dropped); A0h-CFh are copied; D0h-EFh with their
/// arguments (D0h two bytes, D1h four, from D2h one); from F0h a
/// phrase ends: the enclosing one goes on, or at the top the end code
/// is stored and the phrase's end noted in [47B6h] / [47B8h] (0 for
/// FFh); with bit 4 of [47DEh] a wait and `loc_08ac3`. [477Fh] the last
/// code.
pub fn format_interpolated_string(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x8944)?;
    let mut c = Ctx::new(m);
    c.run(0x8944, 4)?;
    let sp = c.reg(SP);
    let sp = pure::sub(W, sp, 0x32);
    c.set_reg(SP, sp);
    c.set_reg(BP, sp);
    let ds = c.sreg(DS);
    c.push(ds);
    let v = c.pop();
    c.set_sreg(ES, v);
    let mut at = 0x894bu16;
    loop {
        match at {
            0x894b => {
                let si = c.reg(SI);
                let b = c.byte(si);
                c.run(0x894b, if b == 0x20 { 4 } else { 2 })?;
                if b == 0x20 {
                    let si = pure::inc(W, si);
                    c.set_reg(SI, si);
                } else {
                    at = 0x8953;
                }
            }
            0x8953 => {
                let si = c.reg(SI);
                let al = c.byte(si);
                c.run(0x8953, if al & 0x80 == 0 { 5 } else { 3 })?;
                if al & 0x80 == 0 {
                    c.lods(B, DS);
                    c.stos(B);
                } else {
                    c.lods(B, DS);
                    at = 0x895b;
                }
            }
            0x895b => {
                let al = c.reg8(r8::AL);
                let tests: [u8; 4] = [0xf0, 0xd0, 0xa0, 0x90];
                let k = tests.iter().position(|&t| al >= t).unwrap_or(4);
                let n = 1 + 2 * (k as u32 + 1).min(4) + (k == 3) as u32;
                c.run(0x895b, n)?;
                c.update_phrase(|t| t.code = al);
                for &_ in &tests[..(k + 1).min(4)] {
                }
                at = match k {
                    0 => 0x89b0,
                    1 => 0x899b,
                    2 => 0x89ad,
                    3 => 0x89e4,
                    _ => 0x8970,
                };
            }
            0x8970 => {
                let al = c.reg8(r8::AL);
                c.run(0x8970, if al == 0x80 { 5 } else { 6 })?;
                if al == 0x80 {
                    let w = c.lods(W, DS);
                    c.set_reg(AX, w.rotate_left(8));
                } else {
                    let ax = c.reg(AX);
                    let ax = pure::and(W, ax, 0x0f);
                    let bx = pure::shl1(W, ax, 1);
                    c.set_reg(BX, bx);
                    let v = c.phrase_slot(bx as usize / 2);
                    c.set_reg(AX, v);
                }
                c.run(0x8984, 5)?;
                let bp = c.reg(BP);
                let si = c.reg(SI);
                c.set_word_in(SS, bp, si);
                let ds = c.sreg(DS);
                c.set_word_in(SS, bp.wrapping_add(2), ds);
                let bp = pure::add(W, bp, 4);
                c.set_reg(BP, bp);
                let ax = c.reg(AX);
                c.set_reg(SI, ax);
                c.call(entry::CHECK_ROOM_PHRASE, 0x8992)?;
                c.run(0x8992, 2)?;
                let es = c.sreg(ES);
                c.push(es);
                c.call(entry::GET_PHRASE_OR_COMMAND_STRING_SI, 0x8996)?;
                c.run(0x8996, 4)?;
                let es = c.sreg(ES);
                c.push(es);
                let v = c.pop();
                c.set_sreg(DS, v);
                let v = c.pop();
                c.set_sreg(ES, v);
                at = 0x8953;
            }
            0x899b => {
                let al = c.reg8(r8::AL);
                c.run(0x899b, if al >= 0xd2 { 5 } else { 4 + if al == 0xd0 { 4 } else { 5 } })?;
                c.stos(B);
                c.movs(B);
                if al < 0xd2 {
                    c.movs(B);
                    if al != 0xd0 {
                        c.movs(W);
                    }
                }
                at = 0x8953;
            }
            0x89ad => {
                c.run(0x89ad, 2)?;
                c.stos(B);
                at = 0x8953;
            }
            0x89b0 => {
                let sp = c.reg(SP);
                let bp = c.reg(BP);
                if bp != sp {
                    c.run(0x89b0, 7)?;
                    c.set_reg(BX, sp);
                    let bp = pure::sub(W, bp, 4);
                    c.set_reg(BP, bp);
                    let si = c.word_in(SS, bp);
                    c.set_reg(SI, si);
                    let ds = c.word_in(SS, bp.wrapping_add(2));
                    c.set_sreg(DS, ds);
                    at = 0x8953;
                    continue;
                }
                let al = c.reg8(r8::AL);
                let f = c.sentence().entry_flags as u8;
                let wait = f & 0x10 != 0;
                c.run(0x89b0, 3 + 3 + (al == 0xff) as u32 + 5 + if wait { 2 } else { 1 })?;
                c.set_reg(BX, sp);
                c.stos(B);
                let mut si = c.reg(SI);
                if al == 0xff {
                    si = 0;
                    c.set_reg(SI, 0);
                }
                c.update_conversation(|t| t.phrase_resume[0] = si);
                let ds = c.sreg(DS);
                c.update_conversation(|t| t.phrase_resume[1] = ds);
                if si != 0 && super::world::checking() {
                    super::world::phrase_cut(c.m);
                }
                let sp = pure::add(W, sp, 0x32);
                c.set_reg(SP, sp);
                if !wait {
                    return c.ret();
                }
                math::random_masked(&mut c, 3, 0x89e0)?;
                c.run(0x89e0, 1)?;
                c.call(entry::SET_SENTENCE_VOICE_PART, 0x89e3)?;
                c.run(0x89e3, 1)?;
                return c.ret();
            }
            0x89e4 => {
                let al = c.reg8(r8::AL);
                let si = c.reg(SI);
                let p = c.byte(si) as u16;
                c.run(0x89e4, 8 + (al != 0x92) as u32 + 2)?;
                let bp = c.reg(BP);
                c.push(bp);
                c.set_reg8(r8::BL, al);
                c.lods(B, DS);
                c.set_reg(AX, p);
                c.set_reg(BP, p);
                let mut v = c.word_in(SS, p);
                c.set_reg(AX, v);
                if al != 0x92 {
                    v &= 0xff;
                    c.set_reg(AX, v);
                }
                c.push(v);
                c.call(entry::NOTE_PHRASE_COUNT, 0x89fb)?;
                c.run(0x89fb, 2)?;
                let v = c.pop();
                c.set_reg(AX, v);
                c.call(entry::DECIMAL_DIGITS, 0x89ff)?;
                c.run(0x89ff, 3)?;
                let (ax, bx) = (c.reg(AX), c.reg(BX));
                c.set_reg(AX, bx);
                c.set_reg(BX, ax);
                c.set_reg(CX, 5);
                // Leading zeros: AL, DH, DL, BH, BL shift down.
                let shift = |c: &mut Ctx| {
                    let dx = c.reg(DX);
                    let bx = c.reg(BX);
                    c.set_reg8(r8::AL, (dx >> 8) as u8);
                    c.set_reg(DX, (dx << 8) | (bx >> 8));
                    c.set_reg(BX, (bx << 8) | (bx & 0xff));
                };
                loop {
                    c.run(0x8a0d, 2)?;
                    let al = c.reg8(r8::AL);
                    let cx = c.reg(CX).wrapping_sub(1);
                    c.set_reg(CX, cx);
                    if !(cx != 0 && al == 0) {
                        break;
                    }
                    c.run(0x8a05, 4)?;
                    shift(&mut c);
                }
                c.run(0x8a11, 1)?;
                let cx = c.reg(CX);
                let cx = pure::inc(W, cx);
                c.set_reg(CX, cx);
                loop {
                    c.run(0x8a12, 7)?;
                    let al = c.reg8(r8::AL);
                    let d = pure::add(B, al as u16, 0x30);
                    c.set_reg8(r8::AL, d as u8);
                    c.stos(B);
                    shift(&mut c);
                    let cx = c.reg(CX).wrapping_sub(1);
                    c.set_reg(CX, cx);
                    if cx == 0 {
                        break;
                    }
                }
                c.run(0x8a1f, 2)?;
                let bp = c.pop();
                c.set_reg(BP, bp);
                at = 0x8953;
            }
            _ => unreachable!(),
        }
    }
}

/// `loc_088d2`: the phrase SI formatted into the text buffer
/// ([`format_interpolated_string`]); with [`g::TALK_MODE`] 2 or more
/// outside a dialogue scene ([46D9h] 0) the speech record 1BE2h reset
/// instead ([`g::BOX_SHOWN`] 1, [1C06h] 80h unless [0FBh] is negative);
/// else a phrase not starting with a code laid out ([`layout_text`]).
/// Bails with DF set.
pub fn format_and_show(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x88d2)?;
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    show_text_88d2(&mut c)
}

/// From 88D2h (see [`format_and_show`]; [`show_phrase`] runs on into it).
fn show_text_88d2(c: &mut Ctx) -> Result<(), Bail> {
    c.run(0x88d2, 3)?;
    c.set_reg(DI, TEXT_BUFFER);
    c.push(TEXT_BUFFER);
    c.call(entry::FORMAT_INTERPOLATED_STRING, 0x88d9)?;
    let screen = c.byte(g::TALK_MODE);
    let caller = c.byte(g::GAME_ENDING) != 0;
    if screen >= 2 && !caller {
        if c.flag(pc::cpu::DF) {
            c.m.cpu.ip = 0x88d9;
            return Err(Bail);
        }
        let shown = !c.situation().map_interface & 0x80;
        c.run(0x88d9, 21)?;
        let text = c.pop();
        c.set_reg(SI, text);
        c.update_text_box(|t| t.shown = 1);
        c.set_byte(g::PICTURE_FLAGS, shown);
        let ds = c.sreg(DS);
        c.push(ds);
        let es = c.pop();
        c.set_sreg(ES, es);
        c.set_reg(DI, g::TEXT_BOX);
        c.set_reg(AX, 0);
        for _ in 0..4 {
            c.stos(W);
        }
        c.set_reg8(r8::AL, 0x80);
        c.stos(W);
        c.xor(W, 0, 0); // the exit's flags
        return c.ret();
    }
    let sp = c.reg(SP);
    let text = c.word_in(SS, sp);
    let first = c.byte(text);
    let tests = if screen >= 2 { 5 } else { 3 };
    c.run(0x88d9, tests + if first & 0x80 != 0 { 4 } else { 5 })?;
    c.pop();
    c.set_reg(SI, text);
    c.lods(B, DS);
    if first & 0x80 != 0 {
        c.or(B, first as u16, first as u16); // the exit's flags
        return c.ret();
    }
    let back = c.reg(SI).wrapping_sub(1);
    lay_out_text(c, back, 0x88ea)?;
    let at = c.reg(SI);
    let end = c.byte(at);
    c.run(0x88ea, if end >= 0xfe { 3 } else { 4 })?;
    c.cmp(B, end as u16, 0xfe); // the exit's flags
    c.ret()
}

/// `loc_088f1`: the phrase ES:SI expanded into SS:A840h (DS and ES swapped
/// for it): bytes below E0h and FEh copied; E0h-FDh with their word take
/// a dictionary entry (offset: the word's low 14 bits from SS:[47B4h];
/// length: its low nibble plus the word's top two bits · 10h; `rep
/// movsb`) and a space after it unless the phrase ends there; FFh (or the
/// buffer's end at A9CFh) ends it with FFh. Then SI the buffer and DS SS.
/// Bails with DF set.
pub fn expand_phrase(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x88f1)?;
    let mut c = Ctx::new(m);
    if c.flag(pc::cpu::DF) {
        return Err(Bail);
    }
    c.run(0x88f1, 5)?;
    let (ds, es) = (c.sreg(DS), c.sreg(ES));
    c.push(ds);
    c.push(es);
    let v = c.pop();
    c.set_sreg(DS, v);
    let v = c.pop();
    c.set_sreg(ES, v);
    c.set_reg(DI, 0xa840);
    loop {
        let b = c.byte(c.reg(SI));
        if b == 0xff {
            c.run(0x88f8, 8)?;
            c.lods(B, DS);
            return end_893d(&mut c);
        }
        if b == 0xfe || b < 0xe0 {
            let full = c.reg(DI).wrapping_add(1) >= 0xa9cf;
            c.run(0x88f8, 9 + if b == 0xfe { 0 } else { 2 } + if full { 5 } else { 1 })?;
            c.lods(B, DS);
            c.stos(B);
            c.set_reg8(r8::AL, 0xff);
            if full {
                return end_893d(&mut c);
            }
            continue;
        }
        // A dictionary word (its `rep movsb` counted in the `run`).
        let si = c.reg(SI);
        let w = c.word(si.wrapping_add(1));
        let offset = w & 0x3fff;
        let length = ((w >> 8) >> 2) & 0x30 | (b & 0x0f) as u16;
        c.run(0x88f8, 21 + length as u32)?;
        c.lods(B, DS);
        c.lods(W, DS);
        c.set_reg(AX, offset);
        c.set_reg(CX, length);
        c.save(&[SI]);
        let at = c.word_in(SS, 0x47b4).wrapping_add(offset);
        c.set_reg(SI, at);
        c.rep_counted(0xa4);
        let after = c.word_in(SS, c.reg(SP));
        let next = c.byte(after);
        c.run(0x892f, if next == 0xff { 9 } else { 6 })?;
        c.restore(&[SI]);
        if next == 0xff {
            c.lods(B, DS);
            return end_893d(&mut c);
        }
        let di = c.reg(DI);
        c.m.cpu.write8(&mut c.m.hw, ES, di, 0x20);
        c.set_reg(DI, di.wrapping_add(1));
    }
}

/// `loc_0893d` (counted by the caller): FFh stored, SI the buffer
/// A840h, DS = SS.
fn end_893d(c: &mut Ctx) -> Result<(), Bail> {
    c.stos(B);
    c.set_reg(SI, 0xa840);
    let ss = c.sreg(SS);
    c.push(ss);
    let v = c.pop();
    c.set_sreg(DS, v);
    c.ret()
}

/// `copy_non_pcm_lip_sync_data_and_draw_talking_head`: the head's sprite
/// list [`HEAD_SPRITES`] kept at [`HEAD_SPRITES_KEPT`], and each sprite
/// drawn at (x + [1BF0h], y + [1BF2h]) from the sprite sheet [0DBB0h]
/// in [0DBB2h] into the back buffer [0DBDAh] (the driver's far [38CDh],
/// clipped to [`g::DIRTY_RECT`]). Bails with DF set or no sprites.
pub fn draw_talking_head(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::ES;
    entered(start, 0x9d16)?;
    let mut c = Ctx::new(m);
    let count = c.word(HEAD_SPRITES);
    if c.flag(pc::cpu::DF) || count == 0 {
        return Err(Bail);
    }
    // The list kept (`rep movsb` of its count word and 3 bytes a sprite,
    // counted in the `run`).
    let size = count.wrapping_mul(3).wrapping_add(2);
    c.run(start, 11 + size as u32 + 3)?;
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(DI, HEAD_SPRITES_KEPT);
    c.set_reg(SI, HEAD_SPRITES);
    c.push(HEAD_SPRITES);
    c.set_reg(AX, count);
    c.set_reg(CX, size);
    c.rep_counted(0xa4);
    let list = c.pop();
    c.set_reg(SI, list);
    let count = c.lods(W, DS);
    c.set_reg(CX, count);
    loop {
        c.run(0x9d30, 22)?;
        c.save(&[CX]);
        let sprite = c.lods(B, DS);
        c.set_reg(AX, sprite);
        let x = c.lods(B, DS).wrapping_add(c.word(g::HEAD_ORIGIN_X));
        c.set_reg(DX, x);
        let y = c.lods(B, DS).wrapping_add(c.word(g::HEAD_ORIGIN_Y));
        c.set_reg(BX, y);
        c.save(&[SI]);
        let back = c.screen_buffers().active;
        c.set_sreg(ES, back);
        let (table, sheet) = (c.word(g::SPRITE_SHEET), c.word(g::SPRITE_SHEET + 2));
        c.set_sreg(DS, sheet);
        let header = table.wrapping_add(c.word(sprite.wrapping_sub(1).wrapping_shl(1).wrapping_add(table)));
        c.set_reg(SI, header);
        let at = c.lods(W, DS);
        c.set_reg(DI, at);
        let size = c.lods(W, DS) & 0xff;
        c.set_reg(AX, size);
        c.set_reg(CX, size);
        c.set_reg(BP, g::DIRTY_RECT);
        // The driver's blit (far [38CDh]).
        c.interp(0x9d5e, 0x9d63)?;
        let left = c.word_in(SS, c.reg(SP).wrapping_add(2)).wrapping_sub(1);
        c.run(0x9d63, if left == 0 { 6 } else { 5 })?;
        let ss = c.sreg(SS);
        c.push(ss);
        let ds = c.pop();
        c.set_sreg(DS, ds);
        c.restore(&[SI]);
        c.pop();
        c.set_reg(CX, left);
        if left == 0 {
            return c.ret();
        }
    }
}

/// The talking head's sprites (a count, then sprite, x, y bytes).
const HEAD_SPRITES: u16 = 0x4608;
/// Where they are kept once drawn ([`rects_missing`] compares the two).
const HEAD_SPRITES_KEPT: u16 = 0x4540;

/// `draw_speech_bubble` (8F28): the text box for the rectangle at SS:BP
/// (x, y, width, height; [`g::BOX_SHOWN`] BP): kept at 1BE2h (x, y, right
/// edge up to 140h, bottom), its text area from the margins
/// [4784h..478Ah] ([4791h..4797h] the corner, [478Fh] / [478Dh] the
/// size; DX, BX the far corner). Then drawn by kind: with a talking head
/// shown ([`g::MAP_MODE`]) the dialogue frame ([`frame_8fd1`]); for the book
/// ([0C6h]) its page ([`book_8ff5`]); nothing in the intro ([227Dh]) or
/// with [46D9h]; with [`g::TALK_MODE`] a parchment (from 4C60h, far [3919h]
/// into [0DBDEh]) tiled with sprite 1Ch (`loc_0c137`, `loc_0c370`; SI
/// kept); else the text buffer cleared ([`clear_900b`]).
pub fn draw_speech_bubble(m: &mut Machine, start: u16) -> Result<(), Bail> {
    use pc::cpu::{BP, ES, SS};
    entered(start, 0x8f28)?;
    let mut c = Ctx::new(m);
    let rect = c.reg(BP);
    let [x, y, width, height] = [0u16, 2, 4, 6].map(|k| c.word_in(SS, rect.wrapping_add(k)));
    let (right, bottom) = (x.wrapping_add(width), y.wrapping_add(height));
    let wide = right >= 0x140;
    c.run(start, if wide { 33 } else { 32 })?;
    c.update_text_box(|t| t.shown = rect);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.update_text_box(|t| {
        let [left, right, top, bottom] = t.margins;
        t.pen = [x.wrapping_add(left), y.wrapping_add(top)];
        t.origin = t.pen;
        t.width = width.wrapping_sub(left).wrapping_sub(right);
        t.room = height.wrapping_sub(top).wrapping_sub(bottom);
    });
    let edge = if wide { 0x140 } else { right };
    c.set_reg(DI, g::TEXT_BOX);
    for v in [x, y, edge, bottom] {
        c.set_reg(AX, v);
        c.stos(W);
    }
    c.set_reg(DX, right);
    c.set_reg(BX, bottom);
    let [head, book, intro, caller, map_screen] = [g::MAP_MODE, g::BOOK, g::CINEMATIC, g::GAME_ENDING, g::TALK_MODE].map(|a| c.byte(a));
    if head != 0 {
        c.run(0x8f7f, 2)?;
        return frame_8fd1(&mut c);
    }
    if book != 0 {
        c.run(0x8f7f, 4)?;
        return book_8ff5(&mut c);
    }
    if intro != 0 || caller != 0 {
        c.run(0x8f7f, if intro != 0 { 7 } else { 9 })?;
        return c.ret();
    }
    if map_screen == 0 {
        c.run(0x8f7f, 10)?;
        return clear_900b(&mut c);
    }
    c.run(0x8f7f, 18)?;
    c.save(&[SI]);
    c.set_reg(SI, 0x4c60);
    c.set_reg(BP, g::TEXT_BOX);
    c.set_reg(AX, 0x80);
    c.set_word_in(SS, g::TEXT_BOX_FLAGS, 0x80);
    c.set_word(g::PICTURE_FLAGS, 0x80);
    c.set_word_in(SS, 0x1bee, 0x9468);
    let parchment = c.screen_buffers().second;
    c.set_sreg(ES, parchment);
    c.interp(0x8fbb, 0x8fbf)?;
    c.run(0x8fbf, 1)?;
    c.call(entry::LOAD_ICONES_SPRITES, 0x8fc2)?;
    c.run(0x8fc2, 4)?;
    c.set_reg(SI, g::TEXT_BOX);
    let screen = c.screen_buffers().front;
    c.set_sreg(ES, screen);
    c.set_reg(AX, 0x1c);
    c.call(entry::BLIT_REPEATED_X, 0x8fcf)?;
    c.run(0x8fcf, 2)?;
    c.restore(&[SI]);
    c.ret()
}

/// 8FD1h: the dialogue frame around the box (far [38DDh] into
/// [0DBDAh], colour [18F2h]), drawn one line higher.
fn frame_8fd1(c: &mut Ctx) -> Result<(), Bail> {
    use pc::cpu::ES;
    c.run(0x8fd1, 7)?;
    let si = c.reg(SI);
    c.push(si);
    c.set_reg(SI, g::TEXT_BOX);
    c.set_word(g::TEXT_BOX_FLAGS, 0x80);
    c.set_word(g::TEXT_BOX_HANDLER, 0x7bed);
    let v = c.word(g::TEXT_BOX_Y0);
    let v = c.sub(W, v, 2); // through the driver's far call (reads none); not shown unread after
    c.set_word(g::TEXT_BOX_Y0, v);
    let al = c.byte(g::PLACE_PANEL_FILL);
    c.set_reg8(r8::AL, al);
    let es = c.screen_buffers().active;
    c.set_sreg(ES, es);
    c.interp(0x8fea, 0x8fee)?;
    c.run(0x8fee, 3)?;
    let v = c.word(g::TEXT_BOX_Y0).wrapping_add(2);
    c.set_word(g::TEXT_BOX_Y0, v);
    let v = c.pop();
    c.set_reg(SI, v);
    c.ret()
}

/// 8FF5h: the book's page: sheet 32h, sprite 3 tiled over 2265h.
fn book_8ff5(c: &mut Ctx) -> Result<(), Bail> {
    use pc::cpu::ES;
    c.run(0x8ff5, 3)?;
    let si = c.reg(SI);
    c.push(si);
    resources::open_resource(c, 0x32, 0x8ffc)?;
    c.run(0x8ffc, 4)?;
    c.set_reg(AX, 3);
    c.set_reg(SI, 0x2265);
    let es = c.screen_buffers().front;
    c.set_sreg(ES, es);
    c.call(entry::BLIT_REPEATED_X, 0x9009)?;
    c.run(0x9009, 2)?;
    let v = c.pop();
    c.set_reg(SI, v);
    c.ret()
}

/// 900Bh: the text buffer 4C60h (5960h bytes) cleared, [`g::TEXT_SHEET`] 4C60h,
/// `loc_0c085`; then the box at 1BE2h reset (8895h: [1C06h] the
/// inverse of [0FBh]'s bit 7).
fn clear_900b(c: &mut Ctx) -> Result<(), Bail> {
    use pc::cpu::ES;
    c.run(0x900b, 6 + 0x5960 + 4)?; // the `rep` iterations too
    c.set_reg(DI, 0x4c60);
    c.set_reg(CX, 0x5960);
    let ds = c.sreg(DS);
    c.push(ds);
    let v = c.pop();
    c.set_sreg(ES, v);
    c.set_reg8(r8::AL, 0);
    c.rep_counted(0xaa);
    c.set_reg(AX, 0x4c60);
    c.set_word(g::TEXT_SHEET, 0x4c60);
    c.call(entry::SET_BACKBUFFER_AS_FRAME_BUFFER, 0x9022)?;
    // The `jmp`, then 8895h to its `ret`: 15 instructions.
    c.run(0x9022, 1 + 15)?;
    let shown = !c.situation().map_interface & 0x80;
    c.set_reg8(r8::AL, shown);
    c.set_byte(g::PICTURE_FLAGS, shown);
    let ds = c.sreg(DS);
    c.push(ds);
    let v = c.pop();
    c.set_sreg(ES, v);
    c.set_reg(DI, g::TEXT_BOX);
    c.set_reg(AX, 0);
    for _ in 0..4 {
        c.stos(W);
    }
    c.set_reg8(r8::AL, 0x80);
    c.stos(W);
    c.ret()
}

/// `loc_0a172`: by [`g::TALKER`] (AX): Jessica (1) counts at [0F5h];
/// Duncan Idaho (3) goes on into `loc_024a3`; others return.
pub fn note_remark_by_talker(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa172)?;
    let mut c = Ctx::new(m);
    let talker = c.conversation().talker;
    c.run(start, if talker == who::JESSICA { 7 } else { 6 })?;
    c.set_reg(AX, talker);
    if talker == who::JESSICA {
        let n = c.situation().desert_remarks.wrapping_add(1);
        c.update_situation(|t| t.desert_remarks = n);
    }
    if talker == who::DUNCAN_IDAHO {
        return c.jump(entry::DUNCAN_TOLD);
    }
    c.ret()
}

/// `loc_0a28e`: a character's portrait brought up (SI kept). For
/// [`g::TALKER`] 0Eh and up [0DC30h] = `loc_0456c` for the person [47E6h].
/// Unless the map screen is in mode 1 or the person is where the player
/// is: [47A4h] 0, resource 21h opened, `loc_0c21b` with 22E4h, the
/// picture's 2A80h bytes moved up to end at A5BFh ([`g::TEXT_SHEET`] their new
/// start), the person's mark (`loc_05b55`), then with [`g::MAP_MODE`] 1
/// meanwhile `loc_05b99` (22F4h, 46E3h), `loc_05b93`, `loc_0b6c3`,
/// `loc_0c137`, `loc_05dce`, `loc_062fe` (SI the person); last
/// `loc_0c477` with 22ECh.
pub fn show_person_on_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa28e)?;
    let mut c = Ctx::new(m);
    let late = c.conversation().talker >= 0x0e;
    c.run(start, if late { 5 } else { 3 })?;
    c.save(&[SI]);
    if late {
        let person = c.sentence().noted_record;
        c.set_reg(DI, person);
        let phrase = story::place_phrase_number(&mut c, 0xa29d)?;
        c.run(0xa29d, 1)?;
        c.set_word(g::NEXT_PHRASE, phrase);
    }
    let book = c.byte(g::TALK_MODE) == 1;
    let person = c.sentence().noted_record;
    if book || person == game::here(&mut c) {
        c.run(0xa2a0, if book { 4 } else { 7 })?;
        if !book {
            c.set_reg(AX, person);
        }
        c.restore(&[SI]);
        return c.ret();
    }
    c.run(0xa2a0, 8)?;
    c.update_conversation(|t| t.line_state = 0);
    resources::open_resource(&mut c, 0x21, 0xa2bb)?;
    c.run(0xa2bb, 2)?;
    sprites::draw_icons(&mut c, 0x22e4, 0xa2c1)?;
    c.run(0xa2c1, 8 + 0x2a80 + 6)?; // the `rep` iterations too
    // `std; rep movsb`: the picture moved up, from its end down.
    let picture = c.word(g::TEXT_SHEET);
    c.set_reg(SI, picture.wrapping_add(0x2a80));
    c.set_reg(CX, 0x2a80);
    c.set_reg(DI, 0xa5bf);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_flag(pc::cpu::DF, true);
    c.rep_counted(0xa4);
    c.set_flag(pc::cpu::DF, false);
    let moved = c.reg(DI).wrapping_add(1);
    c.set_reg(DI, moved);
    c.set_word(g::TEXT_SHEET, moved);
    let person = c.sentence().noted_record;
    c.set_reg(DI, person);
    c.push(person);
    c.call(entry::SET_MARK_AT_RECORD, 0xa2e0)?;
    c.run(0xa2e0, 4)?;
    c.update_map_view(|t| t.mode = 1);
    video::copy_rect_to(&mut c, 0x22f4, 0x46e3, 0xa2ee)?;
    for (to, back) in [(0x5b93u16, 0xa2f1u16), (0xb6c3, 0xa2f4), (0xc137, 0xa2f7), (0x5dce, 0xa2fa)] {
        c.run(back - 3, 1)?;
        c.call(to, back)?;
    }
    c.run(0xa2fa, 2)?;
    let person = c.pop();
    c.set_reg(SI, person);
    c.call(entry::MARKER_AT_RECORD, 0xa2fe)?;
    c.run(0xa2fe, 3)?;
    c.update_map_view(|t| t.mode = 0);
    screen::copy_rect_to_fb2(&mut c, 0x22ec, 0xa309)?;
    c.run(0xa309, 2)?;
    c.restore(&[SI]);
    c.ret()
}

/// `loc_0a125`: by [`g::TALKER`] (AX): Jessica (1), the charisma step
/// below; Duncan Idaho (3), on into `loc_02239`; Stilgar (5), [227Eh]
/// 2CCFh; 0Ch, bit 80h of byte 0Ah of the location [11CEh] cleared (DI
/// it); the smuggler (0Dh), on into `loc_02388`. The
/// charisma step: with bit 2 of [0Ah], charisma 28h more (6F78h, AL)
/// and AX -32h; else with [`g::REACH`] 1, charisma 0Ah more and AX 0Ah;
/// else AX [`g::REACH`]. Then [`charisma_tail`].
pub fn reward_talk_by_talker(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa125)?;
    let mut c = Ctx::new(m);
    let talker = c.conversation().talker;
    match talker {
        who::JESSICA => {
            c.run(start, 3)?;
            c.set_reg(AX, talker);
            if c.progress().event_flags & 2 != 0 {
                c.run(0xa186, 4)?;
                story::raise_charisma(&mut c, 0x28, 0xa192)?;
                c.run(0xa192, 2)?;
                return charisma_tail(&mut c, 0xffce);
            }
            let reach = c.word(g::REACH);
            if reach == 1 {
                c.run(0xa186, 8)?;
                c.set_reg(AX, reach + 0x0a);
                c.set_reg8(r8::AL, 0x0a);
                c.call(entry::INCREASE_CHARISMA_BY_AL, 0xa1a7)?;
                c.run(0xa1a7, 1)?;
                return charisma_tail(&mut c, 0x0a);
            }
            c.run(0xa186, 5)?;
            c.set_reg(AX, reach);
            charisma_tail(&mut c, reach)
        }
        who::DUNCAN_IDAHO => {
            c.run(start, 6)?;
            c.set_reg(AX, talker);
            c.jump(entry::PICK_CREDITOR)
        }
        who::STILGAR => {
            c.run(start, 9)?;
            c.set_reg(AX, talker);
            c.set_word(g::DIALOGUE_ENTRY_HOOK, 0x2ccf);
            c.ret()
        }
        _ => {
            c.run(start, 12 + if talker == who::HARKONNEN { 2 } else { 0 })?;
            c.set_reg(AX, talker);
            if talker == who::HARKONNEN {
                let place = c.word(g::TOPIC_PLACE_RECORD);
                c.set_reg(DI, place);
                let place = game::Location(place);
                let b = place.flags(&mut c);
                place.set_flags(&mut c, b & !location_flag::UNDISCOVERED);
            }
            if talker == who::SMUGGLER {
                return c.jump(entry::OPEN_DEAL);
            }
            c.ret()
        }
    }
}


/// A1AAh-A1C3h of `loc_0a125`, with AX `ax` there: [`g::REACH`] (AX) = it
/// + 14h, and [0D5h] (BL) 0 from 64h on, else 80h less a sixth of it (AX
/// the `div`'s remainder and quotient).
fn charisma_tail(c: &mut Ctx, ax: u16) -> Result<(), Bail> {
    let reach = ax.wrapping_add(0x14);
    c.set_reg(AX, ax);
    c.run(0xa1aa, if reach < 0x64 { 11 } else { 7 })?;
    c.set_reg(AX, reach);
    c.set_word(g::REACH, reach);
    let mut d5 = 0u8;
    if reach < 0x64 {
        let (q, r) = (reach / 6, reach % 6);
        c.set_reg(AX, r << 8 | q);
        d5 = 0x80u8.wrapping_sub(q as u8);
    }
    c.set_reg8(r8::BL, d5);
    c.update_situation(|t| t.jessica_days = d5);
    c.ret()
}

/// `loc_0a244` (dialogue action 3 of the table at A107h): the answer choice offered
/// ([476Dh] 0, [`g::ANSWER`] 0, UI list 1FFEh), then [`find_scene_voice_entry`].
pub fn offer_answers(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa244)?;
    let mut c = Ctx::new(m);
    c.run(0xa244, 2 + 5)?;
    c.set_reg8(r8::AL, 0);
    scene_setup_a24a(&mut c)
}

/// `loc_0a248` (dialogue action 4): as [`offer_answers`] with [476Dh] 1.
pub fn offer_answers_flagged(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa248)?;
    let mut c = Ctx::new(m);
    c.run(0xa248, 1 + 5)?;
    c.set_reg8(r8::AL, 1);
    scene_setup_a24a(&mut c)
}

/// A24Ah-A258h (counted by the caller): [476Dh] AL, [9Fh] 0,
/// `loc_0d323` with BP 1FFEh and BX 0F66h, then on into
/// [`find_scene_voice_entry`] (its return address).
fn scene_setup_a24a(c: &mut Ctx) -> Result<(), Bail> {
    let al = c.reg8(r8::AL);
    c.set_byte(g::ANSWER_MODE, al);
    c.update_economy(|t| t.answer = 0);
    c.set_reg(BP, 0x1ffe);
    c.set_reg(BX, 0x0f66);
    c.call(entry::PUSH_SCREEN, 0xa25b)?;
    scene_at_a25b(c)
}

/// `loc_0a25b`: the entry of the table 197Ch (8 bytes each, its word at
/// +8) for the scene [4780h], searched while the scene is above it; when
/// found, [47E1h] = 0A01h (BH 10h for an entry whose next word is 38h)
/// with BH up by 4 x [47D0h] - 2 for [47D0h] from 1, and [47E4h] the
/// entry's next word's place. SI kept, ES = DS.
pub fn find_scene_voice_entry(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0xa25b)?;
    scene_at_a25b(&mut Ctx::new(m))
}

/// The search of [`find_scene_voice_entry`].
fn scene_at_a25b(c: &mut Ctx) -> Result<(), Bail> {
    let scene = c.phrase().voice;
    let step = c.string_step(W);
    // `scasw` from 197Ch + 8, every 8 + 2, while the scene is above.
    let mut at = g::MAP_MARK;
    let mut tried = 0u32;
    let entry = loop {
        at = at.wrapping_add(8);
        let w = c.word(at);
        at = at.wrapping_add(step);
        tried += 1;
        if scene <= w {
            break w;
        }
        if tried > 10_000 {
            c.m.cpu.ip = 0xa25b;
            return Err(Bail);
        }
    };
    let found = scene == entry;
    let next = c.word(at);
    let kind = c.dialogue_text().sentence_kind;
    // `dec al; js` jumps for AL 0 and 81h-FFh.
    let raised = kind != 0 && kind <= 0x80;
    let cost = 6 + 3 * tried + 1
        + if found { 2 + (next == 0x38) as u32 + 3 + if raised { 4 } else { 0 } + 2 } else { 0 }
        + 2;
    c.run(0xa25b, cost)?;
    let si = c.reg(SI);
    c.push(si);
    let ds = c.sreg(DS);
    c.push(ds);
    let es = c.pop();
    c.set_sreg(ES, es);
    c.set_reg(AX, scene);
    c.set_reg(BX, 0x0a01);
    c.set_reg(DI, at);
    if found {
        let mut part = if next == 0x38 { 0x1001u16 } else { 0x0a01 };
        let al = kind.wrapping_sub(1);
        c.set_reg8(r8::AL, al);
        if raised {
            let ax = (scene & 0xff00 | (al << 1) as u16) + 1;
            let al = (ax as u8) << 1;
            c.set_reg(AX, ax & 0xff00 | al as u16);
            part = part.wrapping_add((al as u16) << 8);
        }
        c.set_reg(BX, part);
        c.update_sentence(|t| (t.number_part, t.number_entry) = (part as u8, (part >> 8) as u8));
        c.update_sentence(|t| t.number_record = at);
    }
    let si = c.pop();
    c.set_reg(SI, si);
    c.ret()
}

/// `loc_09306` (Gurney, 4), `loc_09310` (Liet Kynes, 6) and `loc_0936f`
/// (the smuggler, 0Dh): that character talked to ([`phrase_93aa`]).
pub fn talk_to_one(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let talker = match start {
        0x92f2 => who::DUKE_LETO,
        0x92f7 => who::JESSICA,
        0x92fc => who::THUFIR_HAWAT,
        0x9301 => who::DUNCAN_IDAHO,
        0x930b => who::STILGAR,
        0x9315 => who::CHANI,
        0x931a => who::HARAH,
        0x931f => 9,
        0x9306 => who::GURNEY_HALLECK,
        0x9310 => who::LIET_KYNES,
        0x936f => who::SMUGGLER,
        _ => return Err(Bail),
    };
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    c.set_reg8(r8::AL, talker as u8);
    phrase_93aa(&mut c)
}

/// The troops at the slots of [`g::CHARACTER_15_TROOPS`]: the ninth is the
/// one that speaks for the Harkonnens.
const HARKONNEN_TROOP: u16 = 0x4768;

/// `loc_0932e`: the Harkonnen captain talked to: his troop described, and
/// the place he may tell of: the one his word 0Ch names, or, when it names
/// none and a fort is less than 1Eh away, that fort (his from then on);
/// its direction (DAh on) in [`g::PHRASE_ARG_DIRECTION`].
pub fn talk_to_harkonnen_captain(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x932e)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let troop = game::Troop(c.word(HARKONNEN_TROOP));
    c.set_reg(SI, troop.offset());
    c.call(entry::DESCRIBE_TROOP, 0x9335)?;
    c.run(0x9335, 1)?;
    c.call(entry::GET_MAP_POSITION, 0x9338)?;
    let named = c.word(g::TOPIC_TROOP_WORD_0C) != 0;
    let mut told = g::TOPIC_TROOP_WORD_0C;
    if !named {
        let distance = c.word(g::NEAREST_HIGH_UNMAPPED);
        if distance >= 0x1e {
            c.run(0x9338, 3 + 3 + 2)?;
            c.set_reg(BP, told);
            c.set_reg(AX, distance);
            c.set_reg8(r8::AL, who::HARKONNEN as u8);
            return phrase_93aa(&mut c);
        }
        told = g::NEAREST_HIGH_UNMAPPED + 2;
    }
    let place = c.word(told);
    c.run(0x9338, 3 + if named { 0 } else { 3 + 4 } + 2)?;
    c.set_reg(BP, told);
    if !named {
        let troop = game::Troop(c.word(HARKONNEN_TROOP));
        c.set_reg(SI, troop.offset());
        c.set_reg(AX, place);
        troop.set_rate(&mut c, place);
    }
    c.push(place);
    c.call(entry::PLACE_OCTANT, 0x935c)?;
    c.run(0x935c, 4)?;
    c.restore(&[DI]);
    let direction = c.reg(AX).wrapping_add(0xda);
    c.set_reg(AX, direction);
    c.push(direction);
    c.call(entry::DESCRIBE_PLACE, 0x9364)?;
    c.run(0x9364, 1)?;
    c.call(entry::NOTE_POINT, 0x9367)?;
    c.run(0x9367, 3)?;
    let direction = c.pop();
    c.set_word(g::PHRASE_ARG_DIRECTION, direction);
    c.set_reg8(r8::AL, who::HARKONNEN as u8);
    phrase_93aa(&mut c)
}

/// `loc_09373`: the Fremen chief of [`g::CHARACTER_14_TROOP`] talked to
/// (0Eh), his troop described.
pub fn talk_to_new_chief(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9373)?;
    let mut c = Ctx::new(m);
    c.run(start, 2)?;
    let troop = c.word(g::CHARACTER_14_TROOP);
    c.set_reg(SI, troop);
    c.call(entry::DESCRIBE_TROOP, 0x937a)?;
    c.run(0x937a, 2)?;
    c.set_reg8(r8::AL, 0x0e);
    phrase_93aa(&mut c)
}

/// `loc_09584`, "threaten" to the Harkonnen captain: once for each of
/// the party ([`g::LEADER_ASKED`]), his motivation down 29h; below 0 he
/// gives in (bit 10h of his troop's state and of his own flags). Phrase
/// 85h says it.
pub fn threaten_captain(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9584)?;
    let mut c = Ctx::new(m);
    let speaker = CharacterAt(c.conversation().speaker).number(&mut c);
    let bit = if speaker & 0x1f < 16 { 1u16 << (speaker & 0x1f) } else { 0 };
    let asked = c.situation().leader_asked;
    let first = asked & bit == 0;
    let motivation = c.situation().leader_motivation.wrapping_sub(0x29);
    let gives_in = motivation & 0x80 != 0;
    c.run(start, 6 + if first { 6 + if gives_in { 2 } else { 0 } } else { 0 } + 3)?;
    c.set_reg8(r8::CL, speaker);
    c.set_reg(SI, 0);
    let at = c.conversation().speaker;
    c.set_reg(SI, at);
    if first {
        let troop = game::Troop(c.word(HARKONNEN_TROOP));
        c.set_reg(SI, troop.offset());
        c.update_situation(|t| (t.leader_asked, t.leader_motivation) = (asked | bit, motivation));
        let his = troop.motivation(&mut c).wrapping_sub(0x29);
        troop.set_motivation(&mut c, his);
        if gives_in {
            let state = troop.state(&mut c);
            troop.set_state(&mut c, state | 0x10);
            let captain = CharacterAt(g::CHARACTERS + 0x10 * who::HARKONNEN);
            let flags = captain.flags(&mut c);
            captain.set_flags(&mut c, flags | 0x10);
        }
    }
    let talking = pure::inc(B, c.sentence().talking as u16) as u8;
    c.update_sentence(|t| t.talking = talking);
    c.set_reg(AX, 0x85);
    c.call(entry::SAY_PHRASE, 0x95be)?;
    c.run(0x95be, 3)?;
    c.update_sentence(|t| t.talking = 0);
    c.ret()
}

/// `loc_095c1`, "come with me": the speaker asked to join (sentence 5,
/// talk reason 2 meanwhile when the Harkonnens' army is 3E8h or more and a
/// quarter of what the charisma lacks to 64h is above the troop's
/// motivation). Unless the script refuses, the character is in the party
/// (bit 40h of the flags, the party's bit); the new chief (0Eh) instead
/// joins with his troop, a little keener if it is the player's own, and
/// takes a slot of the chiefs' list.
pub fn ask_to_join(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x95c1)?;
    let mut c = Ctx::new(m);
    let threatened = c.word(g::HARKONNEN_ARMY_SIZE) >= 0x3e8;
    let charisma = c.progress().charisma;
    let (mut al, mut ah, mut cost) = (0x64u8, 0u8, 3);
    if threatened {
        cost += 2;
        al = 0x64u8.wrapping_sub(charisma);
        if charisma <= 0x64 {
            cost += 4;
            al >>= 2;
            if al > c.byte(g::TOPIC_TROOP_MOTIVATION) {
                cost += 1;
                ah = 2;
            }
        }
    }
    c.run(start, cost + 2)?;
    c.set_reg(AX, (ah as u16) << 8 | al as u16);
    c.update_progress(|t| t.talk_reason = ah);
    ask_to_come(&mut c)
}

/// `loc_095e2`, "come with me", said to anybody else ([`ask_to_join`]).
pub fn ask_character_to_join(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x95e2)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    ask_to_come(&mut c)
}

/// 95E2h, its `call` counted by the caller: [`ask_to_join`]'s sentence and
/// what comes of it.
fn ask_to_come(c: &mut Ctx) -> Result<(), Bail> {
    c.call(entry::ALLOW_SCRIPTED_ACTION, 0x95e5)?;
    c.run(0x95e5, 2)?;
    c.set_reg(AX, 5);
    c.call(entry::SPEAKER_SENTENCE, 0x95eb)?;
    c.run(0x95eb, 1)?;
    c.call(entry::SAY_ENTRY_MASK_20, 0x95ee)?;
    c.run(0x95ee, 3)?;
    let requests = pure::inc(B, c.progress().requests as u16) as u8;
    c.update_progress(|t| (t.requests, t.talk_reason) = (requests, 0));
    let allowed = c.call_zf(0xa1e2, 0x95fa)?;
    if !allowed {
        c.run(0x95fa, 2)?;
        return c.ret();
    }
    let speaker = CharacterAt(c.conversation().speaker);
    let number = speaker.number(c);
    let chief = number == 0x0e;
    c.run(0x95fa, 5 + 3)?;
    c.set_reg8(r8::CL, number);
    if !chief {
        c.set_reg(SI, speaker.0);
        let flags = speaker.flags(c);
        speaker.set_flags(c, flags | 0x40);
        c.set_reg(BX, 0);
        c.call(entry::STAMP_RECORD_TIME, 0x9611)?;
        c.run(0x9611, 4)?;
        let cl = c.reg8(r8::CL) & 0x1f;
        let bit = if cl < 16 { 1u16 << cl } else { 0 };
        c.set_reg(AX, bit);
        let party = c.progress().party;
        let party = c.or(W, party, bit);
        c.update_progress(|t| t.party = party);
        return c.ret();
    }
    let troop = c.word(g::CHARACTER_14_TROOP);
    c.set_reg(SI, troop);
    c.save(&[SI]);
    c.call(entry::TROOP_JOINS, 0x9623)?;
    c.run(0x9623, 1)?;
    c.call(entry::BUILD_ACTION_LIST, 0x9626)?;
    c.run(0x9626, 1)?;
    c.call(entry::SETUP_3093_ENTRY, 0x9629)?;
    let troop = game::Troop(c.pushed(0));
    let own = troop.offset() == 0x8e0;
    let found = (0..8u16).find(|k| c.word(g::CHARACTER_15_TROOPS + 2 * k) == troop.offset());
    let slot = found.unwrap_or(7);
    // (`repne scasw` counts an instruction for each slot it looks at.)
    c.run(0x9629, 3 + if own { 2 } else { 0 } + 11 + slot as u32 + 1)?;
    c.restore(&[SI]);
    if own {
        let his = troop.motivation(c).wrapping_add(0x18);
        troop.set_motivation(c, his);
        let topic = c.byte(g::TOPIC_TROOP_MOTIVATION);
        c.set_byte(g::TOPIC_TROOP_MOTIVATION, topic.wrapping_add(0x18));
    }
    let ds = c.sreg(DS);
    c.push(ds);
    c.pop();
    c.set_sreg(ES, ds);
    c.set_reg(AX, troop.offset() & 0xff00 | slot);
    c.set_reg(CX, 7 - slot);
    c.set_reg(DI, g::CHARACTER_15_TROOPS + 2 * (slot + 1));
    c.set_byte(g::CHARACTER_15_SLOT, slot as u8);
    c.set_reg(SI, 0x10c8);
    c.call(entry::SPEAKER_LIST_ITEM, 0x9652)?;
    c.run(0x9652, 1)?;
    c.jump(entry::FADE_PANEL)
}

/// `loc_09ed5`: the scene's click while a character talks (below 10h):
/// the two heads' text finished, an entry's number told (81h) marked so,
/// then the text's voice from its start again.
pub fn talk_again(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9ed5)?;
    let mut c = Ctx::new(m);
    let character = c.conversation().talker < 0x10;
    c.run(start, if character { 3 } else { 2 })?;
    if character {
        c.call(entry::FINISH_TWO_HEADS_TEXT, 0x9edf)?;
        let told = c.sentence().number_part == 0x81;
        c.run(0x9edf, 2 + told as u32)?;
        if told {
            c.update_sentence(|t| t.number_part = 1);
        }
    }
    c.run(0x9eeb, 1)?;
    c.call(entry::SCHEDULE_HEAD_ZOOM, 0x9eee)?;
    c.run(0x9eee, 3)?;
    let voice = c.sentence().voice_talking;
    c.set_reg8(r8::AL, voice);
    c.update_sentence(|t| t.talking = voice);
    c.call(entry::START_TEXT_VOICE, 0x9ef7)?;
    c.run(0x9ef7, 2)?;
    c.update_sentence(|t| t.talking = 0);
    c.ret()
}

/// `loc_09472`: the talk goes on, the text box clicked
/// ([`next_line_from_9472`]).
pub fn talk_goes_on(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9472)?;
    next_line_from_9472(&mut Ctx::new(m))
}

/// `loc_0937e`: the talk with a troop's chief at the place, by the phrase
/// clicked (AX, 87h on; the ninth is the player's own troop's, at
/// [`g::CHARACTER_15_SPECIAL_SLOT`]): his slot noted, his troop described.
pub fn talk_to_troop(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x937e)?;
    let mut c = Ctx::new(m);
    let picked = c.reg(AX).wrapping_sub(0x87);
    let (within, mut slot) = (picked as u8 <= 8, picked);
    let mut cost = 3 + !within as u32 + 2;
    if !within {
        slot = 0;
    }
    if slot as u8 == 8 {
        let own = c.byte(g::CHARACTER_15_SPECIAL_SLOT).wrapping_sub(1);
        slot = slot & 0xff00 | own as u16;
        cost += 3;
        if own & 0x80 != 0 {
            slot = 0;
            cost += 1;
        }
    }
    c.run(start, cost + 7)?;
    c.set_byte(g::CHARACTER_15_SLOT, slot as u8);
    let slot = slot & 0xff;
    c.set_reg(AX, 2 * slot);
    let troop = c.word(g::CHARACTER_15_TROOPS.wrapping_add(2 * slot));
    c.set_reg(SI, troop);
    c.call(entry::PHASE_64_FOR_RECORD, 0x93a5)?;
    c.run(0x93a5, 1)?;
    c.call(entry::DESCRIBE_TROOP, 0x93a8)?;
    c.run(0x93a8, 1)?;
    c.set_reg8(r8::AL, who::FREMEN_CHIEF as u8);
    phrase_93aa(&mut c)
}

/// `loc_05a03`: from a chief's talk to the map with his troop shown there
/// ([`super::orders::show_troop_on_map`]).
pub fn see_troop_on_map(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x5a03)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::CLOSE_DIALOGUE_BOX, 0x5a06)?;
    c.run(0x5a06, 2)?;
    c.update_map_selection(|t| t.map_screen = t.map_screen.wrapping_add(1));
    c.call(entry::SHOWN_TROOP, 0x5a0d)?;
    c.run(0x5a0d, 3)?;
    let number = c.reg8(r8::AL);
    c.set_byte(g::SHOWN_TROOP, number);
    c.update_situation(|t| t.map_interface = !t.map_interface);
    c.call(entry::OPEN_MAP_SCREEN, 0x5a17)?;
    c.run(0x5a17, 1)?;
    super::orders::show_troop_on_map(c.m, 0x8685)
}

/// `loc_09533`, "stay here": the speaker asked to leave the party
/// (sentence 6); unless the script refuses, he does
/// ([`release_record`]). Where a troop waits for an attack in phase 5Dh
/// the attack comes sooner.
pub fn ask_to_leave(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x9533)?;
    let mut c = Ctx::new(m);
    c.run(start, 1)?;
    c.call(entry::ALLOW_SCRIPTED_ACTION, 0x9536)?;
    c.run(0x9536, 2)?;
    c.set_reg(AX, 6);
    c.call(entry::SPEAKER_SENTENCE, 0x953c)?;
    c.run(0x953c, 1)?;
    c.call(entry::SAY_ENTRY_MASK_20, 0x953f)?;
    c.run(0x953f, 2)?;
    let requests = pure::inc(B, c.progress().requests as u16) as u8;
    c.update_progress(|t| t.requests = requests);
    let allowed = c.call_zf(entry::IS_SCRIPTED_ACTION_ALLOWED, 0x9546)?;
    if !allowed {
        c.run(0x9546, 2)?;
        return c.ret();
    }
    c.run(0x9546, 3)?;
    let speaker = c.conversation().speaker;
    c.set_reg(SI, speaker);
    let awaited = c.call_cf(0x1e01, 0x954f)?;
    c.run(0x954f, 1 + awaited as u32)?;
    if awaited {
        let clock = c.situation().attack_clock;
        c.update_situation(|t| t.attack_clock = clock.wrapping_add(0x10));
    }
    release_record(c.m, 0x9556)
}
