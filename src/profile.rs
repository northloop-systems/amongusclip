//! Profiles: each has its own save, Google account, settings and logs, so that
//! several can play at once. They share the game, DroidBridge and the plugins.
use crate::Result;
use std::{fs, path::{Path, PathBuf}};

const RUNNING: &str = "AmongUsClip is already running.";

/// Names are parts of file names and of menu entries.
pub fn plain(name: &str) -> bool { (1..=40).contains(&name.len()) && name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) }

/// The name of the usual profile, whose files are not in `profiles`.
pub const MAIN: &str = "main";
/// None for the usual profile.
pub fn special(name: &str) -> Option<&str> { Some(name).filter(|name| *name != MAIN) }

/// Every profile, the usual one first, and whether it is playing.
pub fn all(data: &Path) -> Vec<(String, bool)> {
    let mut found: Vec<_> = fs::read_dir(data.join("profiles")).into_iter().flatten().flatten().filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| plain(name) && name != MAIN).collect();
    found.sort();
    found.insert(0, MAIN.into());
    found.into_iter().map(|name| {
        let dir = special(&name).map_or(data.into(), |name| data.join("profiles").join(name));
        let playing = fs::File::open(dir.join("playing")).is_ok_and(|lock| lock.try_lock().is_err());
        (name, playing)
    }).collect()
}
/// The profile to use without asking, if the user chose one and it still exists.
pub fn usual(data: &Path) -> Option<String> {
    let name = fs::read_to_string(data.join("always")).ok()?;
    all(data).into_iter().map(|profile| profile.0).find(|known| known == name.trim())
}
pub fn always(data: &Path, name: Option<&str>) -> Result<()> {
    let path = data.join("always");
    let Some(name) = name else { if path.exists() { fs::remove_file(path)?; } return Ok(()) };
    if let Some(name) = special(name) { crate::private_dir(&data.join("profiles").join(name))?; }
    Ok(fs::write(path, name)?)
}

pub struct Profile { pub name: Option<String>, pub dir: PathBuf, _lock: fs::File }
impl Profile {
    /// Without a name it is the usual one. Two copies must not share a save.
    pub fn open(data: &Path, name: Option<&str>) -> Result<Self> {
        let dir = name.map_or(data.into(), |name| data.join("profiles").join(name));
        crate::private_dir(&dir)?;
        let lock = fs::File::create(dir.join("playing"))?;
        if lock.try_lock().is_err() {
            return Err(name.map_or(format!("{RUNNING} To play with another account at the same time, right-click its menu entry and choose a profile, or use --profile NAME."), |name| format!("The profile {name} is already running.")).into());
        }
        Ok(Self { name: name.map(Into::into), dir, _lock: lock })
    }
    pub fn title(&self) -> String { title(self.name.as_deref()) }
}
pub fn title(name: Option<&str>) -> String { name.map_or("Among Us".into(), |name| format!("Among Us ({name})")) }

/// Who may change the files that all profiles share. `turn` is held to add to
/// them. `lock` is shared by everyone who plays, and held alone to delete or
/// replace something; versions before 0.5.10 always hold it alone.
pub struct Shared { turn: fs::File, lock: fs::File }
impl Shared {
    /// Take the turn, after `wait` if another copy has it. Also returns whether nobody plays.
    pub fn open(data: &Path, wait: impl FnOnce()) -> Result<(Self, bool)> {
        let shared = Self { turn: fs::File::create(data.join("turn"))?, lock: fs::File::create(data.join("lock"))? };
        if shared.turn.try_lock().is_err() { wait(); shared.turn.lock()?; }
        let alone = shared.lock.try_lock().is_ok();
        if !alone && shared.lock.try_lock_shared().is_err() { return Err(RUNNING.into()); }
        Ok((shared, alone))
    }
    /// From here on, only use the files.
    pub fn play(&self) -> Result<()> {
        self.lock.try_lock_shared().map_err(|_| RUNNING)?;
        Ok(self.turn.unlock()?)
    }
    /// Take the turn again.
    pub fn change(&self) -> Result<()> { Ok(self.turn.lock()?) }
    /// Whether nobody else plays or starts. It stays so until this program ends.
    pub fn alone(&self) -> bool { self.turn.try_lock().is_ok() && self.lock.try_lock().is_ok() }
}

#[cfg(test)]
mod tests;
