//! The Among Us package: where it comes from, whether it is genuine, and the
//! prepared copies of it.
use crate::{bridge, net, plugins, private_dir, progress::Progress, runtime::named, update::version, Result};
use sha2::{Digest, Sha256};
use std::{fs, io::{self, Read}, path::{Path, PathBuf}, time::Duration};

const MIRROR: &str = "https://d.apkpure.com/b/XAPK/com.innersloth.spacemafia?version=latest";
const LARGEST: u64 = 1700 << 20;

/// games/CODE holds the APKs and `name`; games/CODE/RUNTIME is prepared from them.
pub struct Game { pub code: u64, pub name: String, dir: PathBuf }
pub struct Ready { pub code: u64, pub name: String, pub apks: PathBuf, pub prepared: PathBuf, /** What plugins changed in it. */ pub applied: Vec<plugins::Applied> }

impl Ready {
    /// Whether this copy has been played before.
    pub fn proven(&self) -> bool { self.prepared.join("played").exists() }
    pub fn played(&self) -> Result<()> { Ok(fs::write(self.prepared.join("played"), "")?) }
    /// Do not use this copy again with this runtime, at least for today.
    pub fn reject(&self) -> Result<()> { Ok(fs::write(self.prepared.join("rejected"), "")?) }
}

/// Whether the file was written in the last day.
pub fn recent(path: &Path) -> bool { fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(24 * 3600))) }

/// The installed versions, newest first.
pub fn installed(data: &Path) -> Vec<Game> {
    let mut games: Vec<_> = fs::read_dir(data.join("games")).into_iter().flatten().flatten().filter_map(|entry| {
        let code = entry.file_name().to_str()?.parse().ok()?;
        Some(Game { code, name: fs::read_to_string(entry.path().join("name")).ok()?, dir: entry.path() })
    }).collect();
    games.sort_by_key(|g| std::cmp::Reverse(g.code));
    games
}

/// The version in a file name such as Among+Us_2026.12.1_APKPure.xapk.
fn offered(name: &str) -> Option<&str> { name.split(['_', '-', '+']).find(|part| part.contains('.') && version(part).is_some()) }

/// Unpack a bundle, check its signatures, and file it under its version.
fn install(data: &Path, runtime: &Path, source: &Path, progress: &mut Progress) -> Result<Game> {
    let partial = data.join("games/new.part");
    let clear = || if partial.exists() { fs::remove_dir_all(&partial) } else { Ok(()) };
    clear()?;
    progress.say("Checking that it is the real Among Us");
    let (code, name) = match bridge::unpack(runtime, source, &partial) { Ok(found) => found, Err(error) => { clear()?; return Err(format!("The package was not installed: {error}.").into()); } };
    fs::write(partial.join("name"), &name)?;
    let dir = data.join("games").join(code.to_string());
    if dir.exists() { fs::remove_dir_all(&dir)?; }
    fs::rename(&partial, &dir)?;
    Ok(Game { code, name, dir })
}

/// The game's own icon, for the applications menu.
fn icon(apks: &Path) -> Result<Vec<u8>> {
    let mut icon = Vec::new();
    zip::ZipArchive::new(io::BufReader::new(fs::File::open(apks.join("base.apk"))?))?.by_name("res/mipmap-xxxhdpi-v4/app_icon.png")?.take(1 << 20).read_to_end(&mut icon)?;
    Ok(icon)
}

type FilePatch = (u64, &'static str, &'static [u8]);
/// What tells copies apart that were made with different file patches.
fn identity<'a>(patches: impl Iterator<Item = &'a [u8]>) -> String {
    let (mut sum, mut any) = (Sha256::new(), false);
    for data in patches { sum.update(Sha256::digest(data)); any = true; }
    if any { format!("-{}", &format!("{:x}", sum.finalize())[..16]) } else { String::new() }
}
/// AmongUsClip's own file patches for a version.
fn own(all: &[FilePatch], code: u64) -> Vec<(String, Vec<u8>)> { all.iter().filter(|p| p.0 == code).map(|(_, name, data)| (name.to_string(), data.to_vec())).collect() }

/// With what the plugins change, if they should and that works.
fn prepare(data: &Path, game: &Game, runtime: &Path, plugins: bool, progress: &mut Progress) -> Result<Ready> {
    if plugins {
        let changes = plugins::patches(data, Some((game.code, &game.name, &named(runtime)))).and_then(|changes| if changes.is_empty() { Ok(None) } else { make(game, runtime, changes, progress).map(Some) });
        match changes { Ok(None) => {} Ok(Some(ready)) => return Ok(ready), Err(error) => eprintln!("What the plugins change in the game's files is not used: {error}") }
    }
    make(game, runtime, Vec::new(), progress)
}
fn make(game: &Game, runtime: &Path, changes: Vec<(plugins::Applied, Vec<u8>)>, progress: &mut Progress) -> Result<Ready> {
    let (applied, more): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
    let mut patches = own(bridge::FILE_PATCHES, game.code);
    patches.extend(applied.iter().zip(more).enumerate().map(|(i, (applied, content))| (format!("{i:03}-{}", applied.id), content)));
    let id = identity(patches.iter().map(|patch| &patch.1[..]));
    let mut prepared = runtime.file_name().ok_or("no runtime")?.to_os_string();
    prepared.push(id);
    let prepared = game.dir.join(prepared);
    if recent(&prepared.join("rejected")) { return Err(format!("Among Us {} does not start with this AmongUsClip; it may need a newer one.", game.name).into()); }
    if !prepared.is_dir() {
        progress.say(&format!("Preparing Among Us {}", game.name));
        let partial = game.dir.join("new.part");
        let (patched, files) = (game.dir.join("patched.part"), game.dir.join("patches.part"));
        let clear = || -> Result<()> { for folder in [&partial, &patched, &files] { if folder.exists() { fs::remove_dir_all(folder)?; } } Ok(()) };
        clear()?;
        let made = (|| {
            if patches.is_empty() { return bridge::prepare(runtime, &game.dir, &partial, &mut |step| progress.say(step)); }
            progress.say("Patching the game");
            private_dir(&files)?;
            let mut paths = Vec::new();
            for (name, data) in &patches {
                let path = files.join(format!("{name}.ddbpatch"));
                fs::write(&path, data)?;
                paths.push(path);
            }
            bridge::patch(runtime, &game.dir, &paths, &patched)?;
            bridge::prepare(runtime, &patched, &partial, &mut |step| progress.say(step))
        })();
        if let Err(error) = made { clear()?; return Err(format!("Among Us {} could not be prepared: {error}", game.name).into()); }
        fs::rename(&partial, &prepared)?;
        clear()?;
    }
    Ok(Ready { code: game.code, name: game.name.clone(), apks: game.dir.clone(), prepared, applied })
}

/// Download the source's version if it is newer than `have`.
fn download(data: &Path, runtime: &Path, have: Option<&Game>, progress: &mut Progress) -> Result<()> {
    let source = fs::read_to_string(data.join("source")).ok().map(|s| s.trim().to_string());
    let source = source.as_deref().filter(|s| !s.is_empty()).unwrap_or(MIRROR);
    let name = net::file_name(source).map_err(|e| format!("The download site did not answer: {e}"))?;
    let wanted = format!("{source}\n{name}");
    let seen = data.join("games/seen");
    if let Some(have) = have {
        if offered(&name).is_some_and(|new| version(new) <= version(&have.name)) { return Ok(()); }
        // It was not newer after all, or not genuine. Try the same one again tomorrow.
        if recent(&seen) && fs::read_to_string(&seen).is_ok_and(|s| s == wanted) { return Ok(()); }
    }
    // An unfinished download only continues if it was of the same file.
    let (file, label) = (data.join("download.part"), data.join("download.name"));
    if fs::read_to_string(&label).ok().as_ref() != Some(&wanted) { let _ = fs::remove_file(&file); fs::write(&label, &wanted)?; }
    progress.say(&format!("Downloading Among Us {}", offered(&name).unwrap_or("")));
    net::download(source, &file, LARGEST, progress)?;
    let installed = install(data, runtime, &file, progress);
    let _ = fs::remove_file(&file);
    let _ = fs::remove_file(&label);
    fs::write(seen, wanted)?;
    installed.map(|_| ())
}

/// A game that is ready to run: the newest one that works.
pub fn ensure(data: &Path, runtime: &Path, file: Option<&Path>, look: bool, plugins: bool, progress: &mut Progress) -> Result<Ready> {
    private_dir(&data.join("games"))?;
    if let Some(file) = file { return prepare(data, &install(data, runtime, file, progress)?, runtime, plugins, progress); }
    let games = installed(data);
    if look || games.is_empty() {
        progress.say("Looking for a new Among Us");
        match download(data, runtime, games.first(), progress) {
            Err(error) if games.is_empty() => return Err(error),
            Err(error) => eprintln!("Could not update Among Us: {error}"),
            Ok(()) => (),
        }
    }
    let mut problem = None;
    for game in installed(data) {
        match prepare(data, &game, runtime, plugins, progress) {
            Ok(ready) => {
                if let Some(problem) = problem { eprintln!("{problem}\nUsing {} for now.", ready.name); }
                if let Ok(icon) = icon(&ready.apks) { fs::write(data.join("icon.png"), icon)?; }
                return Ok(ready);
            }
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    Err(problem.unwrap_or("Among Us is not installed.".into()))
}

/// This copy works, so older versions and runtimes can go. Nobody else may be playing.
pub fn tidy(data: &Path, ready: &Ready, runtime: &Path) -> Result<()> {
    let playing = installed(data).into_iter().find(|g| g.dir == ready.apks).map_or(0, |g| g.code);
    for game in installed(data) { if game.code < playing { fs::remove_dir_all(game.dir)?; } }
    for keep in [ready.prepared.as_path(), runtime] {
        for entry in fs::read_dir(keep.parent().ok_or("no folder")?)?.flatten() {
            // One that was rejected today stays, so that it is not fetched again.
            if entry.path() != keep && entry.path().is_dir() && !recent(&entry.path().join("rejected")) { fs::remove_dir_all(entry.path())?; }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
