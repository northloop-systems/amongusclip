//! Plugins: what the player puts into the folder `plugins`. They have a library
//! that patch/plugins.rs loads into the running game, or DroidBridge's file
//! patches for anything else in the game, which game.rs applies before it starts.
//! docs/plugins.md is about writing them. The game sees copies of the libraries in
//! its save folder, and a list of them that changes when the player changes something.
use crate::{hex, private_dir, Result};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, sync::mpsc::{channel, RecvTimeoutError, Sender}, thread::JoinHandle, time::{Duration, SystemTime}};

/// The version of the interface in patch/plugins.rs.
const API: &str = "1";
const LARGEST: u64 = 64 << 20;
/// As many as patch/plugins.rs has room for.
const MOST: usize = 32;
/// Next to a plugin that the player turned off.
const OFF: &str = "off";

/// The version code and name of the game, if it is there.
pub type Version<'a> = Option<(u64, &'a str)>;

#[derive(Debug, PartialEq)]
pub struct Plugin { pub id: String, pub name: String, pub version: String, pub author: String, pub on: bool, /** Why it cannot be used. */ pub problem: Option<String>, library: Option<PathBuf>, patches: Vec<PathBuf> }

/// When a file was written, and its size.
type Stamp = (SystemTime, u64);
fn stamp(path: &Path) -> Result<Stamp> { let about = fs::metadata(path)?; Ok((about.modified()?, about.len())) }
/// A plugin's file patch, as it is in a prepared game.
#[derive(Debug, PartialEq)]
pub struct Applied { pub id: String, path: PathBuf, stamp: Stamp }

/// What one file patch changes: the file, and what it is before and after, empty if it is not there.
type Change = (String, String, String);
/// The list of changes in a file patch, which DroidBridge's docs/patches.md describes. DroidBridge
/// checks everything again when it applies the patch.
fn changes(path: &Path, code: Option<u64>) -> std::result::Result<Vec<Change>, String> {
    let what = path.file_name().unwrap_or_default().to_string_lossy();
    let list = || -> Result<String> {
        let mut text = String::new();
        zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(path)?))?.by_name("patch")?.take(16 << 20).read_to_string(&mut text)?;
        Ok(text)
    };
    let list = list().map_err(|_| format!("its {what} is not a DroidBridge patch"))?;
    let version = list.lines().find_map(|line| line.strip_prefix("version_code=")).and_then(|code| code.parse::<u64>().ok());
    if code.is_some() && version != code {
        let name = list.lines().find_map(|line| line.strip_prefix("version=")).unwrap_or("?");
        return Err(format!("its {what} is for Among Us {name}"));
    }
    Ok(list.lines().filter_map(|line| {
        let (kind, rest) = line.split_once(' ')?;
        let (first, rest) = rest.split_once(' ')?;
        let (before, after, file) = match kind { "change" => { let (after, file) = rest.split_once(' ')?; (first, after, file) } "add" => ("", first, rest), "remove" => (first, "", rest), _ => return None };
        Some((file.into(), before.into(), after.into()))
    }).collect())
}

fn folder(data: &Path) -> PathBuf { data.join("plugins") }
/// Names are parts of file names and of the list for the game.
fn plain(name: &str) -> bool { (1..=40).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) }

/// Look at one folder. `game` is the version code and name of the game, if that is known.
fn look(dir: &Path, id: String, game: Version) -> Plugin {
    let text = fs::read_to_string(dir.join("plugin.txt"));
    let value = |name: &str| text.as_ref().ok().and_then(|text| text.lines().filter_map(|line| line.split_once('=')).find(|(key, _)| key.trim() == name)).map(|(_, value)| value.trim()).filter(|value| !value.is_empty());
    // The game's log takes no other characters, and the list is made of lines.
    let short = |name: &str| value(name).map(|value| value.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(60).collect::<String>()).unwrap_or_default();
    let library = Some(dir.join("plugin.so")).filter(|path| path.exists());
    let mut patches: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|e| e == "ddbpatch")).collect();
    patches.sort();
    let problem = if !plain(&id) { Some("its folder may only be called A-Z, a-z, 0-9, dots, _ and -".into()) }
        else if text.is_err() { Some("it has no plugin.txt".into()) }
        else if value("api") != Some(API) { Some(format!("it is for version {} of the plugin interface, and this AmongUsClip has {API}", value("api").unwrap_or("?"))) }
        else if let (Some((_, name)), Some(fits)) = (game, value("game").filter(|fits| !fits.split(',').any(|one| Some(one.trim()) == game.map(|game| game.1)))) { Some(format!("it is for Among Us {fits}, and this is {name}")) }
        else if library.is_none() && patches.is_empty() { Some("it has neither a plugin.so nor a .ddbpatch file".into()) }
        else { library.as_deref().and_then(|path| check(path).err()) };
    let name = Some(short("name")).filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone());
    Plugin { name, version: short("version"), author: short("author"), on: !dir.join(OFF).exists(), problem, library, patches, id }
}
/// Whether this is a library for the game's processor.
fn check(path: &Path) -> std::result::Result<(), String> {
    let mut head = [0; 20];
    let file = fs::File::open(path).and_then(|mut file| { file.read_exact(&mut head)?; file.metadata() }).map_err(|_| "its plugin.so cannot be read")?;
    if file.len() > LARGEST { return Err("its plugin.so is too large".into()); }
    // 64 bits, a library, and for ARM64.
    if head[..5] != *b"\x7fELF\x02" || head[16..20] != [3, 0, 183, 0] { return Err("its plugin.so is not a library for ARM64 Android".into()); }
    Ok(())
}

/// Everything in the folder, in the order in which it is loaded.
pub fn all(data: &Path, game: Version) -> Vec<Plugin> {
    let mut found: Vec<_> = fs::read_dir(folder(data)).into_iter().flatten().flatten().filter(|entry| entry.path().is_dir())
        .map(|entry| look(&entry.path(), entry.file_name().to_string_lossy().into_owned(), game)).collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    // What the files are after the plugins so far, and which one changed them last.
    let mut files: HashMap<String, (String, String)> = HashMap::new();
    for plugin in found.iter_mut().filter(|plugin| plugin.on && plugin.problem.is_none()) {
        let mut mine = files.clone();
        let fits = plugin.patches.iter().try_for_each(|patch| changes(patch, game.map(|game| game.0))?.into_iter().try_for_each(|(file, before, after)| {
            if let Some((_, other)) = mine.get(&file).filter(|known| known.0 != before) { return Err(format!("it changes {file}, and so does {other}")); }
            mine.insert(file, (after, plugin.id.clone()));
            Ok(())
        }));
        match fits { Ok(()) => files = mine, Err(problem) => plugin.problem = Some(problem) }
    }
    found
}

/// The file patches of all plugins that are on, with what is in them.
pub fn patches(data: &Path, game: Version) -> Result<Vec<(Applied, Vec<u8>)>> {
    let mut found = Vec::new();
    for plugin in all(data, game).into_iter().filter(|plugin| plugin.on && plugin.problem.is_none()) {
        for path in plugin.patches { found.push((Applied { id: plugin.id.clone(), stamp: stamp(&path)?, path: path.clone() }, fs::read(path)?)); }
    }
    Ok(found)
}

pub fn print(data: &Path, game: Version) -> Result<()> {
    private_dir(&folder(data))?;
    println!("Plugins in {}:", folder(data).display());
    let all = all(data, game);
    if all.is_empty() { println!("  none"); }
    for plugin in all {
        let state = match &plugin.problem { Some(problem) => format!("not usable: {problem}"), None if plugin.on => "on".into(), None => OFF.into() };
        let mut about = plugin.name.clone();
        if !plugin.version.is_empty() { about += &format!(" {}", plugin.version); }
        if !plugin.author.is_empty() { about += &format!(" by {}", plugin.author); }
        println!("  {} ({about}): {state}", plugin.id);
    }
    Ok(())
}

/// Turn one on or off. A game that runs notices it.
pub fn turn(data: &Path, id: &str, on: bool) -> Result<()> {
    let dir = folder(data).join(id);
    if !plain(id) || !dir.is_dir() { return Err(format!("There is no plugin {id} in {}", folder(data).display()).into()); }
    let off = dir.join(OFF);
    if !on { fs::write(off, "")?; } else if off.exists() { fs::remove_file(off)?; }
    let restart = !look(&dir, id.into(), None).patches.is_empty();
    println!("{id} is {}{}", if on { "on" } else { OFF }, if restart { ". It changes the game's files, which needs a new start of the game" } else { "" });
    Ok(())
}

/// Keeps the game's copies up to date.
struct Copies {
    data: PathBuf, code: u64, game: String, to: PathBuf,
    /// The file patches that are in this game.
    applied: Vec<Applied>,
    /// The copies of files as they were at that time.
    known: HashMap<PathBuf, (Stamp, String)>,
    /// Files that just changed. Whoever writes them may not be done.
    fresh: HashMap<PathBuf, Stamp>,
    list: String,
}
impl Copies {
    fn new(data: &Path, (code, game): (u64, &str), save: &Path, applied: Vec<Applied>) -> Result<Self> {
        let to = save.join(".plugins");
        if to.exists() { fs::remove_dir_all(&to)?; }
        private_dir(&to)?;
        Ok(Self { data: data.into(), code, game: game.into(), to, applied, known: HashMap::new(), fresh: HashMap::new(), list: String::new() })
    }
    /// The copy's name. A changed file gets another one, as the game keeps what it has loaded.
    fn copy(&mut self, id: &str, library: &Path, wait: bool) -> Result<Option<String>> {
        let stamp = stamp(library)?;
        let before = self.known.get(library);
        if let Some((_, name)) = before.filter(|known| known.0 == stamp) { return Ok(Some(name.clone())); }
        if wait && self.fresh.insert(library.into(), stamp) != Some(stamp) { return Ok(before.map(|known| known.1.clone())); }
        let content = fs::read(library)?;
        let name = format!("{id}-{}.so", &hex(&Sha256::digest(&content))[..16]);
        let (part, to) = (self.to.join("part"), self.to.join(&name));
        if !to.exists() { fs::write(&part, content)?; fs::rename(&part, &to)?; }
        self.known.insert(library.into(), (stamp, name.clone()));
        Ok(Some(name))
    }
    /// Write the list if something is different. Returns how many plugins are on it.
    fn update(&mut self, wait: bool) -> Result<usize> {
        let (mut list, mut count) = (String::new(), 0);
        let all: Vec<_> = all(&self.data, Some((self.code, &self.game))).into_iter().filter(|plugin| plugin.on).collect();
        for applied in &self.applied {
            count += 1;
            if !all.iter().any(|plugin| plugin.patches.contains(&applied.path)) { list += &format!("!what plugin {} changed in the game's files stays until the next start\n", applied.id); }
        }
        let mut loaded = 0;
        for plugin in all {
            let problem = if loaded == MOST { Some(format!("there can be only {MOST}")) } else { plugin.problem.clone() };
            if let Some(problem) = problem { list += &format!("!plugin {} is not used: {problem}\n", if plain(&plugin.id) { &plugin.id } else { "?" }); continue; }
            // Its library may need the changes.
            let there = |path: &PathBuf| stamp(path).is_ok_and(|stamp| self.applied.iter().any(|applied| applied.path == *path && applied.stamp == stamp));
            if !plugin.patches.iter().all(there) { list += &format!("!plugin {} changes the game's files, so it needs a new start of the game\n", plugin.id); continue; }
            let Some(library) = &plugin.library else { continue; };
            match self.copy(&plugin.id, library, wait) {
                Ok(Some(file)) => { list += &format!("{file}\t{}\n", plugin.name); loaded += 1; }
                Ok(None) => {}
                Err(error) => list += &format!("!plugin {} is not used: {error}\n", plugin.id),
            }
        }
        if list != self.list {
            let part = self.to.join("list.part");
            fs::write(&part, &list)?;
            fs::rename(part, self.to.join("list"))?;
            self.list = list;
        }
        Ok(count + loaded)
    }
}
/// What the plugins and patch/plugins.rs said since the last time.
fn said(file: &Path, at: &mut u64) -> Option<String> {
    let mut file = fs::File::open(file).ok()?;
    file.seek(SeekFrom::Start(*at)).ok()?;
    let mut text = Vec::new();
    file.read_to_end(&mut text).ok()?;
    let end = text.iter().rposition(|b| *b == b'\n')? + 1;
    *at += end as u64;
    // The game writes this, so it must not command the terminal.
    Some(String::from_utf8_lossy(&text[..end]).chars().map(|c| if c.is_control() && c != '\n' { '?' } else { c }).collect())
}

/// Plugins for one game, until this is dropped.
pub struct Session { stop: Option<Sender<()>>, thread: Option<JoinHandle<bool>> }
impl Session {
    pub fn start(data: &Path, game: (u64, &str), save: &Path, applied: Vec<Applied>) -> Result<Self> {
        private_dir(&folder(data))?;
        let mut copies = Copies::new(data, game, save, applied)?;
        let mut used = copies.update(false)? > 0;
        let (stop, stopped) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let mut at = 0;
            loop {
                let ends = stopped.recv_timeout(Duration::from_secs(1)) != Err(RecvTimeoutError::Timeout);
                if let Some(text) = said(&copies.to.join("said"), &mut at) { eprint!("{text}"); }
                if ends { break; }
                match copies.update(true) { Ok(count) => used |= count > 0, Err(error) => eprintln!("The plugins stay as they are: {error}") }
            }
            let _ = fs::remove_dir_all(&copies.to);
            used
        });
        Ok(Self { stop: Some(stop), thread: Some(thread) })
    }
    /// Returns whether the game had any plugin.
    pub fn end(mut self) -> bool { self.finish() }
    fn finish(&mut self) -> bool {
        self.stop = None;
        self.thread.take().is_some_and(|thread| thread.join().unwrap_or(true))
    }
}
impl Drop for Session { fn drop(&mut self) { self.finish(); } }

#[cfg(test)]
mod tests;
