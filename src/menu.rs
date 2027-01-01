//! The entry in the applications menu, and the program's own place.
use crate::{hex, profile::{plain, title}, Result};
use sha2::{Digest, Sha256};
use std::{env, fs, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, process::Command};

fn program() -> Result<PathBuf> { Ok(PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?).join(".local/bin/amongusclip")) }
fn file(profile: Option<&str>) -> String { profile.map_or("amongusclip.desktop".into(), |name| format!("amongusclip-{name}.desktop")) }
fn applications(data: &Path) -> Result<PathBuf> { Ok(data.parent().ok_or("no folder")?.join("applications")) }

/// A value for Exec: quoted, with the characters escaped that need it.
fn quote(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        match c { '"' | '`' | '$' => { out += "\\\\"; out.push(c); } '\\' => out += "\\\\\\\\", '%' => out += "%%", _ => out.push(c) }
    }
    out + "\""
}

/// Starts the option whose value stands for everything in the entry. GNOME takes
/// a changed entry only if its name, comment, command or icon differ, so new
/// actions alone would not show until the next login. With this the command
/// always differs. The program itself ignores it.
const MARK: &str = " --entry ";
fn mark(entry: &str) -> Option<&str> { entry.split_once(MARK)?.1.split_whitespace().next() }

fn entry(program: &Path, icon: &Path, profile: Option<&str>) -> String {
    let (name, exec, icon) = (title(profile), quote(program) + &profile.map_or(String::new(), |name| format!(" --profile {name}")), icon.display());
    // An entry for one profile has nothing to choose.
    let (choose, profiles) = if profile.is_some() { ("", String::new()) } else { ("profiles;", format!("\n[Desktop Action profiles]\nName=Choose a profile\nExec={exec} --profiles\n")) };
    let start = format!("[Desktop Entry]\nType=Application\nName={name}\nComment=Play Among Us with one or more accounts\nExec={exec}");
    let rest = format!("\nIcon={icon}\nTerminal=false\nCategories=Game;\n\
        Keywords=impostor;crewmate;amongusclip;\nStartupWMClass=DroidBridge\nActions={choose}voice;practice;login;\n\n\
        [Desktop Action voice]\nName=Play with voice chat (BetterCrewLink)\nExec={exec} --voice\n\n\
        [Desktop Action practice]\nName=Practice on The Skeld (offline)\nExec={exec} --practice\n\n[Desktop Action login]\nName=Sign in to Google again\nExec={exec} --login\n{profiles}");
    let sum = hex(&Sha256::digest(format!("{start}{rest}")));
    format!("{start}{MARK}{}{rest}", &sum[..12])
}

fn refresh(folder: &Path) { let _ = Command::new("update-desktop-database").arg("-q").arg(folder).status(); }

/// Put this program in its place, and return that.
fn place() -> Result<PathBuf> {
    let (program, from) = (program()?, env::current_exe()?);
    if program != from {
        fs::create_dir_all(program.parent().ok_or("no folder")?)?;
        let new = program.with_extension("new");
        fs::copy(&from, &new)?;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
        fs::rename(new, &program)?;
    }
    Ok(program)
}

/// Write an entry at once, since the desktop may read it at any moment.
fn write(folder: &Path, profile: Option<&str>, text: &str) -> Result<()> {
    let (path, new) = (folder.join(file(profile)), folder.join(format!(".{}.{}", file(profile), std::process::id())));
    fs::write(&new, text)?;
    Ok(fs::rename(new, path)?)
}
/// The entries that there are: None is the main one, the others are for a profile.
fn entries(folder: &Path) -> Vec<Option<String>> {
    let names = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok());
    names.filter_map(|name| match name.strip_prefix("amongusclip")?.strip_suffix(".desktop")? {
        "" => Some(None),
        profile => profile.strip_prefix('-').filter(|name| plain(name)).map(|name| Some(name.into())),
    }).collect()
}

pub fn add(data: &Path, profile: Option<&str>) -> Result<()> {
    let program = place()?;
    let folder = applications(data)?;
    fs::create_dir_all(&folder)?;
    write(&folder, profile, &entry(&program, &data.join("icon.png"), profile))?;
    refresh(&folder);
    Ok(())
}

/// Bring the program in its place up to date, since it reads the options before
/// it starts a newer one, and every entry that another version made. One that
/// the user changed stays until this program has something new for it.
pub fn renew(data: &Path) -> Result<()> {
    let folder = applications(data)?;
    let entries = entries(&folder);
    // Only an installed copy may take the place of the program.
    if entries.is_empty() || !env::current_exe()?.starts_with(data.join("programs")) { return Ok(()); }
    let program = program()?;
    // First the program: the entries may use options that an older one lacks.
    if fs::read(&program).is_ok_and(|old| fs::read("/proc/self/exe").is_ok_and(|new| old != new)) { place()?; }
    let mut changed = false;
    for profile in entries {
        let (profile, old) = (profile.as_deref(), fs::read_to_string(folder.join(file(profile.as_deref()))).unwrap_or_default());
        let new = entry(&program, &data.join("icon.png"), profile);
        if mark(&old) != mark(&new) { write(&folder, profile, &new)?; changed = true; }
    }
    if changed { refresh(&folder); }
    Ok(())
}

/// Remove the entry of one profile, or everything.
pub fn remove(data: &Path, profile: Option<&str>) -> Result<()> {
    let folder = applications(data)?;
    let mut paths = vec![folder.join(file(profile))];
    if profile.is_none() {
        paths.push(program()?);
        paths.extend(entries(&folder).iter().map(|profile| folder.join(file(profile.as_deref()))));
    }
    for path in paths { if path.exists() { fs::remove_file(path)?; } }
    refresh(&folder);
    Ok(())
}

#[cfg(test)]
mod tests;
