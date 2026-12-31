use super::*;

#[test]
fn answers_are_read() {
    assert_eq!(answer("second\nalways"), Some(("second", "always")));
    assert_eq!(answer("main\n"), Some(("main", "")));
    for nothing in ["", "second", "../x\nalways", "\n"] { assert_eq!(answer(nothing), None, "{nothing}"); }
}

#[test]
fn typed_names_become_plain() {
    assert_eq!(typed("  my alt ").as_deref(), Some("my-alt"));
    for bad in ["", "  ", "a/b", ".."] { assert_eq!(typed(bad), None, "{bad}"); }
}

#[test]
fn profiles_are_described() {
    assert_eq!(label("main", false, true, true), "main  (signed in, always used)");
    assert_eq!(label("second", true, true, false), "second  (playing now)");
    assert_eq!(label("third", false, false, false), "third  (no account yet)");
}
