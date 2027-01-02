//! Plugins that are one file, NAME.clip: a zip with plugin.json and the rest. Each
//! is unpacked once into a folder of its own, out of the player's sight.
use crate::{private_dir, Result};
use std::{collections::HashSet, fs, io::{self, Read}, os::unix::fs::MetadataExt, path::{Path, PathBuf}};

pub const EXTENSION: &str = "clip";
const LARGEST: u64 = 256 << 20;
const MOST: usize = 1000;

pub fn cache(data: &Path) -> PathBuf { data.join("plugin-files") }
pub fn is_one(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    !name.starts_with('.') && file.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) && file.is_file()
}

/// The folder with what is in a plugin. A changed file gets a new one, so nothing changes in there.
pub fn unpack(data: &Path, file: &Path) -> std::result::Result<PathBuf, String> {
    let about = fs::metadata(file).map_err(|_| "it cannot be read")?;
    let root = cache(data);
    let to = root.join(format!("{}-{}-{}-{}", about.ino(), about.len(), about.mtime(), about.mtime_nsec()));
    if to.is_dir() { return Ok(to); }
    // Another profile may do the same at this moment.
    let part = root.join(format!("{}.part", std::process::id()));
    let done = (|| -> Result<()> {
        if part.exists() { fs::remove_dir_all(&part)?; }
        private_dir(&part)?;
        extract(file, &part)?;
        // Then it is there already.
        if fs::rename(&part, &to).is_err() && !to.is_dir() { return Err("it cannot be unpacked".into()); }
        Ok(())
    })();
    if part.exists() { let _ = fs::remove_dir_all(&part); }
    done.map(|()| to).map_err(|error| format!("it is damaged or not a plugin: {error}"))
}
fn extract(file: &Path, to: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(io::BufReader::new(fs::File::open(file)?))?;
    if zip.len() > MOST { return Err("there are too many files in it".into()); }
    let mut left = LARGEST;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() { continue; }
        // Nothing may end up outside of its folder. A link becomes a file with the place it leads to.
        let path = to.join(entry.enclosed_name().ok_or("a file in it has a wrong name")?);
        private_dir(path.parent().ok_or("a file in it has no folder")?)?;
        let size = io::copy(&mut entry.by_ref().take(left + 1), &mut fs::File::options().write(true).create_new(true).open(path)?)?;
        left = left.checked_sub(size).ok_or("it is too large")?;
    }
    Ok(())
}
/// Remove the folders of plugins that are gone.
pub fn tidy(data: &Path, used: &HashSet<PathBuf>) {
    for entry in fs::read_dir(cache(data)).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "part") && !used.contains(&path) { let _ = fs::remove_dir_all(path); }
    }
}
