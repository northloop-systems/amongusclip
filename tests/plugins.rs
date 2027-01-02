//! Builds the parts of plugins that are for the game's processor.
use std::{path::{Path, PathBuf}, process::Command};

fn rustc() -> Command {
    let mut rustc = Command::new(std::env::var_os("RUSTC").unwrap_or("rustc".into()));
    rustc.arg("--edition=2021").current_dir(env!("CARGO_MANIFEST_DIR"));
    rustc
}
fn out(name: &str) -> PathBuf { Path::new(env!("CARGO_TARGET_TMPDIR")).join(name) }

/// These parts need nothing of the game, and run here too.
#[test]
fn instructions_are_moved_correctly() {
    run("arm");
}
#[test]
fn free_memory_is_found() { run("maps"); }
#[test]
fn pictures_are_drawn() { run("draw"); }

fn run(part: &str) {
    let (library, tests) = (out(&format!("lib{part}.rlib")), out(&format!("{part}-tests")));
    assert!(rustc().arg("--crate-type=rlib").arg(format!("patch/{part}.rs")).args(["-Dwarnings", "-o"]).arg(&library).status().unwrap().success());
    assert!(rustc().arg("--test").arg(format!("patch/tests/{part}.rs")).args(["-Dwarnings", "--extern"]).arg(format!("{part}={}", library.display())).arg("-o").arg(&tests).status().unwrap().success());
    let done = Command::new(tests).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stdout));
}

/// With the command from docs/plugins.md.
#[test]
fn the_example_can_be_built() {
    let guide = include_str!("../docs/plugins.md");
    let command = guide.lines().find_map(|line| line.trim().strip_prefix("rustc ")).unwrap().split_once(" plugin.rs").unwrap().0;
    let plugin = out("hello.so");
    let done = rustc().args(command.split(' ').filter(|part| *part != "--edition=2021")).args(["examples/hello/plugin.rs", "-Dwarnings", "-Astatic_mut_refs", "-o"]).arg(&plugin).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    assert_eq!(std::fs::read(plugin).unwrap()[16..20], [3, 0, 183, 0]);
}
