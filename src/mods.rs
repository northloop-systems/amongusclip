//! Mods: what the player puts into the folder `mods`, each as one file or,
//! as it was before 0.5.13 and is handy for writing one, a folder. They have a library
//! that patch/mods.rs loads into the running game, or DroidBridge's file
//! patches for anything else in the game, which game.rs applies before it starts.
//! docs/mods.md is about writing them. The game sees copies of the libraries in
//! its save folder, and a list of them that changes when the player changes something.
//! Its page for mods, patch/page.rs, shows another list, and asks for changes here.
mod about;
mod archive;
mod versions;

use crate::{hex, private_dir, Result};
use about::{About, Kind, BUILT_IN};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeSet, HashMap, HashSet}, fs, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, process::{Command, Stdio}, sync::mpsc::{channel, RecvTimeoutError, Sender}, thread::JoinHandle, time::{Duration, Instant, SystemTime}};

/// The version of the interface in patch/mods.rs.
const API: u64 = 1;
const LARGEST: u64 = 64 << 20;
/// As many as patch/mods.rs has room for.
const MOST: usize = 32;
/// In the folder of a mod that the player turned off. The ids of those that are files are in `mods-off`.
const OFF: &str = "off";

/// The version code and name of the game, and the version of DroidBridge, if they are there.
pub type Versions<'a> = Option<(u64, &'a str, &'a str)>;

#[derive(Debug, PartialEq)]
pub struct Mod {
    /// What it is called in commands and by other mods. `?` if that is not clear.
    pub id: String,
    pub name: String, pub on: bool, /** Why it cannot be used. */ pub problem: Option<String>, /** What to know besides. */ pub warnings: Vec<String>,
    about: About, /** The file or folder that the player put there. */ source: PathBuf, /** It comes with AmongUsClip. */ ours: bool, library: Option<PathBuf>, patches: Vec<PathBuf>,
}
impl Mod {
    fn works(&self) -> bool { self.on && self.problem.is_none() }
    fn by(&self) -> String {
        let authors = self.about.authors.join(", ");
        let version = clean(&self.about.version, 30);
        clean(&if authors.is_empty() { version } else if version.is_empty() { format!("by {authors}") } else { format!("{version} by {authors}") }, 80)
    }
}

/// When a file was written, and its size.
type Stamp = (SystemTime, u64);
fn stamp(path: &Path) -> Result<Stamp> { let about = fs::metadata(path)?; Ok((about.modified()?, about.len())) }
/// A mod's file patch, as it is in a prepared game.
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

fn folder(data: &Path) -> PathBuf { data.join("mods") }
/// Mods were called plugins before 0.5.15. Put what the player has to where it is now.
pub fn moved(data: &Path) {
    // An AmongUsClip from then may be running, and would stop using its mods. It finds them through a link.
    let busy = fs::File::open(data.join("lock")).is_ok_and(|lock| lock.try_lock().is_err());
    for (old, new) in [("plugins-on", "mods-on"), ("plugins-off", "mods-off"), ("plugins", "mods")].map(|(old, new)| (data.join(old), data.join(new))) {
        let Ok(what) = fs::symlink_metadata(&old) else { continue; };
        if what.is_symlink() { if !busy { let _ = fs::remove_file(&old); } continue; }
        if !new.exists() { let _ = fs::rename(&old, &new); } else if what.is_dir() {
            for entry in fs::read_dir(&old).into_iter().flatten().flatten() {
                let to = new.join(entry.file_name());
                if fs::symlink_metadata(&to).is_err() { let _ = fs::rename(entry.path(), to); }
            }
            // Only if nothing is left in there.
            let _ = fs::remove_dir(&old);
        }
        if busy && !old.exists() { let _ = std::os::unix::fs::symlink(new.file_name().unwrap_or_default(), &old); }
    }
    // These were only copies.
    if !busy { let _ = fs::remove_dir_all(data.join("plugin-files")); }
}
/// A file of a mod, which may still have its name from then, such as plugin.json.
fn part(dir: &Path, name: &str) -> PathBuf {
    let (new, old) = (dir.join(name), dir.join(name.replacen("mod", "plugin", 1)));
    if !new.exists() && old.exists() { old } else { new }
}
/// The game's log takes no other characters, and the lists are made of lines.
fn clean(text: &str, most: usize) -> String { text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(most).collect() }
/// Names are parts of file names and of the list for the game.
fn plain(name: &str) -> bool { (1..=64).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) }

/// Whether a mod is for these versions.
fn fits(about: &About, game: Versions) -> std::result::Result<(), String> {
    if about.api != API { return Err(format!("it is for version {} of the mod interface, and this AmongUsClip has {API}", about.api)); }
    for rule in &about.rules {
        let Some((_, name)) = BUILT_IN.iter().find(|known| known.0 == rule.id) else { continue; };
        let Some(have) = (match rule.id.as_str() { "amongus" => game.map(|game| game.1), "droidbridge" => game.map(|game| game.2), _ => Some(env!("CARGO_PKG_VERSION")) }) else { continue; };
        match (rule.kind, versions::check(Some(have), &rule.versions)) {
            (Kind::Depends, Ok(Some(needs))) => return Err(format!("it needs {name} {}, and this is {have}", clean(&needs, 80))),
            (Kind::Breaks, Ok(None)) => return Err(format!("it does not work with {name} {have}")),
            _ => {}
        }
    }
    Ok(())
}
/// The ids in `mods-off` or `mods-on`.
fn ids(data: &Path, file: &str) -> BTreeSet<String> { fs::read_to_string(data.join(file)).unwrap_or_default().lines().map(String::from).collect() }
/// Look at one mod, and where it is unpacked.
fn look(source: &Path, unpacked: Option<&std::result::Result<PathBuf, String>>, off: &BTreeSet<String>, game: Versions) -> Mod {
    let none = PathBuf::new();
    let dir = unpacked.map_or(source, |unpacked| unpacked.as_ref().unwrap_or(&none));
    let about = match unpacked {
        Some(Err(why)) => Err(why.clone()),
        Some(Ok(dir)) if !part(dir, "mod.json").exists() => Err("it has no mod.json".into()),
        _ => about::read(dir),
    };
    let library = Some(part(dir, "mod.so")).filter(|path| path.exists());
    let mut patches: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|e| e == "ddbpatch")).collect();
    patches.sort();
    let (about, wrong) = match about { Ok(about) => (about, None), Err(why) => (About { id: source.file_name().unwrap_or_default().to_string_lossy().into(), ..About::default() }, Some(clean(&why, 200))) };
    let problem = if wrong.is_some() { wrong }
        else if !plain(&about.id) { Some("its folder may only be called A-Z, a-z, 0-9, dots, _ and -".into()) }
        else if let Err(why) = fits(&about, game) { Some(why) }
        else if library.is_none() && patches.is_empty() { Some("it has neither a mod.so nor a .ddbpatch file".into()) }
        else { library.as_deref().and_then(|path| check(path).err()) };
    let name = Some(clean(&about.name, 60)).filter(|name| !name.is_empty()).unwrap_or_else(|| clean(&about.id, 60));
    Mod { id: if plain(&about.id) { about.id.clone() } else { "?".into() }, name, on: if unpacked.is_some() { !off.contains(&about.id) } else { !dir.join(OFF).exists() }, problem, warnings: about.mistakes.iter().map(|why| clean(why, 120)).collect(), source: source.into(), ours: false, about, library, patches }
}
/// Whether this is a library for the game's processor.
fn check(path: &Path) -> std::result::Result<(), String> {
    let mut head = [0; 20];
    let file = fs::File::open(path).and_then(|mut file| { file.read_exact(&mut head)?; file.metadata() }).map_err(|_| "its mod.so cannot be read")?;
    if file.len() > LARGEST { return Err("its mod.so is too large".into()); }
    // 64 bits, a library, and for ARM64.
    if head[..5] != *b"\x7fELF\x02" || head[16..20] != [3, 0, 183, 0] { return Err("its mod.so is not a library for ARM64 Android".into()); }
    Ok(())
}

/// The mods that come with AmongUsClip: id, mod.json and the library. They are off until
/// the player turns them on, which puts their ids into `mods-on`.
#[cfg(not(test))]
const WITH_US: &[(&str, &[u8], &[u8])] = &[("zoom", include_bytes!("../mods/zoom/mod.json"), include_bytes!(concat!(env!("OUT_DIR"), "/zoom.so")))];
/// The tests of this file look at other things; tests/program.rs has those.
#[cfg(test)]
const WITH_US: &[(&str, &[u8], &[u8])] = &[];
/// Put one of them where mods are unpacked.
fn with_us(data: &Path, (id, about, library): &(&str, &[u8], &[u8])) -> Result<PathBuf> {
    let to = archive::cache(data).join(format!("{id}-{}", env!("CARGO_PKG_VERSION")));
    private_dir(&to)?;
    for (name, content) in [("mod.json", about), ("mod.so", library)] {
        let file = to.join(name);
        if fs::read(&file).ok().as_deref() == Some(*content) { continue; }
        // Another profile may look at it just now.
        let part = to.join(format!("{name}.{}", std::process::id()));
        fs::write(&part, content)?;
        fs::rename(part, file)?;
    }
    Ok(to)
}

/// Everything in the folder, and what comes with us, in the order in which it is loaded: by their ids, but after what they depend on.
pub fn all(data: &Path, game: Versions) -> Vec<Mod> {
    let (off, mut used) = (ids(data, "mods-off"), HashSet::new());
    let mut found: Vec<_> = fs::read_dir(folder(data)).into_iter().flatten().flatten().filter_map(|entry| {
        let path = entry.path();
        if path.is_dir() { return Some(look(&path, None, &off, game)); }
        if !archive::is_one(&path) { return None; }
        let unpacked = archive::unpack(data, &path);
        used.extend(unpacked.clone());
        Some(look(&path, Some(&unpacked), &off, game))
    }).collect();
    // Someone's own mod with the same id is there instead.
    let on = ids(data, "mods-on");
    for one in WITH_US.iter().filter(|one| !found.iter().any(|mod_| mod_.id == one.0)).collect::<Vec<_>>() {
        let Ok(dir) = with_us(data, one).inspect_err(|error| eprintln!("The mod {} is missing: {error}", one.0)) else { continue; };
        found.push(Mod { ours: true, on: on.contains(one.0), ..look(&dir, None, &off, game) });
        used.insert(dir);
    }
    archive::tidy(data, &used);
    found.sort_by(|a, b| (&a.id, &a.source).cmp(&(&b.id, &b.source)));
    for i in 1..found.len() {
        if found[i].id == "?" || found[i].id != found[i - 1].about.id { continue; }
        let first = found[i - 1].source.file_name().unwrap_or_default().to_string_lossy();
        found[i].problem = Some(format!("its id is that of {}", clean(&first, 60)));
        found[i].id = "?".into();
    }
    let mut found = in_order(found);
    let changes: Vec<_> = found.iter().map(|mod_| if !mod_.works() { Ok(Vec::new()) } else { mod_.patches.iter().map(|patch| changes(patch, game.map(|game| game.0))).collect::<std::result::Result<Vec<_>, _>>().map(|all| all.into_iter().flatten().collect()) }).collect();
    // Each one that does not work can be the reason for another one.
    while let Some((at, why)) = not_working(&found, &changes) { found[at].problem = Some(why); }
    for i in 0..found.len() { if found[i].works() { let more = warnings(&found[i], &found, game); found[i].warnings.extend(more); } }
    found
}
fn in_order(found: Vec<Mod>) -> Vec<Mod> {
    fn add(at: usize, all: &[Mod], seen: &mut [bool], order: &mut Vec<usize>) {
        if std::mem::replace(&mut seen[at], true) { return; }
        for rule in all[at].about.rules.iter().filter(|rule| rule.kind == Kind::Depends) {
            if let Some(other) = all.iter().position(|other| other.id == rule.id) { add(other, all, seen, order); }
        }
        order.push(at);
    }
    let (mut seen, mut order) = (vec![false; found.len()], Vec::new());
    for at in 0..found.len() { add(at, &found, &mut seen, &mut order); }
    let mut found: Vec<_> = found.into_iter().map(Some).collect();
    order.into_iter().filter_map(|at| found[at].take()).collect()
}
/// The first mod that does not work with the others, and why.
fn not_working(all: &[Mod], changes: &[std::result::Result<Vec<Change>, String>]) -> Option<(usize, String)> {
    let working = || all.iter().enumerate().filter(|(_, mod_)| mod_.works());
    for kind in [Kind::Depends, Kind::Breaks] {
        for (at, mod_) in working() {
            for rule in mod_.about.rules.iter().filter(|rule| rule.kind == kind && !BUILT_IN.iter().any(|known| known.0 == rule.id)) {
                let other = all.iter().find(|other| other.id == rule.id);
                match (kind, other) {
                    (Kind::Depends, None) => return Some((at, format!("it needs the mod {}, which is not there", rule.id))),
                    (Kind::Depends, Some(other)) if !other.on => return Some((at, format!("it needs the mod {}, which is off", other.name))),
                    (Kind::Depends, Some(other)) if !other.works() => return Some((at, format!("it needs the mod {}, which is not usable", other.name))),
                    (Kind::Depends, Some(other)) => if let Ok(Some(needs)) = versions::check(Some(&other.about.version), &rule.versions) { return Some((at, format!("it needs the mod {} {}, and this is {}", other.name, clean(&needs, 80), clean(&other.about.version, 30)))); },
                    (_, Some(other)) if other.works() && versions::check(Some(&other.about.version), &rule.versions) == Ok(None) => return Some((at, format!("it does not work together with the mod {}", other.name))),
                    _ => {}
                }
            }
        }
    }
    // What the files are after the mods so far, and which one changed them last.
    let mut files: HashMap<&str, (&str, &str)> = HashMap::new();
    for (at, mod_) in working() {
        let mine = match &changes[at] { Ok(changes) => changes, Err(why) => return Some((at, why.clone())) };
        for (file, before, after) in mine {
            if let Some((_, other)) = files.get(file.as_str()).filter(|known| known.0 != before) { return Some((at, format!("it changes {file}, and so does {other}"))); }
            files.insert(file, (after, &mod_.id));
        }
    }
    None
}
/// What it recommends and is not there, and what it has conflicts with.
fn warnings(mod_: &Mod, all: &[Mod], game: Versions) -> Vec<String> {
    mod_.about.rules.iter().filter_map(|rule| {
        let built_in = BUILT_IN.iter().find(|known| known.0 == rule.id);
        let other = all.iter().find(|other| other.id == rule.id && other.works());
        let name = built_in.map(|known| known.1).or(other.map(|other| other.name.as_str())).unwrap_or(&rule.id);
        let have = match rule.id.as_str() { "amongus" => Some(game?.1), "droidbridge" => Some(game?.2), "amongusclip" => Some(env!("CARGO_PKG_VERSION")), _ => other.map(|other| other.about.version.as_str()) };
        match (rule.kind, have, versions::check(have, &rule.versions)) {
            (Kind::Recommends, None, _) => Some(format!("It works better with the mod {name}")),
            (Kind::Recommends, _, Ok(Some(needs))) => Some(format!("It works better with {name} {}", clean(&needs, 80))),
            (Kind::Conflicts, Some(_), Ok(None)) => Some(format!("It may not work well with {name}")),
            _ => None,
        }
    }).collect()
}

/// The file patches of all mods that are on, with what is in them.
pub fn patches(data: &Path, game: Versions) -> Result<Vec<(Applied, Vec<u8>)>> {
    let mut found = Vec::new();
    for mod_ in all(data, game).into_iter().filter(Mod::works) {
        for path in mod_.patches { found.push((Applied { id: mod_.id.clone(), stamp: stamp(&path)?, path: path.clone() }, fs::read(path)?)); }
    }
    Ok(found)
}

pub fn print(data: &Path, game: Versions) -> Result<()> {
    private_dir(&folder(data))?;
    println!("Mods in {}:", folder(data).display());
    let all = all(data, game);
    if all.is_empty() { println!("  none"); }
    for mod_ in all {
        let state = match &mod_.problem { None if mod_.ours => format!("{}, comes with AmongUsClip", if mod_.on { "on" } else { OFF }), Some(problem) => format!("not usable: {problem}"), None if mod_.on => "on".into(), None => OFF.into() };
        println!("  {} ({}): {state}", mod_.id, format!("{} {}", mod_.name, mod_.by()).trim());
        for warning in mod_.warnings { println!("      {warning}"); }
    }
    Ok(())
}

/// The installed mod with this id.
fn named(data: &Path, id: &str) -> Result<Mod> {
    all(data, None).into_iter().find(|mod_| id != "?" && mod_.id == id).ok_or_else(|| format!("There is no mod {id} in {}", folder(data).display()).into())
}
/// Turn one on or off. A game that runs notices it. Returns whether it changes the game's files.
fn switch(data: &Path, id: &str, on: bool) -> Result<bool> {
    let mod_ = named(data, id)?;
    if mod_.source.is_dir() && !mod_.ours {
        let off = mod_.source.join(OFF);
        if !on { fs::write(off, "")?; } else if off.exists() { fs::remove_file(off)?; }
    } else {
        // What the player chose stays when the file is replaced by a newer one.
        let file = if mod_.ours { "mods-on" } else { "mods-off" };
        let mut all = ids(data, file);
        let changed = if on == mod_.ours { all.insert(id.into()) } else { all.remove(id) };
        if changed { replace(&data.join(file), &all.iter().map(|id| format!("{id}\n")).collect::<String>())?; }
    }
    Ok(!mod_.patches.is_empty())
}
/// The same for the command, which says what happens.
pub fn turn(data: &Path, id: &str, on: bool) -> Result<()> {
    let restart = switch(data, id, on)?;
    println!("{id} is {}{}", if on { "on" } else { OFF }, if restart { ". It changes the game's files, which needs a new start of the game" } else { "" });
    Ok(())
}
/// Open one of a mod's links, as its mod.json has it.
fn visit(data: &Path, id: &str, what: &str) -> Result<()> {
    let mod_ = named(data, id)?;
    let link = mod_.about.contact.iter().find(|contact| contact.0 == what).and_then(|(what, value)| about::link(what, value)).ok_or(format!("The mod {id} has no such link"))?;
    open(&link)
}
/// With the desktop's own program for it.
fn open(what: &str) -> Result<()> {
    if crate::bridge::hidden() { println!("Would open {what}"); return Ok(()); }
    let mut program = Command::new("xdg-open").arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || program.wait());
    Ok(())
}

/// Keeps the game's copies up to date.
struct Copies {
    data: PathBuf, code: u64, game: String, droidbridge: String, to: PathBuf,
    /// The file patches that are in this game.
    applied: Vec<Applied>,
    /// The copies of files as they were at that time.
    known: HashMap<PathBuf, (Stamp, String)>,
    /// Files that just changed. Whoever writes them may not be done.
    fresh: HashMap<PathBuf, Stamp>,
    list: String,
    /// What the game's page shows.
    shown: String,
    /// When a link was opened last.
    visited: Option<Instant>,
}
/// What the page in the game shows: the folder, and then a line for each mod with its id, `on`
/// or `off`, its name, its version and authors, what to know about it, the file with its icon,
/// its description, its license and who needs it. Then come the names of its contacts, each with what to show
/// and whether that is a link.
fn shown(data: &Path, all: &[Mod], applied: &[Applied], icon: &mut dyn FnMut(&Mod) -> String) -> String {
    // The page would take some signs for markup. The game can show other languages.
    let text = |text: &str, most: usize| text.chars().map(|c| match c { '<' => '(', '>' => ')', c if c.is_control() => ' ', c => c }).take(most).collect::<String>();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let to = folder(data);
    let place = home.and_then(|home| to.strip_prefix(home).ok().map(|rest| format!("~/{}", rest.display()))).unwrap_or_else(|| to.display().to_string());
    let mut lines = text(&place, 150) + "\n";
    let mut all: Vec<_> = all.iter().collect();
    all.sort_by_key(|mod_| mod_.name.to_lowercase());
    for (i, mod_) in all.into_iter().take(100).enumerate() {
        // The page has to tell those without a proper id apart.
        let id = if mod_.id == "?" { format!("?{i}") } else { mod_.id.clone() };
        let there = |path: &PathBuf| stamp(path).is_ok_and(|stamp| applied.iter().any(|applied| applied.path == *path && applied.stamp == stamp));
        let waits = if mod_.on { !mod_.patches.iter().all(there) } else { applied.iter().any(|applied| applied.id == mod_.id) };
        let note = match &mod_.problem {
            Some(problem) => format!("Not usable: {problem}"),
            None if waits => format!("Restart the game to turn it {}", if mod_.on { "on" } else { OFF }),
            None => mod_.warnings.join(". "),
        };
        let about = &mod_.about;
        let mut parts = vec![id, if mod_.on { "on" } else { OFF }.into(), text(&mod_.name, 40), text(&mod_.by(), 60), text(&note, 160), icon(mod_), text(&about.description, 400), text(&about.license, 60), match about.environment.as_str() { "client" => "Only you need it", "host" => "Only the host needs it", "everyone" => "Everyone in the lobby needs it", _ => "" }.into()];
        for (what, value) in about.contact.iter().filter(|(what, _)| clean(what, 20) == *what && !what.contains('<')).take(8) {
            // For a link the place is enough.
            let short = if what == "email" { value } else { value.split_once("://").map_or(value.as_str(), |(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest)) };
            parts.extend([what.clone(), text(short, 40), if about::link(what, value).is_some() { "link" } else { "" }.into()]);
        }
        lines += &(parts.join("\t") + "\n");
    }
    lines
}
/// Write a file that the game reads, in one step.
fn replace(to: &Path, text: &str) -> Result<()> {
    let part = to.with_extension("part");
    fs::write(&part, text)?;
    Ok(fs::rename(part, to)?)
}
impl Copies {
    fn new(data: &Path, (code, game, droidbridge): (u64, &str, &str), save: &Path, applied: Vec<Applied>) -> Result<Self> {
        none(save)?;
        let to = save.join(".mods");
        private_dir(&to)?;
        Ok(Self { data: data.into(), code, game: game.into(), droidbridge: droidbridge.into(), to, applied, known: HashMap::new(), fresh: HashMap::new(), list: String::new(), shown: String::new(), visited: None })
    }
    /// The copy's name. A changed file gets another one, as the game keeps what it has loaded.
    fn copy(&mut self, id: &str, library: &Path, kind: &str, wait: bool) -> Result<Option<String>> {
        let stamp = stamp(library)?;
        let before = self.known.get(library);
        if let Some((_, name)) = before.filter(|known| known.0 == stamp) { return Ok(Some(name.clone())); }
        // What is unpacked does not change any more.
        let wait = wait && !library.starts_with(archive::cache(&self.data));
        if wait && self.fresh.insert(library.into(), stamp) != Some(stamp) { return Ok(before.map(|known| known.1.clone())); }
        let content = fs::read(library)?;
        let name = format!("{id}-{}.{kind}", &hex(&Sha256::digest(&content))[..16]);
        let (part, to) = (self.to.join("part"), self.to.join(&name));
        if !to.exists() { fs::write(&part, content)?; fs::rename(&part, &to)?; }
        self.known.insert(library.into(), (stamp, name.clone()));
        Ok(Some(name))
    }
    /// Write the list if something is different. Returns how many mods of the player are on it.
    fn update(&mut self, wait: bool) -> Result<usize> {
        let (mut list, mut count) = (String::new(), 0);
        let mut all = all(&self.data, Some((self.code, &self.game, &self.droidbridge)));
        let (data, applied) = (self.data.clone(), std::mem::take(&mut self.applied));
        let shown = shown(&data, &all, &applied, &mut |mod_| mod_.about.icon.as_deref().and_then(|icon| self.copy(&mod_.id, icon, "png", wait).ok().flatten()).unwrap_or_default());
        self.applied = applied;
        if shown != self.shown { replace(&self.to.join("shown"), &shown)?; self.shown = shown; }
        all.retain(|mod_| mod_.on);
        for applied in &self.applied {
            count += 1;
            if !all.iter().any(|mod_| mod_.patches.contains(&applied.path)) { list += &format!("!what mod {} changed in the game's files stays until the next start\n", applied.id); }
        }
        let (mut loaded, mut ours) = (0, 0);
        for mod_ in all {
            let problem = if loaded == MOST { Some(format!("there can be only {MOST}")) } else { mod_.problem.clone() };
            if let Some(problem) = problem { list += &format!("!mod {} is not used: {problem}\n", mod_.id); continue; }
            // Its library may need the changes.
            let there = |path: &PathBuf| stamp(path).is_ok_and(|stamp| self.applied.iter().any(|applied| applied.path == *path && applied.stamp == stamp));
            if !mod_.patches.iter().all(there) { list += &format!("!mod {} changes the game's files, so it needs a new start of the game\n", mod_.id); continue; }
            let Some(library) = &mod_.library else { continue; };
            match self.copy(&mod_.id, library, "so", wait) {
                Ok(Some(file)) => { list += &format!("{file}\t{}\n", mod_.name); loaded += 1; ours += usize::from(mod_.ours); }
                Ok(None) => {}
                Err(error) => list += &format!("!mod {} is not used: {error}\n", mod_.id),
            }
        }
        if list != self.list {
            replace(&self.to.join("list"), &list)?;
            self.list = list;
        }
        // Ours are not the first to blame if the game crashes.
        Ok(count + loaded - ours)
    }
    /// Do what the page in the game asked for since the last time: `on ID`, `off ID`,
    /// `open ID CONTACT` or `show folder`. Anything in the game can ask, so this does nothing but turn
    /// installed mods on and off, and open their folder and the links in their files, not too many at once.
    fn obey(&mut self, at: &mut u64) -> bool {
        let Some(text) = said(&self.to.join("want"), at) else { return false; };
        for line in text.lines() {
            let Some((what, rest)) = line.split_once(' ') else { continue; };
            let done = match what {
                "on" | OFF => switch(&self.data, rest, what == "on").map(|_| ()),
                "open" | "show" if self.visited.is_some_and(|last| last.elapsed() < Duration::from_secs(1)) => continue,
                "show" if rest == "folder" => {
                    self.visited = Some(Instant::now());
                    open(&folder(&self.data).to_string_lossy())
                }
                "open" => {
                    self.visited = Some(Instant::now());
                    let (id, what) = rest.split_once(' ').unwrap_or((rest, ""));
                    visit(&self.data, id, what)
                }
                _ => continue,
            };
            if let Err(error) = done { eprintln!("{error}"); }
        }
        true
    }
}
/// What the mods and patch/mods.rs said since the last time.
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

/// For a game without mods, if the last one left some there.
pub fn none(save: &Path) -> Result<()> {
    for old in [".mods", ".plugins"].map(|old| save.join(old)) { if old.exists() { fs::remove_dir_all(old)?; } }
    Ok(())
}

/// Mods for one game, until this is dropped.
pub struct Session { stop: Option<Sender<()>>, thread: Option<JoinHandle<bool>> }
impl Session {
    pub fn start(data: &Path, game: (u64, &str, &str), save: &Path, applied: Vec<Applied>) -> Result<Self> {
        private_dir(&folder(data))?;
        let mut copies = Copies::new(data, game, save, applied)?;
        let mut used = copies.update(false)? > 0;
        let (stop, stopped) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let (mut at, mut asked) = (0, 0);
            for turn in 1.. {
                // A click in the game should not wait for long. The folder needs no such hurry.
                let ends = stopped.recv_timeout(Duration::from_millis(200)) != Err(RecvTimeoutError::Timeout);
                if let Some(text) = said(&copies.to.join("said"), &mut at) { eprint!("{text}"); }
                let clicked = copies.obey(&mut asked);
                if ends { break; }
                if !clicked && turn % 5 != 0 { continue; }
                match copies.update(true) { Ok(count) => used |= count > 0, Err(error) => eprintln!("The mods stay as they are: {error}") }
            }
            let _ = fs::remove_dir_all(&copies.to);
            used
        });
        Ok(Self { stop: Some(stop), thread: Some(thread) })
    }
    /// Returns whether the game had any mod.
    pub fn end(mut self) -> bool { self.finish() }
    fn finish(&mut self) -> bool {
        self.stop = None;
        self.thread.take().is_some_and(|thread| thread.join().unwrap_or(true))
    }
}
impl Drop for Session { fn drop(&mut self) { self.finish(); } }

#[cfg(test)]
mod tests;
