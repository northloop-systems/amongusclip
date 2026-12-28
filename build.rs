//! Builds patch/ for the game's processor. It needs `rustup target add
//! aarch64-linux-android`, but no Android tools.
use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=patch");
    println!("cargo:rerun-if-env-changed=HOME");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("patch.so");
    let status = Command::new(env::var("RUSTC").unwrap())
        .args(["--edition=2021", "--crate-type=cdylib", "--crate-name=patch", "--target=aarch64-linux-android", "-Dwarnings", "-Astatic_mut_refs", "-Copt-level=2", "-Cpanic=abort", "-Cstrip=symbols",
            "-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Cdefault-linker-libraries=no", "-Clink-arg=--soname=patch.so", "-Clink-arg=-zdefs", "patch/lib.rs"])
        // Keep the folders of the computer that builds out of the program.
        .arg(format!("--remap-path-prefix={}=/build", env::var("HOME").unwrap())).arg("-o")
        .arg(&out).status().unwrap();
    assert!(status.success(), "the patch does not build; is the Rust target aarch64-linux-android installed?");
}
