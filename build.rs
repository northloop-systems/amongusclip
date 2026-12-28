//! Builds patch/ for the game's processor. It needs `rustup target add
//! aarch64-linux-android`, but no Android tools.
use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=patch");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("patch.so");
    let status = Command::new(env::var("RUSTC").unwrap())
        .args(["--edition=2021", "--crate-type=cdylib", "--crate-name=patch", "--target=aarch64-linux-android", "-Dwarnings", "-Astatic_mut_refs", "-Copt-level=2", "-Cpanic=abort", "-Cstrip=symbols",
            "-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Cdefault-linker-libraries=no", "-Clink-arg=--soname=patch.so", "-Clink-arg=-zdefs", "patch/lib.rs", "-o"])
        .arg(&out).status().unwrap();
    assert!(status.success(), "the patch does not build; is the Rust target aarch64-linux-android installed?");
}
