//! Runs the game with DroidBridge, which knows nothing about Among Us. What the
//! game needs beyond Android is here and in patch/.
use crate::{google, voice, Result};
use std::{fs, io::{BufRead, BufReader}, net::ToSocketAddrs, os::unix::{fs::OpenOptionsExt, process::CommandExt}, path::{Path, PathBuf}, process::{Command, Stdio}, time::Duration};

pub const PACKAGE: &str = "com.innersloth.spacemafia";
/// SHA-256 of Innersloth's signing certificate.
const SIGNER: &str = "67a4df80b1d9a488ffdb100754841fd83f909c7c73df16e2468cec75ab81c58a";
/// AmongUsClip's changes to the running game, built from patch/.
const PATCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/patch.so"));
/// Changes to the game's files, from patches/: (version code, name, contents).
/// Each fits only that version.
pub const FILE_PATCHES: &[(u64, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/patches.rs"));
/// Innersloth's, Epic's and Unity's servers for the game.
const SERVERS: [&str; 7] = ["api.epicgames.dev", "backend.innersloth.com", "matchmaker.among.us", "matchmaker-eu.among.us", "matchmaker-as.among.us",
    "www.innersloth.com", "6b8b0d91-4a20-4a00-a3e4-4da4a883a5f0.client-api.unity3dusercontent.com"];

/// For tests: no window and no sound.
pub fn hidden() -> bool { std::env::var_os("AMONGUSCLIP_HIDDEN").is_some() }

fn command(runtime: &Path, what: &str) -> Command {
    let mut command = Command::new(runtime.join("bin/droidbridge"));
    command.arg(what).stdin(Stdio::null());
    if hidden() { command.env("DDB_HIDDEN", "1"); }
    // SAFETY: prctl is safe between fork and exec.
    unsafe { command.pre_exec(|| { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM); Ok(()) }); }
    command
}
fn problem(text: &[u8]) -> String { String::from_utf8_lossy(text).trim().trim_start_matches("droidbridge: ").into() }

/// Unpack a package. Trust comes from Innersloth's signature on every APK, not
/// from the site that served it. Returns the version code and name.
pub fn unpack(runtime: &Path, from: &Path, to: &Path) -> Result<(u64, String)> {
    let done = command(runtime, "unpack").args([from, to]).output()?;
    if !done.status.success() { return Err(problem(&done.stderr).into()); }
    identify(std::str::from_utf8(&done.stdout)?)
}
fn identify(text: &str) -> Result<(u64, String)> {
    let value = |name: &str| text.lines().filter_map(|l| l.split_once('=')).find(|l| l.0 == name).map(|l| l.1).ok_or("DroidBridge did not say what the package is");
    if value("package")? != PACKAGE { return Err("it is another app".into()); }
    if value("signer")? != SIGNER { return Err("it is not signed by Innersloth".into()); }
    for part in ["split_UnityDataAssetPack.apk", "split_config.arm64_v8a.apk"] {
        if !text.lines().any(|l| l.strip_prefix("split=") == Some(part)) { return Err("it is not a complete Among Us for ARM64 phones".into()); }
    }
    Ok((value("version_code")?.parse()?, value("version")?.into()))
}

/// Apply file patches to unpacked APKs, into the new folder `to`.
pub fn patch(runtime: &Path, apks: &Path, patches: &[PathBuf], to: &Path) -> Result<()> {
    let done = command(runtime, "patch").args([apks, to]).args(patches).output()?;
    if done.status.success() { Ok(()) } else { Err(problem(&done.stderr).into()) }
}

/// Make unpacked APKs ready to run, in the new folder `to`.
pub fn prepare(runtime: &Path, apks: &Path, to: &Path, say: &mut dyn FnMut(&str)) -> Result<()> {
    let mut child = command(runtime, "prepare").args([apks, to]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // It writes its complaint just before it ends, and that fits in the pipe.
    for line in BufReader::new(child.stdout.take().ok_or("no output")?).lines() { say(&line?); }
    let done = child.wait_with_output()?;
    if done.status.success() { Ok(()) } else { Err(problem(&done.stderr).into()) }
}

pub struct Session<'a> { pub runtime: &'a Path, pub game: &'a Path, pub data: &'a Path, pub log: &'a Path, pub practice: bool, /** With voice chat, and the BetterCrewLink to start for it. */ pub voice: Option<Option<&'a Path>>, pub size: &'a str }
pub enum End { Closed, Crashed }

impl Session<'_> {
    pub fn play(&self) -> Result<End> {
        let save = self.data.join(if self.practice { "save-practice" } else { "save" });
        crate::private_dir(&save)?;
        let (patch, token) = (self.data.join("patch.so"), self.data.join("sign-in"));
        fs::write(&patch, PATCH)?;
        let _ = fs::remove_file(&token);
        let mut command = command(self.runtime, "run");
        command.arg(self.game).args(["--title", "Among Us", "--size", self.size]).arg("--save").arg(&save).arg("--patch").arg(&patch).arg("--log").arg(self.log)
            // The game's own activity only adds Epic's library, which the engine loads itself.
            .args(["--activity", "com.unity3d.player.UnityPlayerActivity", "--skip-library", "EOSSDK"]);
        if self.practice { command.args(["--option", "practice"]); }
        else if (SERVERS[0], 443).to_socket_addrs().is_err() {
            eprintln!("There is no internet connection. Playing offline.");
            command.args(["--option", "offline"]);
        } else {
            for server in SERVERS { command.args(["--host", server]); }
            if google::saved() {
                command.arg("--google").arg(&token);
                let token = token.clone();
                std::thread::spawn(move || for first in std::iter::once(true).chain(std::iter::repeat(false)) {
                    // The game gets only the ID token that its own Google login asks for.
                    if let Err(error) = google::mint(&token) {
                        eprintln!("Google sign-in failed: {error}");
                        // DroidBridge waits for the first file; an empty one means no account.
                        if first { let _ = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&token); }
                    }
                    std::thread::sleep(Duration::from_secs(2700)); // Google's tokens last an hour.
                });
            }
        }
        command.stdout(Stdio::null());
        let voice = self.voice.and_then(|app| voice::start(app).inspect_err(|error| eprintln!("There is no voice chat: {error}")).ok()).map(|(voice, pipe)| {
            command.args(["--option", "voice"]).stdout(pipe);
            voice
        });
        let done = command.stderr(Stdio::piped()).spawn()?.wait_with_output();
        drop(command); // It holds the pipe too.
        drop(voice);
        let _ = fs::remove_file(&token);
        let done = done?;
        match done.status.code() { Some(0) => Ok(End::Closed), Some(3) => Ok(End::Crashed), _ => Err(problem(&done.stderr).into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_real_game_is_accepted() {
        let good = format!("package={PACKAGE}\nversion_code=7794\nversion=2026.12.1\nsigner={SIGNER}\nsplit=split_UnityDataAssetPack.apk\nsplit=split_config.arm64_v8a.apk\n");
        assert_eq!(identify(&good).unwrap(), (7794, "2026.12.1".into()));
        for (from, to) in [(PACKAGE, "com.example"), (SIGNER, "00"), ("split=split_config.arm64_v8a.apk\n", "")] { assert!(identify(&good.replace(from, to)).is_err()); }
    }

    #[test]
    fn the_patch_is_a_library_for_the_game() {
        assert_eq!(PATCH[..4], *b"\x7fELF");
        assert_eq!(PATCH[18], 183); // AArch64
    }
}
