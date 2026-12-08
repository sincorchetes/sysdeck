use std::{fs, os::unix::fs::symlink, time::Duration};

use tokio::{io::AsyncWriteExt, net::UnixListener};

use super::{
    logs::{decode_logs, sanitize_log_line},
    *,
};

#[test]
fn socket_validator_rejects_regular_files_symlinks_and_bad_targets() {
    let dir = std::env::temp_dir().join(format!("sysdeck-cnt-http-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let reg = dir.join("fake.sock");
    fs::write(&reg, b"not a socket").unwrap();
    assert!(verify_unix_socket(&reg).is_err());

    let link = dir.join("link.sock");
    symlink(&reg, &link).unwrap();
    assert!(verify_unix_socket(&link).is_err());

    assert!(valid_request_target("/v1.41/containers/json?all=1"));
    assert!(!valid_request_target("/v1.41/../etc/passwd"));
    assert!(!valid_request_target("/v1.41/info\r\nX-Injected: 1"));

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn chunked_http_over_unix_socket_and_size_bounds_work() {
    let dir = std::env::temp_dir().join(format!("sysdeck-cnt-sock-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("podman.sock");
    let listener = UnixListener::bind(&sock).unwrap();

    let srv = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut buf = [0_u8; 256];
        let _ = s.read(&mut buf).await.unwrap();
        s.write_all(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n7\r\n{\"ok\":1\r\n1\r\n}\r\n0\r\n\r\n",
        )
        .await
        .unwrap();
    });

    let (code, body) = request(&sock, "GET", "/info", 1024, Duration::from_secs(2))
        .await
        .unwrap();
    assert_eq!(code, 200);
    assert_eq!(body, b"{\"ok\":1}");
    srv.await.unwrap();

    // Oversized Content-Length is rejected immediately.
    let big = b"HTTP/1.1 200 OK\r\nContent-Length: 99999\r\n\r\n{}";
    assert!(parse_http_response(big, 1024).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multiplexed_frames_and_ansi_osc_escape_sequences_are_sanitized() {
    let payload1 = b"\x1b[32mREADY\x1b[0m\n";
    let payload2 = b"\x1b]52;c;SGVsbG8=\x07ERR\x1b]0;pwned\x1b\\\n";
    let mut framed = Vec::new();
    for (kind, p) in [(1_u8, &payload1[..]), (2_u8, &payload2[..])] {
        framed.extend_from_slice(&[kind, 0, 0, 0]);
        framed.extend_from_slice(&(p.len() as u32).to_be_bytes());
        framed.extend_from_slice(p);
    }
    assert_eq!(decode_logs(&framed), ["READY", "ERR"]);
    assert_eq!(sanitize_log_line("a\tb\x07"), "a b?");
}
