use super::*;

#[test]
fn only_plain_names_are_taken() {
    for good in ["second", "2", "My-alt_1.x"] { assert!(plain(good), "{good}"); }
    for bad in ["", ".", "..", "-x", "a/b", "a b", "é", "a\n", &"x".repeat(41)] { assert!(!plain(bad), "{bad}"); }
}

#[test]
fn a_profile_runs_once_but_not_alone() {
    let data = crate::tests::Folder::new("profiles");
    let usual = Profile::open(&data, None).unwrap();
    let second = Profile::open(&data, Some("second")).unwrap();
    assert_eq!((usual.dir.as_path(), second.dir.as_path()), (&*data, data.join("profiles/second").as_path()));
    assert_eq!((usual.title().as_str(), second.title().as_str()), ("Among Us", "Among Us (second)"));
    assert!(Profile::open(&data, None).err().unwrap().to_string().contains("or use --profile NAME"));
    assert_eq!(Profile::open(&data, Some("second")).err().unwrap().to_string(), "The profile second is already running.");
    drop(second);
    Profile::open(&data, Some("second")).unwrap();
}

#[test]
fn files_only_change_when_nobody_plays() {
    let data = crate::tests::Folder::new("shared");
    let (first, alone) = Shared::open(&data, || panic!("nobody to wait for")).unwrap();
    assert!(alone);
    first.play().unwrap();
    let (second, alone) = Shared::open(&data, || panic!("the first one plays")).unwrap();
    assert!(!alone && !first.alone());
    second.play().unwrap();
    assert!(!second.alone());
    drop(first);
    assert!(second.alone());
}

#[test]
fn a_second_copy_waits_until_the_first_is_ready() {
    let data = crate::tests::Folder::new("turn");
    let (first, _) = Shared::open(&data, || ()).unwrap();
    let (say, waits) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let second = scope.spawn(|| Shared::open(&data, move || say.send(()).unwrap()).unwrap().1);
        waits.recv().unwrap();
        first.play().unwrap();
        assert!(!second.join().unwrap());
    });
}

#[test]
fn an_older_version_is_left_alone() {
    let data = crate::tests::Folder::new("before");
    let old = fs::File::create(data.join("lock")).unwrap();
    old.lock().unwrap();
    assert_eq!(Shared::open(&data, || ()).err().unwrap().to_string(), RUNNING);
}

#[test]
fn the_profile_to_use_always_is_remembered() {
    let data = crate::tests::Folder::new("always");
    assert_eq!((all(&data), usual(&data)), (vec![("main".into(), false)], None));
    always(&data, Some("second")).unwrap(); // This makes it, too.
    let _playing = Profile::open(&data, Some("a")).unwrap();
    fs::create_dir(data.join("profiles/b c")).unwrap();
    assert_eq!(all(&data), [("main".into(), false), ("a".into(), true), ("second".into(), false)]);
    assert_eq!(usual(&data).as_deref(), Some("second"));
    fs::remove_dir(data.join("profiles/second")).unwrap();
    assert_eq!(usual(&data), None);
    always(&data, Some(MAIN)).unwrap();
    assert_eq!(usual(&data).as_deref(), Some(MAIN));
    always(&data, None).unwrap();
    always(&data, None).unwrap();
    assert_eq!(usual(&data), None);
}
