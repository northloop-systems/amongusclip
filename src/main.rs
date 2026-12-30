//! AmongUsClip: fetches DroidBridge and the official Among Us package, prepares
//! the game once and runs it. Neither is part of this program.
mod bridge;
mod game;
mod google;
mod licenses;
mod menu;
mod net;
mod plugins;
mod progress;
mod runtime;
mod update;
mod voice;

use progress::Progress;
use std::{env, fs, io, os::unix::fs::DirBuilderExt, path::{Path, PathBuf}};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "\
Usage: amongusclip [OPTIONS]        download, update and play Among Us
  --practice          straight into an offline practice match, with a separate save
  --voice             with voice chat: starts BetterCrewLink too (138 MB to download once)
  --size WIDTHxHEIGHT window size (default 1280x720)
  --file PATH         install this .xapk/.apkm file or folder of APKs instead of downloading
  --source URL        download from here from now on; \"default\" for the usual mirror
  --no-plugins        without the plugins this time
  --plugins           list the plugins; see docs/plugins.md
  --plugin-on NAME    turn a plugin on, also while the game runs
  --plugin-off NAME   turn a plugin off, also while the game runs
  --no-update         do not look for updates this time
  --install           add Among Us to the applications menu and get it ready to play
  --login             sign in to Google again
  --logout            forget the Google account
  --uninstall         delete the game and the menu entry; saves are kept
  --version           print versions
  --licenses          print the licenses of this program and what is in it";

pub fn private_dir(path: &Path) -> io::Result<()> { fs::DirBuilder::new().recursive(true).mode(0o700).create(path) }
pub fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

/// The folder for everything this program keeps.
fn data_dir() -> Result<PathBuf> {
    let base = match env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(base) => base,
        None => PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?).join(".local/share"),
    };
    let dir = base.join("amongusclip");
    private_dir(&dir)?;
    Ok(dir)
}

struct Options { practice: bool, voice: bool, plugins: bool, size: String, file: Option<PathBuf>, source: Option<String>, look: bool, login: bool, logout: bool, install: bool, uninstall: bool }

fn size(text: String) -> Option<String> {
    let (width, height) = text.split_once('x')?;
    let fits = (320..=4096).contains(&width.parse::<u32>().ok()?) && (240..=4096).contains(&height.parse::<u32>().ok()?);
    fits.then_some(text)
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options> {
    let mut options = Options { practice: false, voice: false, plugins: true, size: "1280x720".into(), file: None, source: None, look: true, login: false, logout: false, install: false, uninstall: false };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--practice" => options.practice = true,
            "--voice" => options.voice = true,
            "--no-plugins" => options.plugins = false,
            "--size" => options.size = size(value()?).ok_or("--size needs something like 1280x720")?,
            "--file" => options.file = Some(value()?.into()),
            "--source" => options.source = Some(value()?),
            "--no-update" => options.look = false,
            "--login" => options.login = true,
            "--logout" => options.logout = true,
            "--install" => options.install = true,
            "--uninstall" => options.uninstall = true,
            "--version" => {
                println!("AmongUsClip {}", env!("CARGO_PKG_VERSION"));
                if let Some(runtime) = runtime::installed(&data_dir()?).first() { println!("DroidBridge {}", runtime.version); }
                if let Some(game) = game::installed(&data_dir()?).first() { println!("Among Us {}", game.name); }
                std::process::exit(0);
            }
            // These do not wait for a game that runs.
            "--plugins" => { let data = data_dir()?; plugins::print(&data, game::installed(&data).first().map(|game| (game.code, game.name.as_str())))?; std::process::exit(0); }
            "--plugin-on" | "--plugin-off" => { plugins::turn(&data_dir()?, &value()?, arg == "--plugin-on")?; std::process::exit(0); }
            "--licenses" => { licenses::print(); std::process::exit(0); }
            "--help" | "-h" => { println!("{HELP}"); std::process::exit(0); }
            _ => return Err(format!("Unknown option {arg}\n{HELP}").into()),
        }
    }
    Ok(options)
}

fn start() -> Result<()> {
    let options = parse(env::args().skip(1))?;
    if options.logout {
        google::forget()?;
        println!("Forgotten here. Remove the device at https://myaccount.google.com/device-activity too.");
        return Ok(());
    }
    let data = data_dir()?;
    // One copy at a time: two would share a save and disturb each other's updates.
    let lock = fs::File::create(data.join("lock"))?;
    if lock.try_lock().is_err() { return Err("AmongUsClip is already running.".into()); }
    if options.uninstall {
        for name in ["games", "runtime", "programs", "voice"] { if data.join(name).exists() { fs::remove_dir_all(data.join(name))?; } }
        menu::remove(&data)?;
        for name in ["download.part", "download.name", "icon.png", "patch.so", "sign-in"] { if data.join(name).exists() { fs::remove_file(data.join(name))?; } }
        println!("Removed. Your saves are still in {}", data.display());
        return Ok(());
    }
    if let Some(url) = &options.source {
        let path = data.join("source");
        if url != "default" { net::check(url)?; fs::write(path, url)?; } else if path.exists() { fs::remove_file(path)?; }
    }
    let mut progress = Progress::new();
    if options.install { menu::add(&data)?; }
    if options.look { update::program(&data, &lock, &mut progress); }
    if let Err(error) = menu::renew(&data) { eprintln!("The menu entry stays as it was: {error}"); }
    let mut runtime = runtime::ensure(&data, options.look, &mut progress)?.dir;
    let mut ready = game::ensure(&data, &runtime, options.file.as_deref(), options.look, options.plugins, &mut progress)?;

    if options.install {
        println!("Among Us {} is ready. Start it from the applications menu, or with: amongusclip", ready.name);
        return Ok(());
    }

    let declined = data.join("no-account");
    if !options.practice && (options.login || !google::saved() && !declined.exists()) {
        progress.say("Sign in to Google to play online, or close the window to play without");
        match if google::agreed() { google::login() } else { Err("you chose to play without an account".into()) } {
            Ok(()) => { let _ = fs::remove_file(&declined); }
            Err(error) => { fs::write(&declined, "")?; eprintln!("Not signed in: {error}. Use --login to try again."); }
        }
    }
    // Without it the game still works.
    let voice = options.voice.then(|| if bridge::hidden() { Ok(None) } else { voice::ensure(&data, &mut progress).map(Some) });
    let voice = voice.and_then(|app| app.inspect_err(|error| progress::fail(&format!("There is no voice chat this time: {error}"))).ok());
    let (last, log) = (data.join("last.log"), data.join("last-crash.log"));
    loop {
        progress.say(&format!("Starting Among Us {}", ready.name));
        progress.hide();
        let begin = std::time::Instant::now();
        let session = bridge::Session { runtime: &runtime, game: &ready.prepared, data: &data, log: &last, practice: options.practice, voice: voice.as_ref().map(|app| app.as_deref()), size: &options.size };
        // Only blame an update: something must have worked before it.
        let early = |ready: &game::Ready| begin.elapsed().as_secs() < 60 && !ready.proven();
        let older = runtime::installed(&data).into_iter().map(|r| r.dir).find(|dir| *dir != runtime);
        let _ = fs::remove_file(&last);
        let save = session.save()?;
        let plugins = if options.plugins { plugins::Session::start(&data, (ready.code, &ready.name), &save, std::mem::take(&mut ready.applied)).inspect_err(|error| eprintln!("There are no plugins this time: {error}")).ok() } else { None };
        let end = session.play(&save);
        let plugins = plugins.is_some_and(plugins::Session::end);
        // The next game replaces the last log, but not that of a crash.
        if !matches!(end, Ok(bridge::End::Closed)) && last.exists() { fs::copy(&last, &log)?; }
        match end? {
            bridge::End::Closed => {
                if begin.elapsed().as_secs() >= 60 { game::tidy(&data, &ready, &runtime)?; }
                return Ok(());
            }
            // It may be their fault, so do not blame an update.
            bridge::End::Crashed if plugins => return Err(format!("Among Us stopped unexpectedly. One of your plugins may be the reason: amongusclip --no-plugins starts without them. Details: {}", log.display()).into()),
            // Something new that does not even start: go back to the one before,
            // first of DroidBridge, then of the game.
            bridge::End::Crashed if early(&ready) && older.is_some() => {
                eprintln!("The new DroidBridge does not start Among Us. Using the previous one for now.");
                runtime::reject(&runtime)?;
                runtime = older.unwrap_or_default();
                ready = game::ensure(&data, &runtime, None, false, options.plugins, &mut progress)?;
            }
            bridge::End::Crashed if early(&ready) && game::installed(&data).len() > 1 => {
                ready.reject()?;
                eprintln!("Among Us {} does not start with this AmongUsClip.", ready.name);
                ready = game::ensure(&data, &runtime, None, false, options.plugins, &mut progress).map_err(|e| format!("{e} Details: {}", log.display()))?;
            }
            bridge::End::Crashed => return Err(format!("Among Us stopped unexpectedly. Details: {}", log.display()).into()),
        }
    }
}

fn main() {
    let result = if env::args_os().nth(1).is_some_and(|a| a == "__google-window") {
        if let Err(error) = google::window() { eprintln!("{error}"); std::process::exit(1); }
        return;
    } else if env::args_os().nth(1).is_some_and(|a| a == voice::STAND_IN) { voice::stand_in() } else { start() };
    if let Err(error) = result { progress::fail(&error.to_string()); std::process::exit(1); }
}

#[cfg(test)]
mod tests;
