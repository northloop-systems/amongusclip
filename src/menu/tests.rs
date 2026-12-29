use super::*;

#[test]
fn paths_are_quoted() {
    assert_eq!(quote(Path::new("/home/a b/x")), "\"/home/a b/x\"");
    assert_eq!(quote(Path::new("/50%/$x")), "\"/50%%/\\\\$x\"");
    assert!(entry(Path::new("/x"), Path::new("/i.png")).contains("\nExec=\"/x\" --practice\n"));
}
