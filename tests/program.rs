//! Runs the whole program with a stand-in for DroidBridge, without a network,
//! a window, or the user's own files.
use std::{fs, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, process::{Command, Output}};

/// Installs a "package" that is a text file with a version code and name. The
/// file `end` next to its folder `bin` says how the game ends, and it does not
/// end while there is a file `wait`.
const DROIDBRIDGE: &str = r#"#!/bin/sh
here=$(dirname "$0")/..
case $1 in
unpack)
    read -r code name signer < "$2"; mkdir "$3" || exit 1
    printf 'package=com.innersloth.spacemafia\nversion_code=%s\nversion=%s\nsigner=%s\n' "$code" "$name" "$signer"
    printf 'split=split_UnityDataAssetPack.apk\nsplit=split_config.arm64_v8a.apk\n';;
patch) echo "$*" >> "$here/patched"; [ ! -e "$here/unpatchable" ] || { echo "droidbridge: it does not fit" >&2; exit 1; }; mkdir "$3";;
prepare) [ ! -e "$here/broken" ] || { echo "droidbridge: no good" >&2; exit 1; }; echo step; mkdir "$3";;
run)
    echo "$*" >> "$here/ran"; game=$2
    while [ $# -gt 0 ]; do [ "$1" != --log ] || echo "log of $game" > "$2"; shift; done
    while [ -e "$here/wait" ]; do sleep 0.05; done
    exit "$(cat "$here/end" 2>/dev/null || echo 0)";;
esac
"#;
const SIGNER: &str = "67a4df80b1d9a488ffdb100754841fd83f909c7c73df16e2468cec75ab81c58a";

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn data(&self) -> PathBuf { self.0.join(".local/share/amongusclip") }
    fn runtime(&self, version: &str) -> PathBuf {
        let dir = self.data().join("runtime").join(version.replace('.', "-"));
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("version"), version).unwrap();
        fs::write(dir.join("bin/droidbridge"), DROIDBRIDGE).unwrap();
        fs::set_permissions(dir.join("bin/droidbridge"), fs::Permissions::from_mode(0o755)).unwrap();
        dir
    }
    fn package(&self, code: u32, signer: &str) -> String {
        let path = self.0.join(format!("{code}.xapk"));
        fs::write(&path, format!("{code} 2026.1.{code} {signer}\n")).unwrap();
        path.to_str().unwrap().into()
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_amongusclip"));
        command.args(args).env("HOME", &self.0).env("AMONGUSCLIP_HIDDEN", "1")
            .env_remove("XDG_DATA_HOME").env_remove("XDG_CONFIG_HOME").env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
        command
    }
    fn run(&self, args: &[&str]) -> Output { self.command(args).output().unwrap() }
    fn good(&self, args: &[&str]) -> String {
        let done = self.run(args);
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap()
    }
    fn bad(&self, args: &[&str]) -> String {
        let done = self.run(args);
        assert_eq!(done.status.code(), Some(1));
        String::from_utf8(done.stderr).unwrap()
    }
}
impl Drop for Home { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

#[test]
fn it_tells_about_itself() {
    let home = Home::new("about");
    assert_eq!(home.good(&["--version"]), format!("AmongUsClip {}\n", env!("CARGO_PKG_VERSION")));
    assert!(home.good(&["--help"]).starts_with("Usage: amongusclip"));
    assert!(home.good(&["--licenses"]).contains("MIT"));
    assert!(home.bad(&["--fly"]).contains("Unknown option --fly"));
    assert!(home.bad(&["--no-update", "--source", "http://example.com"]).contains("https://"));
}

#[test]
fn a_package_is_installed_and_played() {
    let home = Home::new("play");
    let runtime = home.runtime("1.0.0");
    let package = home.package(7, SIGNER);
    home.good(&["--no-update", "--practice", "--size", "800x600", "--file", &package]);
    let ran = fs::read_to_string(runtime.join("ran")).unwrap();
    for part in ["--size 800x600", "--option practice", "amongusclip/save-practice"] { assert!(ran.contains(part), "{ran}"); }
    assert!(!ran.contains("--host") && !ran.contains("--google"));
    assert!(home.data().join("last.log").exists() && !home.data().join("last-crash.log").exists());
    assert!(home.good(&["--version"]).ends_with("DroidBridge 1.0.0\nAmong Us 2026.1.7\n"));
    // It is there now, so the file is not needed again.
    home.good(&["--no-update", "--practice"]);
    assert_eq!(fs::read_to_string(runtime.join("ran")).unwrap().lines().count(), 2);
}

#[test]
fn a_package_of_someone_else_is_not_installed() {
    let home = Home::new("fake");
    home.runtime("1.0.0");
    let package = home.package(7, "00");
    assert!(home.bad(&["--no-update", "--practice", "--file", &package]).contains("not signed by Innersloth"));
    assert_eq!(fs::read_dir(home.data().join("games")).unwrap().count(), 0);
}

#[test]
fn a_new_droidbridge_that_crashes_is_put_aside() {
    let home = Home::new("older");
    let (old, new) = (home.runtime("1.0.0"), home.runtime("1.1.0"));
    fs::write(new.join("end"), "3").unwrap();
    let package = home.package(7, SIGNER);
    home.good(&["--no-update", "--practice", "--file", &package]);
    assert!(new.join("rejected").exists() && old.join("ran").exists());
    assert!(home.data().join("last-crash.log").exists());
}

#[test]
fn a_new_game_that_crashes_is_put_aside() {
    let home = Home::new("game");
    let runtime = home.runtime("1.0.0");
    let (first, second) = (home.package(7, SIGNER), home.package(8, SIGNER));
    home.good(&["--no-update", "--practice", "--file", &first]);
    // As after a minute of playing.
    fs::write(home.data().join("games/7/1-0-0/played"), "").unwrap();
    fs::write(runtime.join("end"), "3").unwrap();
    let error = home.bad(&["--no-update", "--practice", "--file", &second]);
    assert!(error.contains("Among Us 2026.1.8 does not start") && error.contains("Among Us stopped unexpectedly"), "{error}");
    let last = fs::read_to_string(runtime.join("ran")).unwrap();
    assert!(last.lines().last().unwrap().contains("/games/7/"));
}

#[test]
fn plugins_are_listed_and_blamed_for_crashes() {
    let home = Home::new("plugins");
    let (old, new) = (home.runtime("1.0.0"), home.runtime("1.1.0"));
    assert!(home.good(&["--plugins"]).ends_with("plugins:\n  zoom (Zoom 1.0 by AmongUsClip): off, comes with AmongUsClip\n"));
    let plugin = home.data().join("plugins/hello");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join("plugin.json"), r#"{"id": "hello", "version": "1.0", "name": "Hello", "authors": ["Me"], "depends": {"droidbridge": ">=1.0"}}"#).unwrap();
    assert!(home.good(&["--plugins"]).contains("hello (Hello 1.0 by Me): not usable: it has neither a plugin.so nor a .ddbpatch file"));
    fs::write(plugin.join("plugin.so"), b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\xb7\0").unwrap();
    assert!(home.good(&["--plugins"]).contains("hello (Hello 1.0 by Me): on\n"));

    let package = home.package(7, SIGNER);
    fs::write(new.join("end"), "3").unwrap();
    let error = home.bad(&["--no-update", "--practice", "--file", &package]);
    assert!(error.contains("One of your plugins may be the reason"), "{error}");
    assert!(!new.join("rejected").exists() && !old.join("ran").exists());
    // Without them it is the fault of the new DroidBridge.
    home.good(&["--no-update", "--practice", "--no-plugins"]);
    assert!(new.join("rejected").exists() && old.join("ran").exists());

    home.good(&["--plugin-off", "hello"]);
    assert!(home.good(&["--plugins"]).contains("hello (Hello 1.0 by Me): off\n"));
    assert!(home.bad(&["--plugin-on", "bye"]).contains("There is no plugin bye"));
}

#[test]
fn the_zoom_comes_with_it_and_is_off_at_first() {
    let home = Home::new("zoom");
    let says = |what: &str| { let all = home.good(&["--plugins"]); assert!(all.contains(&format!("  zoom (Zoom 1.0 by AmongUsClip): {what}, comes with AmongUsClip\n")), "{all}"); };
    says("off");
    home.good(&["--plugin-on", "zoom"]);
    says("on");
    // A crash is not its fault, so a new DroidBridge is still put aside.
    let (old, new) = (home.runtime("1.0.0"), home.runtime("1.1.0"));
    fs::write(new.join("end"), "3").unwrap();
    home.good(&["--no-update", "--practice", "--file", &home.package(7, SIGNER)]);
    assert!(new.join("rejected").exists() && old.join("ran").exists());
    home.good(&["--plugin-off", "zoom"]);
    says("off");
    // Someone's own takes its place.
    let plugin = home.data().join("plugins/mine");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join("plugin.json"), r#"{"id": "zoom", "version": "9"}"#).unwrap();
    fs::write(plugin.join("plugin.so"), b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\xb7\0").unwrap();
    assert!(home.good(&["--plugins"]).ends_with("plugins:\n  zoom (zoom 9): on\n"));
}

#[test]
fn plugins_change_the_games_files() {
    let home = Home::new("plugin-files");
    let runtime = home.runtime("1.0.0");
    let plugin = home.data().join("plugins/files");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join("plugin.json"), r#"{"id": "files", "version": "1.0", "depends": {"droidbridge": "1.0.x"}}"#).unwrap();
    let mut patch = zip::ZipWriter::new(fs::File::create(plugin.join("a.ddbpatch")).unwrap());
    patch.start_file("patch", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut patch, b"version_code=7\nadd 00 base.apk/x\n").unwrap();
    patch.finish().unwrap();

    let package = home.package(7, SIGNER);
    let copies = || fs::read_dir(home.data().join("games/7")).unwrap().flatten().filter(|entry| entry.path().is_dir()).map(|entry| entry.file_name().into_string().unwrap()).collect::<Vec<_>>();
    // If it does not work, the game is played as it is.
    fs::write(runtime.join("unpatchable"), "").unwrap();
    let done = home.run(&["--no-update", "--practice", "--file", &package]);
    assert!(done.status.success() && String::from_utf8_lossy(&done.stderr).contains("is not used: Among Us 2026.1.7 could not be prepared: it does not fit"));
    assert_eq!(copies(), ["1-0-0"]);

    fs::remove_file(runtime.join("unpatchable")).unwrap();
    home.good(&["--no-update", "--practice"]);
    let last = |what: &str| fs::read_to_string(runtime.join(what)).unwrap().lines().last().unwrap().to_string();
    assert!(last("patched").ends_with("/000-files.ddbpatch"), "{}", last("patched"));
    assert!(last("ran").contains("/games/7/1-0-0-"), "{}", last("ran"));
    assert_eq!(copies().len(), 2);
    assert!(home.good(&["--plugin-off", "files"]).contains("needs a new start of the game"));
    home.good(&["--no-update", "--practice"]);
    assert!(last("ran").contains("/games/7/1-0-0/") || last("ran").contains("/games/7/1-0-0 "));
}

#[test]
fn a_game_that_cannot_be_prepared_is_reported() {
    let home = Home::new("broken");
    let runtime = home.runtime("1.0.0");
    fs::write(runtime.join("broken"), "").unwrap();
    let package = home.package(7, SIGNER);
    assert!(home.bad(&["--no-update", "--practice", "--file", &package]).contains("could not be prepared: no good"));
    assert!(!home.data().join("games/7/new.part").exists());
}

#[test]
fn installing_and_removing_leaves_only_the_saves() {
    let home = Home::new("install");
    home.runtime("1.0.0");
    let package = home.package(7, SIGNER);
    home.good(&["--no-update", "--install", "--file", &package]);
    let (entry, program) = (home.0.join(".local/share/applications/amongusclip.desktop"), home.0.join(".local/bin/amongusclip"));
    assert!(fs::read_to_string(&entry).unwrap().contains(&format!("Exec=\"{}\" --practice", program.display())));
    assert!(program.exists());
    home.good(&["--no-update", "--practice"]);
    home.good(&["--uninstall"]);
    assert!(!entry.exists() && !program.exists() && !home.data().join("games").exists() && !home.data().join("runtime").exists());
    assert!(home.data().join("save-practice").exists());
}

#[test]
fn an_installed_copy_renews_the_menu_entries() {
    let home = Home::new("entries");
    home.runtime("1.0.0");
    let package = home.package(7, SIGNER);
    home.good(&["--no-update", "--install", "--file", &package]);
    home.good(&["--no-update", "--install", "--profile", "second"]);
    let folder = home.0.join(".local/share/applications");
    let (main, second, program) = (folder.join("amongusclip.desktop"), folder.join("amongusclip-second.desktop"), home.0.join(".local/bin/amongusclip"));
    let texts = || [&main, &second].map(|path| fs::read_to_string(path).unwrap());
    let new = texts();
    // As another version left them, and one without the option in the command.
    fs::write(&main, new[0].replace(" --entry ", " --entry 0")).unwrap();
    let command = new[1].lines().find(|line| line.starts_with("Exec=")).unwrap();
    fs::write(&second, new[1].replacen(command, command.split(" --entry").next().unwrap(), 1)).unwrap();
    fs::write(&program, "old").unwrap();
    let start = || {
        let installed = home.data().join("programs/99.0.0");
        fs::create_dir_all(installed.parent().unwrap()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_amongusclip"), &installed).unwrap();
        let mut command = home.command(&["--no-update", "--practice", "--entry", "123"]);
        let mut other = std::process::Command::new(&installed);
        other.args(command.get_args()).env_clear().envs(command.get_envs().filter_map(|(name, value)| Some((name, value?))));
        command = other;
        let done = command.output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    };
    start();
    assert_eq!(texts(), new);
    assert_eq!(fs::read(&program).unwrap(), fs::read(env!("CARGO_BIN_EXE_amongusclip")).unwrap());
    // What the user changed stays, and a removed entry does not come back.
    let own = new[0].replace("Name=Among Us\n", "Name=Sus\n");
    fs::write(&main, &own).unwrap();
    fs::remove_file(&second).unwrap();
    start();
    assert_eq!(fs::read_to_string(&main).unwrap(), own);
    assert!(!second.exists() && fs::read_dir(&folder).unwrap().flatten().all(|entry| !entry.file_name().to_string_lossy().starts_with(".among")));
}

#[test]
fn only_one_copy_runs_at_a_time() {
    let home = Home::new("twice");
    fs::create_dir_all(home.data()).unwrap();
    let lock = fs::File::create(home.data().join("lock")).unwrap();
    lock.lock().unwrap();
    assert!(home.bad(&["--no-update"]).contains("already running"));
}

#[test]
fn two_profiles_play_at_the_same_time() {
    let home = Home::new("profiles");
    let runtime = home.runtime("1.0.0");
    let package = home.package(7, SIGNER);
    home.good(&["--no-update", "--install", "--file", &package]);
    home.good(&["--no-update", "--install", "--profile", "second"]);
    let entry = |name: &str| home.0.join(".local/share/applications").join(name);
    assert!(fs::read_to_string(entry("amongusclip-second.desktop")).unwrap().contains(" --profile second --voice\n"));

    fs::write(runtime.join("wait"), "").unwrap();
    let ran = || fs::read_to_string(runtime.join("ran")).unwrap_or_default();
    let begins = |args: &[&str], games: usize| {
        let game = home.command(args).stderr(std::process::Stdio::piped()).spawn().unwrap();
        for _ in 0..200 { if ran().lines().count() >= games { break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
        assert_eq!(ran().lines().count(), games, "it does not start");
        game
    };
    let first = begins(&["--no-update", "--practice"], 1);
    let second = begins(&["--no-update", "--practice", "--profile", "second"], 2);
    let both = ran();
    let lines: Vec<_> = both.lines().collect();
    assert!(lines[0].contains("--title Among Us --size") && lines[0].contains("amongusclip/save-practice "), "{both}");
    assert!(lines[1].contains("--title Among Us (second) --size") && lines[1].contains("amongusclip/profiles/second/save-practice "), "{both}");

    // Neither can start again, and nothing they use is replaced.
    assert!(home.bad(&["--no-update", "--practice"]).contains("already running"));
    assert!(home.bad(&["--no-update", "--practice", "--profile", "second"]).contains("The profile second is already running"));
    for args in [&["--profile", "third", "--file", &package][..], &["--profile", "third", "--no-update", "--practice", "--file", &package]] { assert!(home.bad(args).contains("Close the other Among Us first")); }
    fs::remove_file(runtime.join("wait")).unwrap();
    for game in [first, second] { let done = game.wait_with_output().unwrap(); assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr)); }

    // Removing a profile from the menu leaves the rest; removing everything does not.
    home.good(&["--profile", "second", "--uninstall"]);
    assert!(!entry("amongusclip-second.desktop").exists() && entry("amongusclip.desktop").exists() && home.data().join("games/7").exists());
    home.good(&["--no-update", "--install", "--profile", "second"]);
    home.good(&["--uninstall"]);
    assert!(!entry("amongusclip-second.desktop").exists() && !entry("amongusclip.desktop").exists());
    assert!(home.data().join("profiles/second/save-practice").exists() && home.data().join("save-practice").exists());
}

#[test]
fn each_profile_has_its_own_google_account() {
    let home = Home::new("accounts");
    let account = |name: &str| home.0.join(".config/droidbridge").join(name);
    fs::create_dir_all(home.0.join(".config/droidbridge")).unwrap();
    for name in ["google.json", "google-second.json"] { fs::write(account(name), "{}").unwrap(); }
    home.good(&["--profile", "second", "--logout"]);
    assert!(account("google.json").exists() && !account("google-second.json").exists());
    home.good(&["--logout"]);
    assert!(!account("google.json").exists());
}

#[test]
fn the_program_in_its_place_is_brought_up_to_date() {
    let home = Home::new("renew");
    home.runtime("1.0.0");
    let package = home.package(7, SIGNER);
    home.good(&["--no-update", "--install", "--file", &package]);
    let (place, newer) = (home.0.join(".local/bin/amongusclip"), home.data().join("programs/9.9.9"));
    fs::write(&place, "an older one").unwrap();
    home.good(&["--no-update", "--practice"]);
    assert_eq!(fs::read(&place).unwrap(), b"an older one"); // Only a downloaded one may replace it.
    fs::create_dir_all(newer.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_amongusclip"), &newer).unwrap();
    let done = Command::new(&newer).args(["--no-update", "--practice"]).env("HOME", &home.0).env("AMONGUSCLIP_HIDDEN", "1").env_remove("XDG_DATA_HOME").env_remove("XDG_CONFIG_HOME")
        .env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    assert!(fs::read(&place).unwrap() == fs::read(&newer).unwrap());
}
