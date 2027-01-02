//! What a plugin says about itself in plugin.json, which is like the fabric.mod.json
//! of Fabric's mods for Minecraft:
//! https://wiki.fabricmc.net/documentation:fabric_mod_json_spec
use super::versions;
use serde_json::{json, Value};
use std::{fs, io::Read, path::{Path, PathBuf}};

/// What is not a plugin but can be depended on.
pub const BUILT_IN: [(&str, &str); 3] = [("amongus", "Among Us"), ("amongusclip", "AmongUsClip"), ("droidbridge", "DroidBridge")];
const ICON_LARGEST: u64 = 512 << 10;
type Checked<T> = Result<T, String>;

/// How another plugin, or what is built in, matters to a plugin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Depends, Recommends, Suggests, Breaks, Conflicts }
#[derive(Clone, Debug, PartialEq)]
pub struct Rule { pub kind: Kind, pub id: String, pub versions: Value }

#[derive(Debug, Default, PartialEq)]
pub struct About {
    pub id: String, pub version: String, pub name: String, pub description: String, pub authors: Vec<String>, pub license: String,
    /// Who has to have it: `client`, `host` or `everyone`. Empty if it does not say.
    pub environment: String,
    /// What it is, and the address or text.
    pub contact: Vec<(String, String)>,
    pub icon: Option<PathBuf>, pub rules: Vec<Rule>, pub api: u64,
    /// Mistakes that do not matter to the game.
    pub mistakes: Vec<String>,
}

/// As in Fabric, but a single letter is fine too.
fn good_id(id: &str) -> bool { (1..=64).contains(&id.len()) && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b)) }

/// Read plugin.json. Plugins for AmongUsClip before 0.5.13 have a plugin.txt instead, with lines such as `api=1`.
pub fn read(dir: &Path) -> Checked<About> {
    let file = dir.join("plugin.json");
    if !file.exists() { return old(dir); }
    let text = fs::read_to_string(file).map_err(|_| "its plugin.json cannot be read")?;
    let json: Value = serde_json::from_str(&text).map_err(|error| format!("its plugin.json has a mistake: {error}"))?;
    if !json.is_object() { return Err("its plugin.json has to start with {".into()); }
    let mut about = About { api: 1, ..About::default() };
    for (to, what) in [(&mut about.id, "id"), (&mut about.version, "version")] { *to = json[what].as_str().map(str::trim).filter(|text| !text.is_empty()).ok_or(format!("its plugin.json has no \"{what}\""))?.into(); }
    if !good_id(&about.id) { return Err("its id has to start with a-z, and have only a-z, 0-9, - and _, at most 64".into()); }
    if BUILT_IN.iter().any(|known| known.0 == about.id) { return Err(format!("its id cannot be {}", about.id)); }
    if !json["api"].is_null() { about.api = json["api"].as_u64().ok_or("the \"api\" in its plugin.json has to be a number")?; }
    about.rules = rules(&json)?;
    // Nothing from here on stops it from working.
    let mut wrong = Vec::new();
    let mut text = |what: &str| match &json[what] { Value::Null => String::new(), Value::String(text) => text.trim().into(), _ => { wrong.push(format!("its \"{what}\" is not a text")); String::new() } };
    (about.name, about.description) = (text("name"), text("description"));
    let list = |what: &str| match &json[what] { Value::Null => Vec::new(), Value::Array(all) => all.clone(), one => vec![one.clone()] };
    about.license = list("license").iter().filter_map(Value::as_str).map(str::trim).collect::<Vec<_>>().join(", ");
    about.authors = list("authors").iter().filter_map(|one| one.as_str().or(one["name"].as_str())).map(|name| name.trim().into()).collect();
    match &json["contact"] {
        Value::Null => {}
        Value::Object(all) => {
            for (what, value) in all {
                match value.as_str().map(str::trim).filter(|value| proper(what, value)) { Some(value) => about.contact.push((what.clone(), value.into())), None => wrong.push(format!("its contact \"{what}\" is not a proper {}", if what == "email" { "address" } else { "link" })) }
            }
            // The ones that Fabric knows come first.
            about.contact.sort_by_key(|(what, _)| ["homepage", "sources", "issues", "email", "irc"].iter().position(|known| known == what).unwrap_or(5));
        }
        _ => wrong.push("its \"contact\" has to be in { }".into()),
    }
    let environment = json["environment"].as_str().unwrap_or_default();
    if ["client", "host", "everyone"].contains(&environment) { about.environment = environment.into(); } else if !json["environment"].is_null() { wrong.push("its \"environment\" is not client, host or everyone".into()); }
    match icon(dir, &json["icon"]) { Ok(icon) => about.icon = icon, Err(why) => wrong.push(why) }
    about.mistakes = wrong;
    Ok(about)
}
fn old(dir: &Path) -> Checked<About> {
    let text = fs::read_to_string(dir.join("plugin.txt")).map_err(|_| "it has no plugin.json")?;
    let value = |name: &str| text.lines().filter_map(|line| line.split_once('=')).find(|(key, _)| key.trim() == name).map(|(_, value)| value.trim()).filter(|value| !value.is_empty());
    let text = |name: &str| value(name).unwrap_or_default().to_string();
    let games = value("game").map(|games| json!({"depends": {"amongus": games.split(',').map(str::trim).collect::<Vec<_>>()}}));
    Ok(About {
        id: dir.file_name().unwrap_or_default().to_string_lossy().into(), version: text("version"), name: text("name"), authors: value("author").map(String::from).into_iter().collect(),
        api: value("api").and_then(|api| api.parse().ok()).unwrap_or(0), rules: games.map_or(Ok(Vec::new()), |games| rules(&games))?, ..About::default()
    })
}
fn rules(json: &Value) -> Checked<Vec<Rule>> {
    let mut found = Vec::new();
    for (what, kind) in [("depends", Kind::Depends), ("recommends", Kind::Recommends), ("suggests", Kind::Suggests), ("breaks", Kind::Breaks), ("conflicts", Kind::Conflicts)] {
        let all = match &json[what] { Value::Null => continue, Value::Object(all) => all, _ => return Err(format!("the \"{what}\" in its plugin.json has to be in {{ }}")) };
        for (id, versions) in all {
            if !good_id(id) { return Err(format!("the \"{what}\" in its plugin.json has something that is not an id")); }
            versions::check(None, versions).map_err(|()| format!("the version of {id} in its \"{what}\" is not understood"))?;
            found.push(Rule { kind, id: id.clone(), versions: versions.clone() });
        }
    }
    Ok(found)
}

/// Where a browser or another program can go. Anything else is only shown.
pub fn link(what: &str, value: &str) -> Option<String> {
    if what == "email" { return Some(format!("mailto:{value}")); }
    ["https://", "http://", "ircs://", "irc://"].iter().any(|start| value.strip_prefix(start).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric()))).then(|| value.into())
}
fn proper(what: &str, value: &str) -> bool {
    // These end up in the command that opens them.
    if value.is_empty() || value.len() > 500 || !value.bytes().all(|b| b.is_ascii_graphic()) { return !matches!(what, "email" | "homepage" | "issues" | "sources" | "irc") && !value.is_empty() && value.len() <= 500; }
    let web = value.starts_with("https://") || value.starts_with("http://");
    match what {
        "email" => value.split_once('@').is_some_and(|(name, place)| !name.is_empty() && !name.starts_with('-') && place.contains('.') && !place.starts_with('.') && !place.ends_with('.') && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"@.!#$%*/^_`{|}~+-='".contains(&b)) && value.matches('@').count() == 1),
        "homepage" | "issues" => web && link(what, value).is_some(),
        "irc" => value.starts_with("irc") && link(what, value).is_some(),
        "sources" => value.contains("://") || value.contains('@'),
        _ => true,
    }
}

/// A picture in the plugin's folder: its path, or several by their sizes.
fn icon(dir: &Path, json: &Value) -> Checked<Option<PathBuf>> {
    let path = match json {
        Value::Null => return Ok(None),
        Value::String(path) => path,
        Value::Object(all) => all.iter().filter_map(|(size, path)| Some((size.parse::<u32>().ok()?, path.as_str()?))).max().ok_or("its \"icon\" names no picture")?.1,
        _ => return Err("its \"icon\" is not a path".into()),
    };
    let missing = || format!("its icon {path} is not there");
    // It must not take a file from somewhere else.
    let file = dir.join(path).canonicalize().map_err(|_| missing())?;
    if !file.starts_with(dir.canonicalize().map_err(|_| missing())?) { return Err("its icon is not in its folder".into()); }
    let mut head = [0; 24];
    let size = fs::File::open(&file).and_then(|mut file| { file.read_exact(&mut head)?; Ok(file.metadata()?.len()) }).map_err(|_| "its icon cannot be read")?;
    if head[..8] != *b"\x89PNG\r\n\x1a\n" || head[12..16] != *b"IHDR" { return Err("its icon is not a PNG picture".into()); }
    let side = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    if size > ICON_LARGEST || !(1..=1024).contains(&side(16)) || !(1..=1024).contains(&side(20)) { return Err("its icon is larger than 1024 by 1024 dots or 512 KB".into()); }
    Ok(Some(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contacts_are_checked() {
        for (what, good, bad) in [
            ("email", "me@example.com a.b+c@x.co.uk", "me @x.y me@x a@b@c.d -a@b.c me@example.com?subject=x"),
            ("homepage", "https://example.com http://x", "example.com ftp://x https:// https://-x javascript:alert(1)"),
            ("irc", "irc://irc.esper.net:6667/charset", "https://x irc.esper.net"),
            ("sources", "https://github.com/a/b git://x.y/z git@github.com:a/b.git", "github.com/a"),
            ("discord", "https://discord.gg/x someone", ""),
        ] {
            for value in good.split_whitespace() { assert!(proper(what, value), "{what} {value}"); }
            for value in bad.split_whitespace() { assert!(!proper(what, value), "{what} {value}"); }
        }
        assert!(!proper("homepage", "https://x y") && !proper("homepage", "") && proper("discord", "Some One"));
        assert_eq!(link("email", "a@b.c").unwrap(), "mailto:a@b.c");
        for only_text in ["git://x/y", "file:///etc/passwd", "--help", "someone"] { assert_eq!(link("sources", only_text), None); }
    }
}
