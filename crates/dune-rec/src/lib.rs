//! Recompiled routines of DNCDPRG.EXE (seg000), for [`pc::rec`].
//!
//! `src/generated.rs` is produced by `dune-lift` from your own copy of the
//! game and is game-derived: it is git-ignored and must not be shared. It
//! is compiled by a crate of its own (`dune-gen`), so that a change to a
//! hand port doesn't compile its 17 MB again.
//!
//! ```sh
//! cargo run --release -p lift -- --exe GAME/DNCDPRG.EXE \
//!     --lst ../dune-lift/DNCDPRG.lst --cov cov-*.txt \
//!     --out crates/dune-rec/src/generated.rs
//! ```
//!
//! [`hand`] holds hand-written, readable ports; each replaces the generated
//! routine with the same entry.
//!
//! `src/generated_{vga,music,sound,silent}.rs`, when present, are the drivers the
//! game loads, lifted from their segments (`dune-run --dump-drivers`, then
//! `dune-lift --raw`): game-derived and git-ignored too.

use std::sync::OnceLock;

pub use pc::rec::{Bail, Routine};

pub mod hand;

use dune_gen as gen_tables;
pub use dune_gen::{Driver, drivers};

/// The hand-written ports in use: all of them, none with `REC_NO_HAND=1`
/// in the environment, or all but the entries in `REC_HAND_SKIP` (hex,
/// comma-separated): to tell whether a difference comes from one.
fn hand_ports() -> &'static [(u16, Routine, &'static str)] {
    static PORTS: OnceLock<&'static [(u16, Routine, &'static str)]> = OnceLock::new();
    PORTS.get_or_init(|| {
        if std::env::var_os("REC_NO_HAND").is_some_and(|v| v == "1") {
            return &[];
        }
        let Ok(skip) = std::env::var("REC_HAND_SKIP") else { return hand::ROUTINES };
        let skip: Vec<u16> = skip.split(',').filter_map(|s| u16::from_str_radix(s.trim(), 16).ok()).collect();
        Vec::leak(hand::ROUTINES.iter().copied().filter(|r| !skip.contains(&r.0)).collect())
    })
}

/// Every routine by seg000 entry offset: the hand-written ports, and the
/// generated routines for the rest.
pub fn routines() -> &'static [(u16, Routine)] {
    static ALL: OnceLock<Vec<(u16, Routine)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<(u16, Routine)> =
            gen_tables::routines().iter().filter(|(e, _)| !hand_ports().iter().any(|h| h.0 == *e)).copied().collect();
        all.extend(hand_ports().iter().map(|&(e, f, _)| (e, f)));
        all.sort_by_key(|r| r.0);
        all
    })
}

/// Every block leader of the generated code, with a routine to resume in
/// (a hand port's for [`hand::RESUMES`], unless `REC_NO_HAND=1`).
pub fn leaders() -> &'static [(u16, Routine)] {
    static ALL: OnceLock<Vec<(u16, Routine)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let hand = std::env::var_os("REC_NO_HAND").is_none_or(|v| v != "1");
        gen_tables::leaders()
            .iter()
            .map(|&(e, f)| match hand::RESUMES.iter().find(|r| r.0 == e) {
                Some(&(_, h, _)) if hand => (e, h),
                _ => (e, f),
            })
            .collect()
    })
}

/// The block leaders where a hand port resumes ([`hand::RESUMES`]; none
/// with `REC_NO_HAND=1`).
pub fn hand_resumes() -> Vec<u16> {
    if std::env::var_os("REC_NO_HAND").is_some_and(|v| v == "1") {
        return Vec::new();
    }
    hand::RESUMES.iter().map(|r| r.0).collect()
}

/// Listing names of the routines, by entry offset.
pub fn names() -> &'static [(u16, &'static str)] {
    static ALL: OnceLock<Vec<(u16, &'static str)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = gen_tables::names().to_vec();
        for &(e, _, n) in hand::ROUTINES {
            if !all.iter().any(|r| r.0 == e) {
                all.push((e, n));
            }
        }
        all.sort_by_key(|r| r.0);
        all
    })
}

/// Whether the routine at `entry` is a hand-written port.
pub fn is_hand(entry: u16) -> bool {
    hand_ports().iter().any(|h| h.0 == entry)
}
