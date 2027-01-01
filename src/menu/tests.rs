use super::*;

#[test]
fn paths_are_quoted() {
    assert_eq!(quote(Path::new("/home/a b/x")), "\"/home/a b/x\"");
    assert_eq!(quote(Path::new("/50%/$x")), "\"/50%%/\\\\$x\"");
    assert!(entry(Path::new("/x"), Path::new("/i.png"), None).contains("\nExec=\"/x\" --practice\n"));
    let second = entry(Path::new("/x"), Path::new("/i.png"), Some("second"));
    assert!(second.contains("\nName=Among Us (second)\n") && second.contains("\nExec=\"/x\" --profile second --practice\n") && !second.contains("--profiles"));
    assert!(entry(Path::new("/x"), Path::new("/i.png"), None).ends_with("\n[Desktop Action profiles]\nName=Choose a profile\nExec=\"/x\" --profiles\n"));
}

#[test]
fn every_change_shows_in_the_command() {
    let (program, icon) = (Path::new("/x"), Path::new("/i.png"));
    let text = entry(program, icon, None);
    let command = text.lines().find(|line| line.starts_with("Exec=")).unwrap();
    assert_eq!(command, format!("Exec=\"/x\" --entry {}", mark(&text).unwrap()));
    assert_eq!(text.matches(MARK).count(), 1);
    assert_eq!(text, entry(program, icon, None));
    // Not only what GNOME compares itself.
    let others = [entry(program, icon, Some("second")), entry(program, icon, Some("third")), entry(program, Path::new("/j.png"), None), entry(Path::new("/y"), icon, None)];
    for (i, other) in others.iter().enumerate() {
        assert_ne!(mark(other), mark(&text));
        assert!(others[..i].iter().all(|before| mark(before) != mark(other)));
    }
    assert_eq!(mark("[Desktop Entry]\nExec=\"/x\"\n"), None);
}

#[test]
fn only_own_entries_are_found() {
    let folder = env::temp_dir().join(format!("amongusclip-entries-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    for name in ["amongusclip.desktop", "amongusclip-a.b.desktop", "amongusclip-.desktop", "amongusclip-a b.desktop", "amongusclipper.desktop", "other.desktop", ".amongusclip.desktop.7"] { fs::write(folder.join(name), "").unwrap(); }
    let mut found = entries(&folder);
    found.sort();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(found, [None, Some("a.b".into())]);
    assert!(entries(&folder).is_empty());
}
