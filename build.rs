//! Builds patch/ and plugins/ for the game's processor, and collects patches/. It needs
//! `rustup target add aarch64-linux-android`, but no Android tools.
use std::{env, fs, path::Path, process::Command};

/// The file patches as (version code, name, contents), in order of their names.
fn file_patches(out: &Path) {
    println!("cargo:rerun-if-changed=patches");
    let mut files: Vec<_> = fs::read_dir("patches").unwrap().map(|e| fs::canonicalize(e.unwrap().path()).unwrap()).filter(|p| p.extension().is_some_and(|e| e == "ddbpatch")).collect();
    files.sort();
    let list: String = files.iter().map(|path| {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let (code, name) = name.split_once('-').and_then(|(code, name)| Some((code.parse::<u64>().ok()?, name))).expect("a file patch is not called VERSIONCODE-NAME.ddbpatch");
        format!("({code}, {name:?}, include_bytes!({:?})),", path.to_str().unwrap())
    }).collect();
    fs::write(out.join("patches.rs"), format!("&[{list}]")).unwrap();
}

fn main() {
    println!("cargo:rerun-if-changed=patch");
    println!("cargo:rerun-if-env-changed=HOME");
    let out = env::var("OUT_DIR").unwrap();
    file_patches(Path::new(&out));
    let out = Path::new(&out);
    library("patch", "patch/lib.rs", &out.join("patch.so"));
    // Plugins that come with the program.
    println!("cargo:rerun-if-changed=plugins");
    library("zoom", "plugins/zoom/plugin.rs", &out.join("zoom.so"));
}

fn library(name: &str, source: &str, out: &Path) {
    let status = Command::new(env::var("RUSTC").unwrap())
        .args(["--edition=2021", "--crate-type=cdylib", "--target=aarch64-linux-android", "-Dwarnings", "-Astatic_mut_refs", "-Copt-level=2", "-Cpanic=abort", "-Cstrip=symbols",
            "-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Cdefault-linker-libraries=no", "-Clink-arg=-zdefs"])
        .arg(format!("--crate-name={name}")).arg(format!("-Clink-arg=--soname={name}.so")).arg(source)
        // Keep the folders of the computer that builds out of the program.
        .arg(format!("--remap-path-prefix={}=/build", env::var("HOME").unwrap())).arg("-o")
        .arg(out).status().unwrap();
    assert!(status.success(), "{name} does not build; is the Rust target aarch64-linux-android installed?");
}
