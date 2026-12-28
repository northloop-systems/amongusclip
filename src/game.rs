//! The Among Us package: where it comes from, whether it is genuine, and the
//! prepared copies of it.
use crate::{bridge, net, private_dir, progress::Progress, update::version, Result};
use sha2::{Digest, Sha256};
use std::{fs, io::{self, Read}, path::{Path, PathBuf}, time::Duration};

const MIRROR: &str = "https://d.apkpure.com/b/XAPK/com.innersloth.spacemafia?version=latest";
const LARGEST: u64 = 1700 << 20;

/// games/CODE holds the APKs and `name`; games/CODE/RUNTIME is prepared from them.
pub struct Game { pub code: u64, pub name: String, dir: PathBuf }
pub struct Ready { pub name: String, pub apks: PathBuf, pub prepared: PathBuf }

impl Ready {
    /// Whether this copy has been played before.
    pub fn proven(&self) -> bool { self.prepared.join("played").exists() }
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
/// The file patches for a version, and what tells copies made with them apart.
fn patches(all: &[FilePatch], code: u64) -> (Vec<FilePatch>, String) {
    let mine: Vec<_> = all.iter().copied().filter(|p| p.0 == code).collect();
    let mut sum = Sha256::new();
    for (_, _, data) in &mine { sum.update(Sha256::digest(data)); }
    let id = if mine.is_empty() { String::new() } else { format!("-{}", &format!("{:x}", sum.finalize())[..16]) };
    (mine, id)
}

fn prepare(game: &Game, runtime: &Path, progress: &mut Progress) -> Result<Ready> {
    let (patches, id) = patches(bridge::FILE_PATCHES, game.code);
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
            for (_, name, data) in &patches {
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
    Ok(Ready { name: game.name.clone(), apks: game.dir.clone(), prepared })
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
pub fn ensure(data: &Path, runtime: &Path, file: Option<&Path>, look: bool, progress: &mut Progress) -> Result<Ready> {
    private_dir(&data.join("games"))?;
    if let Some(file) = file { return prepare(&install(data, runtime, file, progress)?, runtime, progress); }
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
        match prepare(&game, runtime, progress) {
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

/// This copy works, so older versions and runtimes can go.
pub fn tidy(data: &Path, ready: &Ready, runtime: &Path) -> Result<()> {
    fs::write(ready.prepared.join("played"), "")?;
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
mod tests {
    use super::*;

    #[test]
    fn file_patches_are_only_for_their_version() {
        let all: [FilePatch; 3] = [(1, "a", b"x"), (1, "b", b"y"), (2, "a", b"x")];
        let ids: Vec<_> = [&all[..], &all[1..], &all[..1]].iter().map(|a| patches(a, 1).1).collect();
        assert_eq!(patches(&all, 1).0.len(), 2);
        assert!(ids[0] != ids[1] && ids[0] != ids[2] && ids[1] != ids[2]);
        assert_eq!(patches(&all, 3), (vec![], String::new()));
    }

    #[test]
    fn reads_versions_from_file_names() {
        assert_eq!(offered("Among+Us_2026.12.1_APKPure.xapk"), Some("2026.12.1"));
        assert_eq!(offered("com.innersloth.spacemafia_2026.12.1-7794_1arch.apkm"), Some("2026.12.1"));
        assert_eq!(offered("game.xapk"), None);
    }
}
