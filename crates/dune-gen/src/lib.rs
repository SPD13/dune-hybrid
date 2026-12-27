//! What `dune-lift` generates from DNCDPRG.EXE and the drivers it loads
//! (`crates/dune-rec/src/generated*.rs`: game-derived, git-ignored, never
//! shared), compiled apart from the hand ports (`dune-rec`): it depends on
//! [`pc`] alone, and compiling it takes minutes.

use pc::rec::Routine;

#[cfg(has_generated)]
#[allow(clippy::all, unused_mut, unused_variables, unused_imports, unused_parens, unreachable_code, non_snake_case)]
#[path = "../../dune-rec/src/generated.rs"]
mod generated;

/// A lifted driver: what [`pc::rec::Rec::with_driver`] takes.
pub struct Driver {
    pub name: &'static str,
    pub routines: &'static [(u16, Routine)],
    pub leaders: &'static [(u16, Routine)],
    pub names: &'static [(u16, &'static str)],
    /// The code bytes it was lifted from (ranges, FNV-1a hash).
    pub code: (&'static [(u16, u16)], u64),
    /// `DS:` offset of the word holding its segment (the segment of its
    /// table's first far pointer, as seg000:e5e5, e7ce, e775 load them).
    pub seg_at: u16,
}

macro_rules! driver {
    ($cfg:ident, $module:ident, $path:literal, $name:literal, $seg_at:literal) => {
        #[cfg($cfg)]
        #[allow(clippy::all, dead_code, unused_mut, unused_variables, unused_imports, unused_parens, unreachable_code, non_snake_case)]
        #[path = $path]
        mod $module;
        #[cfg($cfg)]
        fn $module() -> Option<Driver> {
            Some(Driver {
                name: $name,
                routines: $module::ROUTINES,
                leaders: $module::LEADERS,
                names: $module::NAMES,
                code: $module::CODE,
                seg_at: $seg_at,
            })
        }
        #[cfg(not($cfg))]
        fn $module() -> Option<Driver> {
            None
        }
    };
}

driver!(has_generated_vga, generated_vga, "../../dune-rec/src/generated_vga.rs", "graphics", 0x38b7);
driver!(has_generated_music, generated_music, "../../dune-rec/src/generated_music.rs", "music", 0x396f);
driver!(has_generated_sound, generated_sound, "../../dune-rec/src/generated_sound.rs", "sound", 0x398b);

driver!(has_generated_silent, generated_silent, "../../dune-rec/src/generated_silent.rs", "silent sound", 0x398b);

/// The lifted drivers present (`src/generated_{vga,music,sound,silent}.rs`),
/// in the order of their code spaces (1, 2, ...). Without a sound card on
/// its command line the game loads the same silent driver for the music
/// and for the sound: it is a second one known for each of the two.
pub fn drivers() -> Vec<Driver> {
    let silent_music = generated_silent().map(|d| Driver { name: "silent music", seg_at: 0x396f, ..d });
    [generated_vga(), generated_music(), generated_sound(), silent_music, generated_silent()].into_iter().flatten().collect()
}

#[cfg(has_generated)]
mod tables {
    pub fn routines() -> &'static [(u16, super::Routine)] {
        super::generated::ROUTINES
    }
    pub fn leaders() -> &'static [(u16, super::Routine)] {
        super::generated::LEADERS
    }
    pub fn names() -> &'static [(u16, &'static str)] {
        super::generated::NAMES
    }
}

#[cfg(not(has_generated))]
mod tables {
    pub fn routines() -> &'static [(u16, super::Routine)] {
        &[]
    }
    pub fn leaders() -> &'static [(u16, super::Routine)] {
        &[]
    }
    pub fn names() -> &'static [(u16, &'static str)] {
        &[]
    }
}

pub use tables::{leaders, names, routines};
