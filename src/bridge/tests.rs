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
