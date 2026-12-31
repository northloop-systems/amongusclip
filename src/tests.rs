use super::*;

/// A folder of its own for one test, gone when the test ends.
pub struct Folder(PathBuf);
impl Folder {
    pub fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("amongusclip-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl std::ops::Deref for Folder { type Target = Path; fn deref(&self) -> &Path { &self.0 } }
impl Drop for Folder { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

fn options(args: &[&str]) -> Result<Options> { parse(args.iter().map(|a| a.to_string())) }

#[test]
fn without_options_it_plays_online() {
    let o = options(&[]).unwrap();
    assert!(o.look && o.plugins && !o.practice && !o.voice && !o.login && !o.logout && !o.install && !o.uninstall);
    assert_eq!((o.size.as_str(), o.file, o.source, o.profile), ("1280x720", None, None, None));
}

#[test]
fn every_option_is_understood() {
    let o = options(&["--practice", "--profile", "second", "--profiles", "--voice", "--size", "1920x1080", "--file", "/a b.xapk", "--source", "https://x/y", "--no-update", "--no-plugins", "--login", "--logout", "--install", "--uninstall"]).unwrap();
    assert!(!o.look && !o.plugins && o.practice && o.voice && o.login && o.logout && o.install && o.uninstall);
    assert_eq!((o.size.as_str(), o.file, o.source), ("1920x1080", Some("/a b.xapk".into()), Some("https://x/y".into())));
    assert!(o.choose);
    assert_eq!(o.profile.as_deref(), Some("second"));
}

#[test]
fn wrong_options_are_explained() {
    for option in ["--profile", "--size", "--file", "--source", "--plugin-on", "--plugin-off"] { assert_eq!(options(&[option]).err().unwrap().to_string(), format!("{option} needs a value")); }
    assert!(options(&["--profile", "../x"]).err().unwrap().to_string().starts_with("--profile needs a name"));
    assert!(options(&["--fly"]).err().unwrap().to_string().starts_with("Unknown option --fly\nUsage:"));
}

#[test]
fn only_sensible_window_sizes_are_taken() {
    for good in ["320x240", "4096x4096"] { assert_eq!(size(good.into()).as_deref(), Some(good)); }
    for bad in ["", "1280", "x", "319x240", "320x239", "4097x720", "1280x4097", "-1280x720", "1280x720x1", "ax720"] { assert_eq!(size(bad.into()), None, "{bad}"); }
    assert!(options(&["--size", "big"]).is_err());
}

#[test]
fn bytes_are_written_in_hex() { assert_eq!(hex(&[0, 10, 255]), "000aff"); }

#[test]
fn private_folders_are_only_for_this_user() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("private");
    let path = folder.join("a/b");
    private_dir(&path).unwrap();
    private_dir(&path).unwrap();
    assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn the_profile_is_the_one_asked_for_or_the_usual_one() {
    let data = Folder::new("who");
    let who = |args: &[&str]| who(&data, &options(args).unwrap()).unwrap().unwrap();
    assert_eq!((who(&[]).as_str(), who(&["--profile", "x"]).as_str()), ("main", "x"));
    profile::always(&data, Some("second")).unwrap();
    for args in [&[][..], &["--practice"], &["--logout"], &["--login"], &["--voice"]] { assert_eq!(who(args), "second", "{args:?}"); }
    // These are about everything, not about the usual profile.
    for args in [["--install"], ["--uninstall"]] { assert_eq!(who(&args), "main"); }
    assert_eq!(who(&["--profile", "main"]), "main");
}
