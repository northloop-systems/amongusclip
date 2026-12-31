use super::*;

#[test]
fn file_patches_are_only_for_their_version() {
    let all: [FilePatch; 3] = [(1, "a", b"x"), (1, "b", b"y"), (2, "a", b"x")];
    assert_eq!(own(&all, 1), [("a".into(), b"x".to_vec()), ("b".into(), b"y".to_vec())]);
    assert!(own(&all, 3).is_empty());
}

#[test]
fn copies_with_other_patches_have_other_names() {
    let id = |all: &[&'static [u8]]| identity(all.iter().copied());
    let ids = [id(&[]), id(&[b"x"]), id(&[b"y"]), id(&[b"x", b"y"]), id(&[b"y", b"x"]), id(&[b"xy"])];
    for (i, one) in ids.iter().enumerate() { assert!(!ids[..i].contains(one)); }
    assert_eq!((ids[0].as_str(), ids[1].len()), ("", 17));
}

#[test]
fn reads_versions_from_file_names() {
    assert_eq!(offered("Among+Us_2026.12.1_APKPure.xapk"), Some("2026.12.1"));
    assert_eq!(offered("com.innersloth.spacemafia_2026.12.1-7794_1arch.apkm"), Some("2026.12.1"));
    assert_eq!(offered("game.xapk"), None);
}

fn add(data: &Path, code: u64, prepared: &[&str]) -> PathBuf {
    let dir = data.join("games").join(code.to_string());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("name"), format!("1.{code}")).unwrap();
    for name in prepared { fs::create_dir(dir.join(name)).unwrap(); }
    dir
}

#[test]
fn installed_games_are_listed_newest_first() {
    let data = crate::tests::Folder::new("games");
    for code in [9, 10] { add(&data, code, &[]); }
    fs::create_dir(data.join("games/new.part")).unwrap();
    fs::create_dir(data.join("games/11")).unwrap(); // Has no name, so it is not complete.
    assert_eq!(installed(&data).into_iter().map(|g| (g.code, g.name)).collect::<Vec<_>>(), [(10, "1.10".into()), (9, "1.9".into())]);
}

#[test]
fn a_working_game_replaces_the_older_ones() {
    let data = crate::tests::Folder::new("tidy");
    let old = add(&data, 1, &["new"]);
    let playing = add(&data, 2, &["older", "new", "bad"]);
    let newer = add(&data, 3, &[]);
    fs::write(playing.join("bad/rejected"), "").unwrap();
    for name in ["older", "new"] { fs::create_dir_all(data.join("runtime").join(name)).unwrap(); }
    let ready = Ready { code: 2, name: "1.2".into(), apks: playing.clone(), prepared: playing.join("new"), applied: Vec::new() };
    assert!(!ready.proven());
    ready.played().unwrap();
    tidy(&data, &ready, &data.join("runtime/new")).unwrap();
    assert!(ready.proven() && !old.exists() && newer.exists());
    assert!(!playing.join("older").exists() && playing.join("bad").exists() && playing.join("name").exists());
    assert!(data.join("runtime/new").exists() && !data.join("runtime/older").exists());
}
