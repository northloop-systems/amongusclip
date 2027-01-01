use super::*;

#[test]
fn only_the_real_game_is_accepted() {
    let good = format!("package={PACKAGE}\nversion_code=7794\nversion=2026.12.1\nsigner={SIGNER}\nsplit=split_UnityDataAssetPack.apk\nsplit=split_config.arm64_v8a.apk\n");
    assert_eq!(identify(&good).unwrap(), (7794, "2026.12.1".into()));
    for (from, to) in [(PACKAGE, "com.example"), (SIGNER, "00"), ("split=split_config.arm64_v8a.apk\n", "")] { assert!(identify(&good.replace(from, to)).is_err()); }
}

#[test]
fn the_patch_is_a_library_for_the_game() {
    assert_eq!(PATCH[..4], *b"\x7fELF");
    assert_eq!(PATCH[18], 183); // AArch64
}

#[test]
fn a_new_save_gets_the_usual_interface_size_once() {
    let data = std::env::temp_dir().join(format!("amongusclip-size-{}", std::process::id()));
    let (usual, other) = (data.join("save"), data.join("other"));
    for dir in [&usual, &other] { fs::create_dir_all(dir).unwrap(); }
    let none = Path::new("");
    let session = |practice| Session { data: &data, runtime: none, game: none, dir: &other, title: "", account: none, log: none, practice, voice: None, size: "" };
    // Nobody chose a size yet.
    let size = session(false).save().unwrap().join(INTERFACE);
    assert!(!size.exists());
    fs::write(usual.join(INTERFACE), [70]).unwrap();
    session(false).save().unwrap();
    assert_eq!(fs::read(&size).unwrap(), [70]);
    // What was chosen there stays, and practice has a save of its own.
    fs::write(&size, [90]).unwrap();
    assert_eq!(fs::read(session(false).save().unwrap().join(INTERFACE)).unwrap(), [90]);
    assert_eq!(fs::read(session(true).save().unwrap().join(INTERFACE)).unwrap(), [70]);
    fs::remove_dir_all(&data).unwrap();
}
