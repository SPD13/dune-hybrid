//! The communicator's messages: the list of them, and one of them played.

use super::entry;
use super::{B, Ctx, W, entered, globals as g, r8};
use pc::{
    Machine,
    cpu::{AX, BP, BX, CX, DI, DS, ES, SI},
    rec::Bail,
};

/// The menu of messages built here: a byte, then phrase and routine words.
const MESSAGE_MENU: u16 = 0x1fc2;
/// Bit 80h of a message's phrase: read already.
const READ: u8 = 0x80;
/// The phrase of the first kind of message (its number added).
const MESSAGE_PHRASES: u16 = 0x78;

/// `loc_0283a` and `loc_0283e`: the list of the unread messages (283Ah)
/// or of those read (283Eh): the device's voice (2Ah, 2Bh) and light, the
/// speakers' places cleared, then a menu of the messages of that list, the
/// latest first ([`play_message`] each), and its way out (phrase A3h).
pub fn list_messages(m: &mut Machine, start: u16) -> Result<(), Bail> {
    let (list, voice) = match start {
        0x283a => (0u8, 0x2a),
        0x283e => (0xff, 0x2b),
        _ => return Err(Bail),
    };
    let mut c = Ctx::new(m);
    c.run(start, 2 + 4)?;
    c.update_situation(|t| t.messages_read_list = list);
    c.set_reg(AX, voice);
    c.call(entry::PLAY_VOICE_LOWERING_MUSIC, 0x284b)?;
    c.run(0x284b, 1)?;
    c.call(entry::CLOSE_DIALOGUE_TEXT, 0x284e)?;
    c.run(0x284e, 1)?;
    c.call(entry::COMM_RING_INCOMING_CALL, 0x2851)?;
    c.run(0x2851, 1)?;
    c.call(entry::DROP_TOLD_EVENTS, 0x2854)?;
    c.run(0x2854, 1)?;
    c.call(entry::CLEAR_SPEAKER_PLACES, 0x2857)?;

    let count = c.economy().message_count as u16;
    if count == 0 {
        // The original's `loop` would go round 65536 times.
        c.m.cpu.ip = 0x2857;
        return Err(Bail);
    }
    let messages = c.messages().list;
    let listed = |word: u16| (word as u8 ^ list) & READ == 0;
    let shown = (0..count as usize).rev().map(|i| messages[i]).filter(|&word| listed(word));
    let shown: Vec<u16> = shown.collect();
    c.run(0x2857, 12 + 6 * count as u32 + 5 * shown.len() as u32 + 9)?;
    c.update_situation(|t| t.message_subject = 0);
    let ds = c.sreg(DS);
    c.push(ds);
    c.pop();
    c.set_sreg(ES, ds);
    c.set_reg(DI, MESSAGE_MENU + 1);
    c.set_reg8(r8::AL, 0);
    c.stos(B);
    let entries = shown.iter().map(|&word| ((word & 0x3f) + MESSAGE_PHRASES, 0x290b));
    for (phrase, routine) in entries.chain([(0xa3, 0x29d4)]) {
        for word in [phrase, routine] {
            c.set_reg(AX, word);
            c.stos(W);
        }
    }
    c.set_reg(AX, 0);
    c.stos(W);
    c.set_reg(CX, 0);
    c.set_reg(SI, g::MESSAGES);
    c.set_reg(BP, MESSAGE_MENU);
    c.set_reg(BX, 0x0f66);
    c.jump(entry::PUSH_SCREEN)
}

/// `loc_0290b`: the message chosen in [`list_messages`]'s menu (row CX,
/// scrolled by the menu's first byte) played: read now, when it was
/// unread (the Emperor's demand 0Bh, its first two kinds, then marked in
/// [`g::SHIPMENT_FLAGS`]); the caller on the device, if another was, with
/// their voice; the sentence said, and the way to hang up
/// ([`super::story::hang_up`]).
pub fn play_message(m: &mut Machine, start: u16) -> Result<(), Bail> {
    entered(start, 0x290b)?;
    let mut c = Ctx::new(m);
    let scrolled = (c.byte(MESSAGE_MENU + 1) as i8 as u16) >> 2;
    let row = c.reg(CX).wrapping_add(scrolled).wrapping_add(1);
    let list = c.situation().messages_read_list;
    // From the last message back to the row'th of the list shown.
    let mut at = g::MESSAGES + 2 * c.economy().message_count as u16;
    let mut looked = 0;
    let mut left = row;
    while left != 0 {
        at = at.wrapping_sub(2);
        looked += 4;
        if (c.byte(at) ^ list) & READ == 0 {
            looked += 1;
            left -= 1;
        }
        if at < g::MESSAGES {
            return Err(Bail); // no such row
        }
    }
    let word = c.word(at);
    let message = (word & 0x3f) as u8;
    let param = (word >> 8) as u8;
    let unread = list == 0;
    let demand = unread && message == 0x0b;
    let late = demand && param.wrapping_sub(2) < 2;
    let caller = c.conversation().caller;
    let cost = 11 + looked + 5 + if unread { 4 } else { 0 } + if demand { 3 + late as u32 } else { 0 } + 3;
    let other = message != caller;
    c.run(start, cost + if other { 2 } else { 0 })?;
    c.set_reg(CX, 0);
    c.set_reg(SI, at);
    c.update_progress(|t| t.message_param = param);
    if unread {
        c.set_byte(at, word as u8 | READ);
        let left = c.economy().unread_messages.wrapping_sub(1);
        c.update_economy(|t| t.unread_messages = left);
    }
    if late {
        let flags = c.economy().shipment_flags;
        c.update_economy(|t| t.shipment_flags = flags | 0x20);
    }
    let message = message as u16;
    c.set_reg(AX, message);
    if other {
        c.save(&[AX]);
        c.call(entry::CLOSE_MESSAGE, 0x2962)?;
        c.run(0x2962, 4)?;
        c.set_reg(AX, message + 0x1a);
        c.call(entry::PLAY_VOICE_LOWERING_MUSIC, 0x296a)?;
        c.run(0x296a, 3)?;
        c.set_reg(AX, message);
        c.call(entry::COMM_OPEN_CALLER, 0x296f)?;
        c.run(0x296f, 1)?;
        c.restore(&[AX]);
    }
    c.run(0x2970, 5)?;
    c.update_situation(|t| t.message_subject = message as u8);
    let on = c.byte(g::GAME_ENDING);
    c.set_byte(g::GAME_ENDING, 0);
    c.set_reg8(r8::BL, on);
    c.save(&[BX]);
    c.call(entry::SAY_NUMBERED, 0x297d)?;
    c.run(0x297d, 1)?;
    c.call(entry::CLEAR_TEXT_STATE, 0x2980)?;
    c.run(0x2980, 4)?;
    c.set_byte(g::PICTURE_FLAGS, 0x80);
    c.set_reg(BP, 0x1ff2);
    c.set_reg(BX, 0x2997);
    c.call(entry::PUSH_SCREEN, 0x298e)?;
    c.run(0x298e, 3)?;
    c.restore(&[AX]);
    let on = c.reg8(r8::AL);
    c.set_byte(g::GAME_ENDING, on);
    c.ret()
}
