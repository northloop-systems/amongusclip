use super::*;
use crate::tests::Folder;

const GAME: Versions = Some((7, "2026.1.7", "0.4.7"));

/// The start of an ARM64 library, and something to tell it from others.
fn code(what: &str) -> Vec<u8> {
    let mut code = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\xb7\0".to_vec();
    code.extend(what.bytes());
    code
}
fn mod_(data: &Path, id: &str, about: &str, code: &[u8]) {
    let dir = folder(data).join(id);
    fs::create_dir_all(&dir).unwrap();
    // With what it needs, unless the test says something about that.
    let about = serde_json::from_str::<serde_json::Value>(about).map_or(about.into(), |mut json| { for (what, value) in [("id", id), ("version", "1.0")] { if json[what].is_null() { json[what] = value.into(); } } json.to_string() });
    fs::write(dir.join("mod.json"), about).unwrap();
    fs::write(dir.join("mod.so"), code).unwrap();
}
fn problem(data: &Path, id: &str) -> Option<String> { all(data, GAME).into_iter().find(|p| p.id == id).unwrap().problem }

#[test]
fn a_mod_says_what_it_is() {
    let data = Folder::new("mod-about");
    assert_eq!(all(&data, None), []);
    mod_(&data, "zoo", r#"{"api": 1}"#, &code(""));
    mod_(&data, "hello", r#"{"name": "Hello \u001b[1m there", "version": "2", "authors": [{"name": "Me"}], "api": 1, "colour": "red"}"#, &code(""));
    let [hello, zoo] = &all(&data, None)[..] else { panic!() };
    assert_eq!((hello.name.as_str(), hello.by().as_str(), hello.on, &hello.problem), ("Hello [1m there", "2 by Me", true, &None));
    assert_eq!((zoo.name.as_str(), zoo.by().as_str()), ("zoo", "1.0"));
    print(&data, None).unwrap();
}

#[test]
fn what_does_not_fit_is_explained() {
    let data = Folder::new("mod-wrong");
    for (id, about, code, why) in [
        ("old", r#"{"api": 0}"#, code(""), "version 0 of the mod interface"),
        ("game", r#"{"api": 1, "depends": {"amongus": ["2026.1.5", "2026.1.6"]}}"#, code(""), "needs Among Us 2026.1.5 or 2026.1.6, and this is 2026.1.7"),
        ("text", r#"{"api": 1}"#, b"#!/bin/sh".to_vec(), "cannot be read"),
        ("other", r#"{"api": 1}"#, b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0".to_vec(), "not a library for ARM64"),
    ] {
        mod_(&data, id, about, &code);
        assert!(problem(&data, id).unwrap().contains(why), "{id}");
    }
    mod_(&data, "good", r#"{"api": 1, "depends": {"amongus": ["2026.1.6", "2026.1.7"]}}"#, &code(""));
    assert_eq!(problem(&data, "good"), None);
    fs::remove_file(folder(&data).join("good/mod.json")).unwrap();
    assert!(problem(&data, "good").unwrap().contains("no mod.json"));
}

#[test]
fn a_mod_can_depend_on_versions() {
    let data = Folder::new("mod-depends");
    let needs = |needs: &str| { mod_(&data, "a", &format!(r#"{{"api": 1, "depends": {needs}}}"#), &code("")); problem(&data, "a").unwrap_or_default() };
    for good in ["{}", r#"{"amongus": "2026.1.7", "droidbridge": "0.4.7.0", "amongusclip": ">=0.5.12"}"#, r#"{"amongus": ["2025.1.1", "2026.1.x"]}"#, r#"{"droidbridge": "~0.4"}"#] { assert_eq!(needs(good), "", "{good}"); }
    let mine = env!("CARGO_PKG_VERSION");
    for (bad, why) in [
        (r#"{"amongus": ">=2026.1.8"}"#, "it needs Among Us 2026.1.8 or newer, and this is 2026.1.7"),
        (r#"{"amongus": ["2026.1.6", ">=2026.2"]}"#, "it needs Among Us 2026.1.6 or 2026.2 or newer, and this is 2026.1.7"),
        (r#"{"droidbridge": ">=0.4.10"}"#, "it needs DroidBridge 0.4.10 or newer, and this is 0.4.7"),
        (r#"{"amongusclip": ">=99"}"#, &format!("it needs AmongUsClip 99 or newer, and this is {mine}")),
        (r#"{"amongos": "1"}"#, "it needs the mod amongos, which is not there"),
        (r#"{"amongus": "=>2026"}"#, "the version of amongus in its \"depends\" is not understood"),
        (r#"{"amongus": []}"#, "the version of amongus in its \"depends\" is not understood"),
        (r#""2026""#, "the \"depends\" in its mod.json has to be in { }"),
    ] { assert_eq!(needs(bad), why); }
    // Without a game there is only AmongUsClip to compare.
    needs(r#"{"amongus": "1"}"#);
    assert_eq!(all(&data, None)[0].problem, None);
    mod_(&data, "a", "{\"api\": 1,}", &code(""));
    assert!(problem(&data, "a").unwrap().starts_with("its mod.json has a mistake: "));
}

#[test]
fn older_mods_have_a_text_file() {
    let data = Folder::new("mod-text");
    mod_(&data, "a", "", &code(""));
    fs::remove_file(folder(&data).join("a/mod.json")).unwrap();
    let text = |text: &str| { fs::write(folder(&data).join("a/plugin.txt"), text).unwrap(); all(&data, GAME).remove(0) };
    let good = text("name = Old\nversion=2\nauthor=Me\napi=1\ngame=2026.1.6, 2026.1.7\n");
    assert_eq!((good.name.as_str(), good.by().as_str(), good.problem), ("Old", "2 by Me", None));
    assert!(text("api=1\ngame=2026.1.6").problem.unwrap().contains("needs Among Us 2026.1.6"));
    assert!(text("api=2").problem.unwrap().contains("version 2"));
}

/// Mods were called plugins once.
#[test]
fn what_was_a_plugin_is_a_mod_now() {
    let data = Folder::new("mod-moved");
    for name in ["a", "b"] { fs::create_dir_all(data.join("plugins").join(name)).unwrap(); fs::write(data.join("plugins").join(name).join("plugin.so"), code("")).unwrap(); }
    fs::write(data.join("plugins/a/plugin.json"), r#"{"id": "a", "version": "1"}"#).unwrap();
    fs::write(data.join("plugins/b/plugin.txt"), "api=1").unwrap();
    fs::write(data.join("plugins-on"), "zoom\n").unwrap();
    fs::create_dir_all(data.join("plugin-files/x")).unwrap();
    moved(&data);
    assert!(all(&data, GAME).iter().map(|mod_| (mod_.id.as_str(), mod_.works())).eq([("a", true), ("b", true)]));
    assert_eq!(fs::read_to_string(data.join("mods-on")).unwrap(), "zoom\n");
    assert!(!data.join("plugins").exists() && !data.join("plugin-files").exists());
    // While an older one is running, it finds them under the old name too.
    let lock = fs::File::create(data.join("lock")).unwrap();
    lock.lock_shared().unwrap();
    fs::rename(data.join("mods"), data.join("plugins")).unwrap();
    for _ in 0..2 { moved(&data); assert!(data.join("plugins/a").exists() && data.join("mods/a").exists()); }
    drop(lock);
    moved(&data);
    assert!(fs::symlink_metadata(data.join("plugins")).is_err() && data.join("mods/a").exists());
    // Nothing that is there already is replaced.
    fs::create_dir_all(data.join("plugins/a")).unwrap();
    moved(&data);
    assert!(data.join("plugins/a").exists() && data.join("mods/a/plugin.so").exists());
    clip(&data, "old.clip", &[("plugin.json", br#"{"id": "old", "version": "1"}"#), ("plugin.so", &code(""))]);
    assert_eq!(problem(&data, "old"), None);
}

#[test]
fn mods_are_turned_off_and_on() {
    let data = Folder::new("mod-off");
    mod_(&data, "a", r#"{"api": 1}"#, &code(""));
    for on in [false, false, true, true] { turn(&data, "a", on).unwrap(); assert_eq!(all(&data, None)[0].on, on); }
    for wrong in ["b", "..", "a/../a", ""] { assert!(turn(&data, wrong, true).is_err(), "{wrong}"); }
}

#[test]
fn the_game_gets_a_list_that_follows_the_folder() {
    let data = Folder::new("mod-list");
    let save = data.join("save");
    fs::create_dir_all(save.join(".mods")).unwrap();
    fs::write(save.join(".mods/said"), "old").unwrap();
    mod_(&data, "a", r#"{"api": 1, "name": "First"}"#, &code("1"));
    mod_(&data, "b", r#"{"api": 2}"#, &code(""));
    let mut copies = Copies::new(&data, (7, "2026.1.7", "0.4.7"), &save, Vec::new()).unwrap();
    assert!(!save.join(".mods/said").exists());
    let list = || fs::read_to_string(save.join(".mods/list")).unwrap();
    assert_eq!(copies.update(false).unwrap(), 1);
    let first = list();
    let (file, rest) = first.split_once('\t').unwrap();
    assert_eq!(fs::read(save.join(".mods").join(file)).unwrap(), code("1"));
    assert!(rest.starts_with("First\n!mod b is not used: it is for version 2"), "{rest}");

    // A file that changes is only taken when it stays the same for a while.
    mod_(&data, "a", r#"{"api": 1, "name": "First"}"#, &code("new"));
    copies.update(true).unwrap();
    assert_eq!(list(), first);
    copies.update(true).unwrap();
    let second = list();
    assert_ne!(second, first);
    assert_eq!(fs::read(save.join(".mods").join(second.split_once('\t').unwrap().0)).unwrap(), code("new"));

    for id in ["a", "b"] { turn(&data, id, false).unwrap(); }
    assert_eq!(copies.update(true).unwrap(), 0);
    assert_eq!(list(), "");
}

#[test]
fn there_is_a_limit() {
    let data = Folder::new("mod-many");
    for i in 0..=MOST { mod_(&data, &format!("p{i:02}"), r#"{"api": 1}"#, &code("")); }
    let mut copies = Copies::new(&data, (7, "", ""), &data.join("save"), Vec::new()).unwrap();
    assert_eq!(copies.update(false).unwrap(), MOST);
    assert!(copies.list.ends_with("!mod p32 is not used: there can be only 32\n"));
}

#[test]
fn what_mods_say_is_shown_line_by_line() {
    let data = Folder::new("mod-said");
    let (file, mut at) = (data.join("said"), 0);
    assert_eq!(said(&file, &mut at), None);
    fs::write(&file, "one\n\x1b[2Jtwo\nthr").unwrap();
    assert_eq!(said(&file, &mut at).unwrap(), "one\n?[2Jtwo\n");
    assert_eq!(said(&file, &mut at), None);
    fs::write(&file, "one\n\x1b[2Jtwo\nthree\n").unwrap();
    assert_eq!(said(&file, &mut at).unwrap(), "three\n");
}

#[test]
fn a_session_knows_whether_there_were_mods() {
    let data = Folder::new("mod-session");
    let save = data.join("save");
    assert!(!Session::start(&data, (7, "", ""), &save, Vec::new()).unwrap().end());
    mod_(&data, "a", r#"{"api": 1}"#, &code(""));
    assert!(Session::start(&data, (7, "", ""), &save, Vec::new()).unwrap().end());
    assert!(!save.join(".mods").exists());
}

/// Adds a file patch with this list to a mod.
fn patch(data: &Path, id: &str, name: &str, list: &str) {
    let dir = folder(data).join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.json"), format!(r#"{{"id": "{id}", "version": "1.0"}}"#)).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(dir.join(name)).unwrap());
    zip.start_file("patch", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut zip, list.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_mod_can_change_files_instead() {
    let data = Folder::new("mod-files");
    const HEAD: &str = "format=1\npackage=x\nversion_code=7\nversion=2026.1.7\nsigner=0\n";
    patch(&data, "a", "1.ddbpatch", &format!("{HEAD}change 11 22 base.apk/classes.dex\nadd 33 base.apk/assets/a b.png\nremove 44 base.apk/old\n"));
    assert_eq!(changes(&folder(&data).join("a/1.ddbpatch"), Some(7)).unwrap(), [("base.apk/classes.dex".into(), "11".into(), "22".into()), ("base.apk/assets/a b.png".into(), "".into(), "33".into()), ("base.apk/old".into(), "44".into(), "".into())]);
    // Made from the official game too, so only one of them can change that file.
    patch(&data, "b", "1.ddbpatch", &format!("{HEAD}change 11 55 base.apk/classes.dex\n"));
    // Made for the game as the first one leaves it.
    patch(&data, "c", "1.ddbpatch", &format!("{HEAD}change 22 66 base.apk/classes.dex\n"));
    patch(&data, "d", "1.ddbpatch", &HEAD.replace('7', "8"));
    fs::create_dir_all(folder(&data).join("e")).unwrap();
    fs::write(folder(&data).join("e/mod.json"), r#"{"id": "e", "version": "1.0"}"#).unwrap();
    fs::write(folder(&data).join("e/bad.ddbpatch"), "no").unwrap();
    assert_eq!(problem(&data, "a"), None);
    assert_eq!(problem(&data, "b").unwrap(), "it changes base.apk/classes.dex, and so does a");
    assert_eq!(problem(&data, "c"), None);
    assert_eq!(problem(&data, "d").unwrap(), "its 1.ddbpatch is for Among Us 2026.1.8");
    assert_eq!(problem(&data, "e").unwrap(), "its bad.ddbpatch is not a DroidBridge patch");
    assert_eq!(patches(&data, GAME).unwrap().iter().map(|(applied, _)| applied.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    // One that is off is in nobody's way.
    turn(&data, "a", false).unwrap();
    assert_eq!(problem(&data, "b"), None);
}

#[test]
fn a_library_waits_for_the_files_that_belong_to_it() {
    let data = Folder::new("mod-both");
    patch(&data, "a", "1.ddbpatch", "version_code=7\nadd 1 base.apk/x\n");
    fs::write(folder(&data).join("a/mod.so"), code("")).unwrap();
    let update = |applied| { let mut copies = Copies::new(&data, (7, "", ""), &data.join("save"), applied).unwrap(); let count = copies.update(false).unwrap(); (count, copies.list) };
    let applied = || patches(&data, GAME).unwrap().into_iter().map(|patch| patch.0).collect::<Vec<_>>();
    assert_eq!(update(Vec::new()), (0, "!mod a changes the game's files, so it needs a new start of the game\n".into()));
    let (count, list) = update(applied());
    assert!(count == 2 && list.starts_with("a-") && list.ends_with(".so\ta\n"), "{list}");
    let before = applied();
    turn(&data, "a", false).unwrap();
    assert_eq!(update(before), (1, "!what mod a changed in the game's files stays until the next start\n".into()));
}

#[test]
fn the_page_in_the_game_shows_all_and_can_switch_them() {
    let data = Folder::new("mod-page");
    let save = data.join("save");
    mod_(&data, "a", r#"{"api": 1, "name": "<b>First", "version": "2", "authors": [{"name": "Me"}]}"#, &code(""));
    mod_(&data, "b", r#"{"api": 2}"#, &code(""));
    patch(&data, "c", "1.ddbpatch", "format=1\nversion_code=7\nadd 33 base.apk/new\n");
    let mut copies = Copies::new(&data, (7, "2026.1.7", "0.4.7"), &save, Vec::new()).unwrap();
    copies.update(false).unwrap();
    let shown = || fs::read_to_string(save.join(".mods/shown")).unwrap().lines().skip(1).map(String::from).collect::<Vec<_>>();
    assert_eq!(shown(), ["a\ton\t(b)First\t2 by Me\t\t\t\t\t", "b\ton\tb\t1.0\tNot usable: it is for version 2 of the mod interface, and this AmongUsClip has 1\t\t\t\t", "c\ton\tc\t1.0\tRestart the game to turn it on\t\t\t\t"]);

    let (want, mut at) = (save.join(".mods/want"), 0);
    assert!(!copies.obey(&mut at));
    fs::write(&want, "off a\noff ../a\noff nobody\nrm a\noff").unwrap();
    assert!(copies.obey(&mut at));
    copies.update(true).unwrap();
    assert!(shown()[0].starts_with("a\toff\t"));
    assert!(!copies.list.contains("First"));
    fs::write(&want, "off a\noff ../a\noff nobody\nrm a\noff c\non a\n").unwrap();
    assert!(copies.obey(&mut at));
    copies.update(true).unwrap();
    assert!(shown()[0].starts_with("a\ton\t"));
    // Nothing of it was in this game, so there is nothing to wait for.
    assert_eq!(shown()[2], "c\toff\tc\t1.0\t\t\t\t\t");
    assert!(copies.list.contains("First"));
    none(&save).unwrap();
    assert!(!save.join(".mods").exists());
    none(&save).unwrap();
}

/// The smallest start of a PNG picture of this size.
fn png(side: u32) -> Vec<u8> { [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &side.to_be_bytes(), &side.to_be_bytes()].concat() }

#[test]
fn a_mod_has_to_say_its_id_and_version() {
    let data = Folder::new("mod-id");
    let dir = folder(&data).join("Some Folder");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.so"), code("")).unwrap();
    let with = |json: &str| { fs::write(dir.join("mod.json"), json).unwrap(); all(&data, GAME).remove(0) };
    for (json, why) in [
        (r#"{"version": "1"}"#, "its mod.json has no \"id\""),
        (r#"{"id": "a", "version": ""}"#, "its mod.json has no \"version\""),
        (r#"{"id": "Abc", "version": "1"}"#, "its id has to start with a-z, and have only a-z, 0-9, - and _, at most 64"),
        (r#"{"id": "../a", "version": "1"}"#, "its id has to start with a-z, and have only a-z, 0-9, - and _, at most 64"),
        (r#"{"id": "amongus", "version": "1"}"#, "its id cannot be amongus"),
        ("[]", "its mod.json has to start with {"),
    ] { let mod_ = with(json); assert_eq!((mod_.id.as_str(), mod_.problem.as_deref()), ("?", Some(why))); }
    // Commands use the id, whatever the folder is called.
    assert_eq!(with(r#"{"id": "my-mod", "version": "1"}"#).problem, None);
    turn(&data, "my-mod", false).unwrap();
    assert!(dir.join("off").exists() && turn(&data, "Some Folder", true).is_err());

    mod_(&data, "another", r#"{"id": "my-mod"}"#, &code(""));
    let both = all(&data, GAME);
    assert_eq!(both.iter().map(|mod_| (mod_.id.as_str(), mod_.problem.as_deref())).collect::<Vec<_>>(), [("my-mod", None), ("?", Some("its id is that of Some Folder"))]);
}

#[test]
fn a_mod_can_describe_itself() {
    let data = Folder::new("mod-describe");
    let save = data.join("save");
    mod_(&data, "a", r#"{"version": "2", "name": "Ä", "description": "For <b>you</b>,\nand für me", "authors": ["Me", {"name": "You", "contact": {}}], "license": ["MIT", "Apache-2.0"], "environment": "host", "icon": "pictures/icon.png",
        "contact": {"discord": "someone", "issues": "https://github.com/me/a/issues", "email": "me@example.com", "homepage": "https://example.com/a?b"}}"#, &code(""));
    fs::create_dir(folder(&data).join("a/pictures")).unwrap();
    fs::write(folder(&data).join("a/pictures/icon.png"), png(128)).unwrap();
    let mut copies = Copies::new(&data, (7, "2026.1.7", ""), &save, Vec::new()).unwrap();
    copies.update(false).unwrap();
    let text = fs::read_to_string(save.join(".mods/shown")).unwrap();
    let parts: Vec<_> = text.lines().nth(1).unwrap().split('\t').collect();
    // The name is in the log too, which has no such letters.
    assert_eq!(parts[..5], ["a", "on", "a", "2 by Me, You", ""]);
    assert_eq!(fs::read(save.join(".mods").join(parts[5])).unwrap(), png(128));
    assert_eq!(parts[6..], ["For (b)you(/b), and für me", "MIT, Apache-2.0", "Only the host needs it", "homepage", "example.com", "link", "issues", "github.com", "link", "email", "me@example.com", "link", "discord", "someone", ""]);

    // Mistakes in these do not stop it.
    fs::write(data.join("secret.png"), png(1)).unwrap();
    fs::write(folder(&data).join("a/large.png"), png(5000)).unwrap();
    for (json, why) in [
        (r#""icon": "no.png""#, "its icon no.png is not there"), (r#""icon": "mod.so""#, "its icon cannot be read"), (r#""icon": {"16": "no.png", "64": "large.png"}"#, "its icon is larger than 1024 by 1024 dots or 512 KB"),
        (r#""icon": "../../secret.png""#, "its icon is not in its folder"), (r#""contact": {"homepage": "file:///x"}"#, "its contact \"homepage\" is not a proper link"), (r#""description": 5"#, "its \"description\" is not a text"), (r#""environment": "server""#, "its \"environment\" is not client, host or everyone"),
    ] { mod_(&data, "a", &format!("{{{json}}}"), &code("")); let found = all(&data, GAME).remove(0); assert_eq!((found.problem, found.warnings), (None, vec![why.to_string()])); }
}

#[test]
fn mods_can_need_each_other() {
    let data = Folder::new("mod-needs");
    let make = |id: &str, version: &str, more: &str| mod_(&data, id, &format!(r#"{{"version": "{version}", {more}}}"#), &code(""));
    let why = |id: &str| problem(&data, id).unwrap_or_default();
    // It is loaded after what it needs.
    make("a", "1", r#""depends": {"lib": "^2.1"}"#);
    make("b", "1", r#""depends": {"a": "*"}"#);
    assert_eq!((why("a").as_str(), why("b").as_str()), ("it needs the mod lib, which is not there", "it needs the mod a, which is not usable"));
    make("lib", "2.0", r#""name": "Library""#);
    assert_eq!(why("a"), "it needs the mod Library 2.1 or newer and older than 3, and this is 2.0");
    make("lib", "2.5", r#""name": "Library""#);
    assert_eq!(all(&data, GAME).iter().map(|mod_| (mod_.id.as_str(), mod_.works())).collect::<Vec<_>>(), [("lib", true), ("a", true), ("b", true)]);
    turn(&data, "lib", false).unwrap();
    assert_eq!(why("a"), "it needs the mod Library, which is off");
    turn(&data, "lib", true).unwrap();
    // In a circle there is no first one, but they have each other.
    make("lib", "2.5", r#""depends": {"b": "1"}"#);
    assert!(all(&data, GAME).iter().all(Mod::works));
    // One of two that break each other is left.
    make("x", "1", r#""breaks": {"y": "<2", "amongus": "1.x"}"#);
    make("y", "1", r#""breaks": {"x": "*"}"#);
    assert_eq!((why("x").as_str(), why("y").as_str()), ("it does not work together with the mod y", ""));
    make("y", "2", r#""name": "y""#);
    assert_eq!(why("x"), "");
    make("x", "1", r#""breaks": {"amongus": "2026.1.x"}"#);
    assert_eq!(why("x"), "it does not work with Among Us 2026.1.7");
    // These are only said.
    make("x", "1", r#""recommends": {"z": "*", "y": ">=3", "lib": ">=2"}, "suggests": {"w": "*"}, "conflicts": {"amongus": "*", "y": "2", "z": "*", "a": "5"}"#);
    let x = all(&data, GAME).into_iter().find(|mod_| mod_.id == "x").unwrap();
    assert!(x.works());
    let mut said = x.warnings.clone();
    said.sort();
    assert_eq!(said, ["It may not work well with Among Us", "It may not work well with y", "It works better with the mod z", "It works better with y 3 or newer"]);
}

/// Puts a mod there as one file.
fn clip(data: &Path, file: &str, parts: &[(&str, &[u8])]) {
    fs::create_dir_all(folder(data)).unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in parts { zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap(); std::io::Write::write_all(&mut zip, content).unwrap(); }
    fs::write(folder(data).join(file), zip.finish().unwrap().into_inner()).unwrap();
}

#[test]
fn a_mod_can_be_one_file() {
    let data = Folder::new("mod-clip");
    let about = |version: &str| format!(r#"{{"id": "one", "version": "{version}", "icon": "pictures/icon.png"}}"#);
    clip(&data, "Some file 1.0.clip", &[("mod.json", about("1.0").as_bytes()), ("mod.so", &code("1")), ("pictures/icon.png", &png(64))]);
    let save = data.join("save");
    let mut copies = Copies::new(&data, (7, "2026.1.7", ""), &save, Vec::new()).unwrap();
    assert_eq!(copies.update(true).unwrap(), 1);
    let loaded = |copies: &Copies| fs::read(save.join(".mods").join(copies.list.split_once('\t').unwrap().0)).unwrap();
    assert_eq!(loaded(&copies), code("1"));
    assert!(copies.shown.contains("one\ton\tone\t1.0\t\tone-"), "{}", copies.shown);
    let unpacked = || fs::read_dir(data.join("mod-files")).unwrap().count();
    assert_eq!(unpacked(), 1);

    // A newer file stays off if the old one was.
    turn(&data, "one", false).unwrap();
    assert!(!all(&data, GAME)[0].on);
    assert_eq!(fs::read_dir(folder(&data)).unwrap().count(), 1);
    fs::remove_file(folder(&data).join("Some file 1.0.clip")).unwrap();
    clip(&data, "one.CLIP", &[("mod.json", about("2.0").as_bytes()), ("mod.so", &code("two"))]);
    assert_eq!((all(&data, GAME)[0].by().as_str(), all(&data, GAME)[0].on), ("2.0", false));
    turn(&data, "one", true).unwrap();
    assert_eq!(copies.update(true).unwrap(), 1);
    assert_eq!((loaded(&copies), unpacked()), (code("two"), 1));

    fs::remove_file(folder(&data).join("one.CLIP")).unwrap();
    assert_eq!((copies.update(true).unwrap(), unpacked()), (0, 0));
}

#[test]
fn a_file_that_is_no_mod_is_explained() {
    let data = Folder::new("mod-clip-wrong");
    let why = || all(&data, GAME).remove(0).problem.unwrap();
    fs::create_dir_all(folder(&data)).unwrap();
    fs::write(folder(&data).join("a.clip"), "PK, but not really").unwrap();
    assert!(why().starts_with("it is damaged or not a mod: "), "{}", why());
    clip(&data, "a.clip", &[("plugin.txt", b"api=1"), ("mod.so", &code(""))]);
    assert_eq!(why(), "it has no mod.json");
    clip(&data, "a.clip", &[("../../secret", b"")]);
    assert_eq!(why(), "it is damaged or not a mod: a file in it has a wrong name");
    assert!(!data.join("secret").exists());
    assert_eq!(fs::read_dir(data.join("mod-files")).unwrap().count(), 0);
    // Other files are not ours.
    fs::remove_file(folder(&data).join("a.clip")).unwrap();
    for other in ["notes.txt", "a.clip.part", ".a.clip"] { fs::write(folder(&data).join(other), "").unwrap(); }
    assert_eq!(all(&data, GAME), []);
}

#[test]
fn a_file_with_a_file_patch_needs_a_new_start() {
    let data = Folder::new("mod-clip-patch");
    let content = || { let data = Folder::new("mod-clip-patch-content"); patch(&data, "x", "1.ddbpatch", "version_code=7\nadd 1 base.apk/x\n"); fs::read(folder(&data).join("x/1.ddbpatch")).unwrap() };
    clip(&data, "a.clip", &[("mod.json", br#"{"id": "a", "version": "1"}"#), ("1.ddbpatch", &content())]);
    let update = |applied| { let mut copies = Copies::new(&data, (7, "2026.1.7", ""), &data.join("save"), applied).unwrap(); copies.update(false).unwrap(); copies.shown.contains("Restart the game") };
    assert!(update(Vec::new()));
    assert!(!update(patches(&data, GAME).unwrap().into_iter().map(|patch| patch.0).collect()));
}

#[test]
fn the_page_can_only_open_the_links_of_mods() {
    let data = Folder::new("mod-links");
    mod_(&data, "a", r#"{"contact": {"homepage": "https://example.com", "sources": "git@example.com:a", "discord": "--help"}}"#, &code(""));
    assert!(visit(&data, "b", "homepage").is_err());
    for not_a_link in ["sources", "discord", "email", "https://example.com", ""] { assert!(visit(&data, "a", not_a_link).is_err(), "{not_a_link}"); }
}
