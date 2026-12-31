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
