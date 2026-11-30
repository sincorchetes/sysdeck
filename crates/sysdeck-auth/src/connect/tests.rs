use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicU32, Ordering},
};

use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixListener,
};

use super::*;
use crate::line::Event;

/// A fresh directory for one test.
fn tempdir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-auth-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn only_one_non_empty_line_is_accepted() {
    assert!(single_line("alice").is_ok());
    for bad in ["", "al\nice", "al\rice", "al\0ice"] {
        let error = single_line(bad).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{bad:?}");
    }
}

#[tokio::test]
async fn bad_input_is_refused_before_anything_is_connected() {
    let helper = SystemHelper::new(tempdir().join("none"), vec![]);
    let error = helper.open("alice\nroot", "cookie").await.err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    let error = helper.open("alice", "").await.err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[tokio::test]
async fn through_the_socket_the_user_and_the_cookie_go_first_one_per_line() {
    let socket = tempdir().join("helper.socket");
    let listener = UnixListener::bind(&socket).unwrap();
    let served = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let user = lines.next_line().await.unwrap().unwrap();
        let cookie = lines.next_line().await.unwrap().unwrap();
        write
            .write_all(format!("PAM_TEXT_INFO {user}/{cookie}\nSUCCESS\n").as_bytes())
            .await
            .unwrap();
    });

    let mut session = SystemHelper::new(&socket, vec![])
        .open("alice", "c00k1e")
        .await
        .unwrap();

    assert_eq!(
        session.next_event().await.unwrap(),
        Event::Info("alice/c00k1e".into())
    );
    assert_eq!(session.next_event().await.unwrap(), Event::Done(true));
    served.await.unwrap();
}

#[tokio::test]
async fn without_the_socket_the_helper_program_is_spawned() {
    let dir = tempdir();
    let program = dir.join("polkit-agent-helper-1");
    fs::write(
        &program,
        "#!/bin/sh\nread cookie\necho \"PAM_TEXT_INFO user=$1 cookie=$cookie\"\necho SUCCESS\n",
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let helper = SystemHelper::new(
        dir.join("missing.socket"),
        vec![dir.join("absent"), program],
    );

    let mut session = helper.open("alice", "c00k1e").await.unwrap();

    assert_eq!(
        session.next_event().await.unwrap(),
        Event::Info("user=alice cookie=c00k1e".into())
    );
    assert_eq!(session.next_event().await.unwrap(), Event::Done(true));
}

#[tokio::test]
async fn a_socket_nobody_listens_on_falls_back_to_the_program() {
    let dir = tempdir();
    let socket = dir.join("stale.socket");
    drop(UnixListener::bind(&socket).unwrap()); // the file stays, the listener is gone
    let program = dir.join("helper");
    fs::write(&program, "#!/bin/sh\nread cookie\necho FAILURE\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

    let mut session = SystemHelper::new(socket, vec![program])
        .open("alice", "c00k1e")
        .await
        .unwrap();

    assert_eq!(session.next_event().await.unwrap(), Event::Done(false));
}

#[tokio::test]
async fn with_neither_a_socket_nor_a_program_the_error_names_both() {
    let helper = SystemHelper::new(tempdir().join("none"), vec![PathBuf::from("/nonexistent")]);
    let message = helper
        .open("alice", "c00k1e")
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        message.contains("socket") && message.contains("program"),
        "{message}"
    );
}

#[test]
fn the_default_helper_looks_where_the_system_puts_it() {
    let helper = SystemHelper::default();
    assert_eq!(helper.socket, Path::new(HELPER_SOCKET));
    assert!(
        helper
            .programs
            .contains(&PathBuf::from("/run/wrappers/bin/polkit-agent-helper-1"))
    );
    assert_eq!(helper.programs.len(), HELPER_PROGRAMS.len());
}
