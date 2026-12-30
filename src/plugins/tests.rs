use super::*;
use crate::tests::Folder;

const GAME: Version = Some((7, "2026.1.7"));

/// The start of an ARM64 library, and something to tell it from others.
fn code(what: &str) -> Vec<u8> {
    let mut code = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\xb7\0".to_vec();
    code.extend(what.bytes());
    code
}
fn plugin(data: &Path, id: &str, about: &str, code: &[u8]) {
    let dir = folder(data).join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.txt"), about).unwrap();
    fs::write(dir.join("plugin.so"), code).unwrap();
}
fn problem(data: &Path, id: &str) -> Option<String> { all(data, GAME).into_iter().find(|p| p.id == id).unwrap().problem }

#[test]
fn a_plugin_says_what_it_is() {
    let data = Folder::new("plugin-about");
    assert_eq!(all(&data, None), []);
    plugin(&data, "zoo", "api=1", &code(""));
    plugin(&data, "hello", "name = Hello \u{1b}[1m there\nversion=2\nauthor=Me\napi=1\ncolour=red\n", &code(""));
    let [hello, zoo] = &all(&data, None)[..] else { panic!() };
    assert_eq!((hello.name.as_str(), hello.version.as_str(), hello.author.as_str(), hello.on, &hello.problem), ("Hello [1m there", "2", "Me", true, &None));
    assert_eq!((zoo.name.as_str(), zoo.version.as_str()), ("zoo", ""));
    print(&data, None).unwrap();
}

#[test]
fn what_does_not_fit_is_explained() {
    let data = Folder::new("plugin-wrong");
    for (id, about, code, why) in [
        ("old", "api=0", code(""), "version 0 of the plugin interface"),
        ("none", "name=x", code(""), "version ? of the plugin interface"),
        ("game", "api=1\ngame=2026.1.5, 2026.1.6", code(""), "for Among Us 2026.1.5, 2026.1.6, and this is 2026.1.7"),
        ("text", "api=1", b"#!/bin/sh".to_vec(), "cannot be read"),
        ("other", "api=1", b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0".to_vec(), "not a library for ARM64"),
        ("a b", "api=1", code(""), "its folder"),
    ] {
        plugin(&data, id, about, &code);
        assert!(problem(&data, id).unwrap().contains(why), "{id}");
    }
    plugin(&data, "good", "api=1\ngame=2026.1.6, 2026.1.7", &code(""));
    assert_eq!(problem(&data, "good"), None);
    fs::remove_file(folder(&data).join("good/plugin.txt")).unwrap();
    assert!(problem(&data, "good").unwrap().contains("no plugin.txt"));
}

#[test]
fn plugins_are_turned_off_and_on() {
    let data = Folder::new("plugin-off");
    plugin(&data, "a", "api=1", &code(""));
    for on in [false, false, true, true] { turn(&data, "a", on).unwrap(); assert_eq!(all(&data, None)[0].on, on); }
    for wrong in ["b", "..", "a/../a", ""] { assert!(turn(&data, wrong, true).is_err(), "{wrong}"); }
}

#[test]
fn the_game_gets_a_list_that_follows_the_folder() {
    let data = Folder::new("plugin-list");
    let save = data.join("save");
    fs::create_dir_all(save.join(".plugins")).unwrap();
    fs::write(save.join(".plugins/said"), "old").unwrap();
    plugin(&data, "a", "api=1\nname=First", &code("1"));
    plugin(&data, "b", "api=2", &code(""));
    let mut copies = Copies::new(&data, (7, "2026.1.7"), &save, Vec::new()).unwrap();
    assert!(!save.join(".plugins/said").exists());
    let list = || fs::read_to_string(save.join(".plugins/list")).unwrap();
    assert_eq!(copies.update(false).unwrap(), 1);
    let first = list();
    let (file, rest) = first.split_once('\t').unwrap();
    assert_eq!(fs::read(save.join(".plugins").join(file)).unwrap(), code("1"));
    assert!(rest.starts_with("First\n!plugin b is not used: it is for version 2"), "{rest}");

    // A file that changes is only taken when it stays the same for a while.
    plugin(&data, "a", "api=1\nname=First", &code("new"));
    copies.update(true).unwrap();
    assert_eq!(list(), first);
    copies.update(true).unwrap();
    let second = list();
    assert_ne!(second, first);
    assert_eq!(fs::read(save.join(".plugins").join(second.split_once('\t').unwrap().0)).unwrap(), code("new"));

    for id in ["a", "b"] { turn(&data, id, false).unwrap(); }
    assert_eq!(copies.update(true).unwrap(), 0);
    assert_eq!(list(), "");
}

#[test]
fn there_is_a_limit() {
    let data = Folder::new("plugin-many");
    for i in 0..=MOST { plugin(&data, &format!("p{i:02}"), "api=1", &code("")); }
    let mut copies = Copies::new(&data, (7, ""), &data.join("save"), Vec::new()).unwrap();
    assert_eq!(copies.update(false).unwrap(), MOST);
    assert!(copies.list.ends_with("!plugin p32 is not used: there can be only 32\n"));
}

#[test]
fn what_plugins_say_is_shown_line_by_line() {
    let data = Folder::new("plugin-said");
    let (file, mut at) = (data.join("said"), 0);
    assert_eq!(said(&file, &mut at), None);
    fs::write(&file, "one\n\x1b[2Jtwo\nthr").unwrap();
    assert_eq!(said(&file, &mut at).unwrap(), "one\n?[2Jtwo\n");
    assert_eq!(said(&file, &mut at), None);
    fs::write(&file, "one\n\x1b[2Jtwo\nthree\n").unwrap();
    assert_eq!(said(&file, &mut at).unwrap(), "three\n");
}

#[test]
fn a_session_knows_whether_there_were_plugins() {
    let data = Folder::new("plugin-session");
    let save = data.join("save");
    assert!(!Session::start(&data, (7, ""), &save, Vec::new()).unwrap().end());
    plugin(&data, "a", "api=1", &code(""));
    assert!(Session::start(&data, (7, ""), &save, Vec::new()).unwrap().end());
    assert!(!save.join(".plugins").exists());
}

/// Adds a file patch with this list to a plugin.
fn patch(data: &Path, id: &str, name: &str, list: &str) {
    let dir = folder(data).join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.txt"), "api=1").unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(dir.join(name)).unwrap());
    zip.start_file("patch", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut zip, list.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_plugin_can_change_files_instead() {
    let data = Folder::new("plugin-files");
    const HEAD: &str = "format=1\npackage=x\nversion_code=7\nversion=2026.1.7\nsigner=0\n";
    patch(&data, "a", "1.ddbpatch", &format!("{HEAD}change 11 22 base.apk/classes.dex\nadd 33 base.apk/assets/a b.png\nremove 44 base.apk/old\n"));
    assert_eq!(changes(&folder(&data).join("a/1.ddbpatch"), Some(7)).unwrap(), [("base.apk/classes.dex".into(), "11".into(), "22".into()), ("base.apk/assets/a b.png".into(), "".into(), "33".into()), ("base.apk/old".into(), "44".into(), "".into())]);
    // Made from the official game too, so only one of them can change that file.
    patch(&data, "b", "1.ddbpatch", &format!("{HEAD}change 11 55 base.apk/classes.dex\n"));
    // Made for the game as the first one leaves it.
    patch(&data, "c", "1.ddbpatch", &format!("{HEAD}change 22 66 base.apk/classes.dex\n"));
    patch(&data, "d", "1.ddbpatch", &HEAD.replace('7', "8"));
    fs::create_dir_all(folder(&data).join("e")).unwrap();
    fs::write(folder(&data).join("e/plugin.txt"), "api=1").unwrap();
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
    let data = Folder::new("plugin-both");
    patch(&data, "a", "1.ddbpatch", "version_code=7\nadd 1 base.apk/x\n");
    fs::write(folder(&data).join("a/plugin.so"), code("")).unwrap();
    let update = |applied| { let mut copies = Copies::new(&data, (7, ""), &data.join("save"), applied).unwrap(); let count = copies.update(false).unwrap(); (count, copies.list) };
    let applied = || patches(&data, GAME).unwrap().into_iter().map(|patch| patch.0).collect::<Vec<_>>();
    assert_eq!(update(Vec::new()), (0, "!plugin a changes the game's files, so it needs a new start of the game\n".into()));
    let (count, list) = update(applied());
    assert!(count == 2 && list.starts_with("a-") && list.ends_with(".so\ta\n"), "{list}");
    let before = applied();
    turn(&data, "a", false).unwrap();
    assert_eq!(update(before), (1, "!what plugin a changed in the game's files stays until the next start\n".into()));
}
