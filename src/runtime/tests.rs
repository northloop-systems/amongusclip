use super::*;
use crate::tests::Folder;

fn add(data: &Path, name: &str, version: &str) -> PathBuf {
    let dir = data.join("runtime").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("version"), version).unwrap();
    dir
}
fn versions(data: &Path) -> Vec<String> { installed(data).into_iter().map(|r| r.version).collect() }

#[test]
fn the_newest_working_version_is_used() {
    let data = Folder::new("runtimes");
    assert!(versions(&data).is_empty());
    add(&data, "a", "0.9.0");
    let newest = add(&data, "b", "0.10.0");
    add(&data, "new.part", "9.0.0");
    fs::create_dir(data.join("runtime/empty")).unwrap();
    assert_eq!(versions(&data), ["0.10.0", "0.9.0"]);
    assert_eq!(ensure(&data, false, &mut Progress::new()).unwrap().dir, newest);
    reject(&newest).unwrap();
    assert_eq!(versions(&data), ["0.9.0"]);
}

#[test]
fn a_rejected_version_gets_another_chance_the_next_day() {
    let data = Folder::new("rejected");
    let dir = add(&data, "a", "1.0.0");
    reject(&dir).unwrap();
    let yesterday = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 3600);
    fs::File::options().write(true).open(dir.join("rejected")).unwrap().set_modified(yesterday).unwrap();
    assert_eq!(versions(&data), ["1.0.0"]);
}
