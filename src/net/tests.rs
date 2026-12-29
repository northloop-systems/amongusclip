use super::*;
use crate::tests::Folder;
use std::{io::{BufRead, BufReader}, net::TcpListener, thread::JoinHandle};

/// A server on this computer that gives one answer per request, and returns
/// the requests.
fn server(answers: Vec<String>) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/dir/game.xapk?x=1", listener.local_addr().unwrap());
    let done = std::thread::spawn(move || answers.into_iter().map(|answer| {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let request: Vec<String> = BufReader::new(&stream).lines().map(|l| l.unwrap()).take_while(|l| !l.is_empty()).collect();
        stream.write_all(answer.as_bytes()).unwrap();
        request.join("\n")
    }).collect());
    (url, done)
}
fn answer(status: &str, headers: &str, body: &str) -> String { format!("HTTP/1.1 {status}\r\nConnection: close\r\n{headers}\r\n{body}") }
fn whole(body: &str) -> String { answer("200 OK", &format!("Content-Length: {}\r\n", body.len()), body) }

#[test]
fn only_encrypted_addresses_are_used() {
    for good in ["https://example.com/a", "http://127.0.0.1:80/a"] { assert!(check(good).is_ok()); }
    for bad in ["http://example.com/a", "http://127.0.0.1.example.com/", "file:///etc/passwd", ""] { assert!(check(bad).is_err(), "{bad}"); assert!(small(bad).is_err()); }
}

#[test]
fn small_files_stay_small() {
    let (url, server) = server(vec![whole("hello"), whole(&"a".repeat(100_000)), answer("500 No", "Content-Length: 0\r\n", "")]);
    assert_eq!(small(&url).unwrap(), "hello");
    assert_eq!(small(&url).unwrap().len(), 1 << 16);
    assert!(small(&url).is_err());
    assert!(server.join().unwrap()[0].contains("User-Agent: amongusclip"));
}

#[test]
fn a_download_has_a_name() {
    let named = |header: &str| answer("200 OK", header, "");
    let (url, server) = server(vec![named("Content-Disposition: attachment; filename=\"Among+Us_1.2.xapk\"; size=3\r\n"), named("")]);
    assert_eq!(file_name(&url).unwrap(), "Among+Us_1.2.xapk");
    assert_eq!(file_name(&url).unwrap(), "game.xapk");
    assert!(server.join().unwrap().iter().all(|r| r.starts_with("HEAD ")));
}

#[test]
fn an_interrupted_download_continues() {
    let folder = Folder::new("resume");
    let path = folder.join("file");
    let cut = answer("200 OK", "Content-Length: 10\r\n", "01234");
    let rest = answer("206 Partial Content", "Content-Length: 5\r\n", "56789");
    let (url, server) = server(vec![cut, rest]);
    download(&url, &path, 10, &mut Progress::new()).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "0123456789");
    let requests = server.join().unwrap();
    assert!(!requests[0].contains("Range:") && requests[1].contains("Range: bytes=5-"));
}

#[test]
fn a_server_that_cannot_continue_starts_again() {
    let folder = Folder::new("restart");
    let path = folder.join("file");
    fs::write(&path, "old and long").unwrap();
    let (url, server) = server(vec![whole("new")]);
    download(&url, &path, 100, &mut Progress::new()).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "new");
    server.join().unwrap();
}

#[test]
fn a_whole_file_is_not_fetched_again() {
    let folder = Folder::new("whole");
    let path = folder.join("file");
    fs::write(&path, "12345").unwrap();
    let nothing = |size: u32| answer("416 Range Not Satisfiable", &format!("Content-Range: bytes */{size}\r\nContent-Length: 0\r\n"), "");
    let (url, server) = server(vec![nothing(5), nothing(4)]);
    let mut progress = Progress::new();
    attempt(&url, &path, 5, 100, &mut progress).unwrap();
    assert!(path.exists());
    // The server has another file now, so the old part is of no use.
    assert!(attempt(&url, &path, 5, 100, &mut progress).is_err());
    assert!(!path.exists());
    server.join().unwrap();
}

#[test]
fn too_large_or_unmeasured_files_are_refused() {
    let folder = Folder::new("large");
    let path = folder.join("file");
    let (url, server) = server(vec![whole("12345"), answer("200 OK", "", "12345"), answer("206 Partial Content", "Content-Length: 5\r\n", "12345")]);
    let mut progress = Progress::new();
    assert!(attempt(&url, &path, 0, 4, &mut progress).unwrap_err().to_string().contains("too large"));
    assert!(attempt(&url, &path, 0, 100, &mut progress).unwrap_err().to_string().contains("how large"));
    assert!(attempt(&url, &path, 1, 5, &mut progress).unwrap_err().to_string().contains("too large"));
    assert!(!path.exists());
    server.join().unwrap();
}

#[test]
fn only_release_files_are_asked_from_the_github_program() {
    for url in ["https://example.com/a/b/releases/latest/download/c", "https://github.com/a/b", "https://github.com/a/b/releases/tag/c"] { assert!(private(url, "-".as_ref()).is_none()); }
}
