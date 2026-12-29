use super::*;
use ed25519_dalek::{Signer, SigningKey};

#[test]
fn only_signed_feeds_count() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let public = hex(key.verifying_key().as_bytes());
    let feed = r#"{"version":"1.2.3","url":"https://x/y","sha256":"00"}"#;
    let signature = hex(&key.sign(feed.as_bytes()).to_bytes());
    assert_eq!(release(feed, &signature, &public).unwrap().version, "1.2.3");
    assert!(release(&feed.replace("1.2.3", "1.2.4"), &signature, &public).is_err());
    assert!(release(feed, &signature, &hex(SigningKey::from_bytes(&[8; 32]).verifying_key().as_bytes())).is_err());
}

#[test]
fn versions_compare_by_number() {
    assert!(version("2026.12.1") > version("2026.9.30"));
    assert!(version("0.10.0") > version("0.9.9"));
    assert_eq!(version("1.x"), None);
}

#[test]
fn incomplete_feeds_are_refused() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let public = hex(key.verifying_key().as_bytes());
    let read = |feed: &str| release(feed, &hex(&key.sign(feed.as_bytes()).to_bytes()), &public);
    assert_eq!(read(r#"{"version":"1.0","url":"u","sha256":"AB","interface":2}"#).map(|r| (r.sha256, r.interface)).unwrap(), ("ab".into(), 2));
    for bad in ["", "[]", r#"{"url":"u","sha256":""}"#, r#"{"version":"1.0","sha256":""}"#, r#"{"version":"1.0","url":"u"}"#, r#"{"version":"new","url":"u","sha256":""}"#] { assert!(read(bad).is_err(), "{bad}"); }
}

#[test]
fn keys_and_signatures_must_be_whole() {
    assert_eq!(bytes::<2>(" 0aFF\n"), Some([10, 255]));
    for bad in ["", "0a", "0aff00", "0axx", "é0a"] { assert_eq!(bytes::<2>(bad), None, "{bad}"); }
    assert!(bytes::<32>(KEY).is_some_and(|key| VerifyingKey::from_bytes(&key).is_ok()));
}

#[test]
fn only_a_newer_program_takes_over() {
    let folder = crate::tests::Folder::new("programs");
    assert!(downloaded(&folder.join("missing")).is_none());
    for name in [MINE, "0.0.1", "new.part"] { fs::write(folder.join(name), "").unwrap(); }
    assert!(downloaded(&folder).is_none());
    for name in ["999.9.0", "999.10.0"] { fs::write(folder.join(name), "").unwrap(); }
    assert_eq!(downloaded(&folder).unwrap().1, folder.join("999.10.0"));
}
