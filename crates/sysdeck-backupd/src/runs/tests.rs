//! How much of what the driver answers is read: the longest line of the protocol, and no more.

use sysdeck_backup_wire::{CycleAsk, MAX_LINE};
use sysdeck_testutil::TempDir;
use tokio::{io::AsyncWriteExt, net::UnixListener};

use super::{Unreachable, first_line};

/// What is read of an answer of `length` bytes and a line break.
async fn answered(length: usize) -> Result<String, Unreachable> {
    let dir = TempDir::new("backupd-line");
    let socket = dir.path().join("cycle.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let driver = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut answer = vec![b'a'; length];
        answer.push(b'\n');
        let _ = stream.write_all(&answer).await;
    });
    let line = first_line(socket, CycleAsk::Sweep).await;
    driver.abort();
    line
}

#[tokio::test]
async fn a_line_as_long_as_the_protocol_has_is_read_whole_and_a_longer_one_is_not_a_line() {
    let longest = answered(MAX_LINE).await;
    assert_eq!(longest.map(|line| line.len()), Ok(MAX_LINE));
    assert_eq!(answered(MAX_LINE + 2).await, Err(Unreachable));
}
