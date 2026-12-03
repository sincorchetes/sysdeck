use std::{io::Write, net::TcpListener, thread};

use super::*;

const KEY: &[u8] = include_bytes!("../../../sysdeck-core/src/repository/testdata/one.asc");

/// Answers one request with `head` and `body`.
fn server(head: &'static str, body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/key", listener.local_addr().unwrap());
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 1024]);
        let head = format!(
            "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
    });
    address
}

#[test]
fn a_key_is_read_from_a_file_and_only_from_a_regular_one() {
    let path = std::env::temp_dir().join(format!("sysdeck-key-{}", std::process::id()));
    fs::write(&path, KEY).unwrap();
    let found = key(path.to_str().unwrap()).unwrap();
    fs::remove_file(&path).unwrap();
    assert!(found.fingerprint().starts_with("4B50"));
    assert!(key("/dev/zero").is_err());
    assert!(key("/nonexistent/key").is_err());
    assert!(key("relative.asc").is_err());
    assert!(key("http://example.invalid/key").is_err(), "https only");
}

#[test]
fn a_download_is_cut_at_the_size_of_a_key_and_redirects_are_not_followed() {
    let got = download(&server("200 OK", KEY.to_vec()), false).unwrap();
    assert_eq!(got, KEY);
    let big = download(&server("200 OK", vec![b'a'; MAX_KEY * 2]), false).unwrap();
    assert_eq!(big.len(), MAX_KEY + 1);
    assert!(download(&server("302 Found", vec![]), false).is_err());
    assert!(download(&server("404 Not Found", vec![]), false).is_err());
    assert!(download("http://127.0.0.1:1/key", true).is_err());
}
