//! The licenses of this program and of the Rust crates in it.
use std::io::{self, Write};

const MINE: &str = include_str!("../LICENSE");
/// Written by the test below.
const OTHERS: &str = include_str!("../THIRD_PARTY.md");

pub fn print() {
    // Whoever reads this may stop halfway.
    let _ = write!(io::stdout(), "{MINE}\n{OTHERS}");
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::{Path, PathBuf}, process::Command};

    const HEAD: &str = "\
# Other people's work

AmongUsClip's own code is under the [MIT license](LICENSE). The license does not
cover Among Us, its name, pictures or sounds: they belong to Innersloth LLC, and
none of them are in this program. AmongUsClip is not made, endorsed or sponsored
by Innersloth.

AmongUsClip downloads [DroidBridge](https://github.com/northloop-systems/droidbridge),
which contains more programs, such as QEMU and OpenJDK. Their licenses are in its
own `THIRD_PARTY.md` and `licenses` folder, in `~/.local/share/amongusclip/runtime`.

These Rust crates are part of the program. Where there is a choice, any of the
licenses can be used. `amongusclip --licenses` prints this file.

";

    /// Also in the folders below, for code that a crate brings along.
    fn license_files(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { license_files(&path, found); }
            else if path.extension().is_none_or(|e| e != "rs") && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| ["LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"].iter().any(|start| n.to_uppercase().starts_with(start))) { found.push(path); }
        }
    }

    fn current() -> String {
        let done = Command::new(env!("CARGO")).args(["metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", "x86_64-unknown-linux-gnu"]).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let all: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
        let mut list = HEAD.to_string();
        let mut texts: Vec<(String, BTreeSet<String>)> = Vec::new();
        for package in all["packages"].as_array().unwrap() {
            if package["source"].is_null() { continue; } // It is ours.
            let name = format!("{} {}", package["name"].as_str().unwrap(), package["version"].as_str().unwrap());
            list += &format!("- {name}: {}, <{}>\n", package["license"].as_str().expect("a crate names no license"), package["repository"].as_str().unwrap_or("https://crates.io"));
            let mut files = Vec::new();
            license_files(Path::new(package["manifest_path"].as_str().unwrap()).parent().unwrap(), &mut files);
            files.sort();
            for file in files {
                let text = fs::read_to_string(file).unwrap().replace("\r\n", "\n").trim_end().to_string();
                match texts.iter_mut().find(|t| t.0 == text) { Some(known) => { known.1.insert(name.clone()); } None => texts.push((text, [name.clone()].into())) }
            }
        }
        list += "- Rust's standard library: MIT OR Apache-2.0, <https://github.com/rust-lang/rust>\n";
        for (text, names) in texts { list += &format!("\n## {}\n\n````text\n{text}\n````\n", names.into_iter().collect::<Vec<_>>().join(", ")); }
        list
    }

    /// To write the list again: UPDATE_LICENSES=1 cargo test licenses
    #[test]
    fn the_list_of_licenses_is_complete() {
        let current = current();
        if std::env::var_os("UPDATE_LICENSES").is_some() { fs::write("THIRD_PARTY.md", &current).unwrap(); return; }
        assert!(super::OTHERS == current, "THIRD_PARTY.md is out of date; run UPDATE_LICENSES=1 cargo test licenses");
    }
}
