//! The entry in the applications menu, and the program's own place.
use crate::{profile::title, Result};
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

fn entry(program: &Path, icon: &Path, profile: Option<&str>) -> String {
    let (name, exec, icon) = (title(profile), quote(program) + &profile.map_or(String::new(), |name| format!(" --profile {name}")), icon.display());
    // An entry for one profile has nothing to choose.
    let (choose, profiles) = if profile.is_some() { ("", String::new()) } else { ("profiles;", format!("\n[Desktop Action profiles]\nName=Choose a profile\nExec={exec} --profiles\n")) };
    format!("[Desktop Entry]\nType=Application\nName={name}\nComment=Play Among Us\nExec={exec}\nIcon={icon}\nTerminal=false\nCategories=Game;\n\
        Keywords=impostor;crewmate;amongusclip;\nStartupWMClass=DroidBridge\nActions={choose}voice;practice;login;\n\n\
        [Desktop Action voice]\nName=Play with voice chat (BetterCrewLink)\nExec={exec} --voice\n\n\
        [Desktop Action practice]\nName=Practice on The Skeld (offline)\nExec={exec} --practice\n\n[Desktop Action login]\nName=Sign in to Google again\nExec={exec} --login\n{profiles}")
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

pub fn add(data: &Path, profile: Option<&str>) -> Result<()> {
    let program = place()?;
    let folder = applications(data)?;
    fs::create_dir_all(&folder)?;
    fs::write(folder.join(file(profile)), entry(&program, &data.join("icon.png"), profile))?;
    refresh(&folder);
    Ok(())
}

/// Bring the program in its place up to date, since it reads the options before
/// it starts a newer one, and the entry of a version that had fewer actions.
pub fn renew(data: &Path) -> Result<()> {
    let old = fs::read_to_string(applications(data)?.join(file(None))).unwrap_or_default();
    // Only an installed copy may take the place of the program.
    if old.is_empty() || !env::current_exe()?.starts_with(data.join("programs")) { return Ok(()); }
    if !old.contains("\nActions=profiles;") { return add(data, None); }
    if fs::read(program()?).is_ok_and(|old| fs::read("/proc/self/exe").is_ok_and(|new| old != new)) { place()?; }
    Ok(())
}

/// Remove the entry of one profile, or everything.
pub fn remove(data: &Path, profile: Option<&str>) -> Result<()> {
    let folder = applications(data)?;
    let mut paths = vec![folder.join(file(profile))];
    if profile.is_none() {
        paths.push(program()?);
        paths.extend(fs::read_dir(&folder).into_iter().flatten().flatten().filter(|entry| entry.file_name().to_str().is_some_and(|name| name.starts_with("amongusclip-") && name.ends_with(".desktop"))).map(|entry| entry.path()));
    }
    for path in paths { if path.exists() { fs::remove_file(path)?; } }
    refresh(&folder);
    Ok(())
}

#[cfg(test)]
mod tests;
