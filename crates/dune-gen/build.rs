//! `../dune-rec/src/generated.rs` is written by `dune-lift` from the
//! user's own DNCDPRG.EXE and is never committed. Without it the crate is
//! empty.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_generated)");
    println!("cargo::rerun-if-changed=../dune-rec/src/generated.rs");
    if std::path::Path::new("../dune-rec/src/generated.rs").exists() {
        println!("cargo::rustc-cfg=has_generated");
    }
    // The lifted drivers (`dune-lift --raw`).
    for d in ["vga", "music", "sound", "silent"] {
        println!("cargo::rustc-check-cfg=cfg(has_generated_{d})");
        println!("cargo::rerun-if-changed=../dune-rec/src/generated_{d}.rs");
        if std::path::Path::new(&format!("../dune-rec/src/generated_{d}.rs")).exists() {
            println!("cargo::rustc-cfg=has_generated_{d}");
        }
    }
}
