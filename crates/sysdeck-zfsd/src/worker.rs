//! How the service reaches the program that runs ZFS: the socket systemd starts it on.

use std::{future::Future, path::PathBuf, time::Duration};

use sysdeck_core::zfs::{
    Request,
    protocol::{MAX_REPLY, Reply, decode_reply, encode},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    runtime::Handle,
    time::timeout,
};
use zeroize::Zeroizing;

/// Where the sockets of the sub-services are.
const SOCKETS: &str = "/run";
/// Making a pool or destroying a dataset can take a while. The runner is given more than this
/// service waited for until 2026-12-30 (finding A-25 of the audit of 2026-12-29): a service
/// that gave up first wrote down a failure of what was then done. It now waits for longer than
/// the unit of the runner may live (`RuntimeMaxSec`), so the runner has answered or is gone.
const WAIT: Duration = Duration::from_secs(310);
/// What is said when the runner did not answer: what it was running may have been done.
const UNKNOWN: &str =
    "the program that runs ZFS did not answer: it is not known whether it was done";

pub trait Worker {
    fn ask(&self, request: &Request) -> impl Future<Output = Reply> + Send;
}

/// zbus calls the service on its own executor, which has no Tokio reactor or clock, so the
/// socket is used from the runtime the worker was made in.
pub struct SocketWorker {
    dir: PathBuf,
    runtime: Handle,
}

impl SocketWorker {
    /// Must be called inside a Tokio runtime.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            runtime: Handle::current(),
        }
    }

    /// The sockets the units set up.
    pub fn system() -> Self {
        Self::new(SOCKETS)
    }
}

/// The request may hold a passphrase, so what is written is wiped when it is done with.
async fn talk(path: PathBuf, request: Zeroizing<String>) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(&path).await?;
    stream.write_all(request.as_bytes()).await?;
    stream.shutdown().await?;
    let mut reply = Vec::new();
    stream
        .take(MAX_REPLY as u64)
        .read_to_end(&mut reply)
        .await?;
    Ok(String::from_utf8_lossy(&reply).into_owned())
}

impl Worker for SocketWorker {
    async fn ask(&self, request: &Request) -> Reply {
        let path = request.class().socket(&self.dir);
        let talking = talk(path, Zeroizing::new(encode(request)));
        let task = self
            .runtime
            .spawn(async move { timeout(WAIT, talking).await });
        match task.await {
            // A runner that was stopped before it answered closes the socket with nothing said.
            Ok(Ok(Ok(reply))) if reply.is_empty() => Err(UNKNOWN.to_owned()),
            Ok(Ok(Ok(reply))) => decode_reply(&reply),
            Ok(Ok(Err(e))) => Err(format!("could not reach the program that runs ZFS: {e}")),
            Ok(Err(_)) => Err(UNKNOWN.to_owned()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: [&str; 6] = [
        include_str!("../../../packaging/systemd/sysdeck-zfs-run-create@.service.in"),
        include_str!("../../../packaging/systemd/sysdeck-zfs-run-dataset@.service.in"),
        include_str!("../../../packaging/systemd/sysdeck-zfs-run-destroy@.service.in"),
        include_str!("../../../packaging/systemd/sysdeck-zfs-run-key@.service.in"),
        include_str!("../../../packaging/systemd/sysdeck-zfs-run-pool@.service.in"),
        include_str!("../../../packaging/systemd/sysdeck-zfs-run-read@.service.in"),
    ];

    #[test]
    fn the_service_waits_for_longer_than_any_runner_may_live() {
        for unit in UNITS {
            let most: u64 = unit
                .lines()
                .find_map(|line| line.strip_prefix("RuntimeMaxSec="))
                .and_then(|seconds| seconds.trim().parse().ok())
                .expect("every runner has a most time to live");
            assert!(WAIT > Duration::from_secs(most), "{most} s");
        }
    }

    #[tokio::test]
    async fn a_runner_that_says_nothing_may_have_done_it() {
        let dir = sysdeck_testutil::TempDir::new("zfsd-worker");
        let worker = SocketWorker::new(dir.path());
        let request = Request::List;
        let path = request.class().socket(dir.path());
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        // It reads the request and is stopped before it answers.
        let quiet = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut asked = Vec::new();
            stream.read_to_end(&mut asked).await.unwrap();
            drop(stream);
        });
        assert_eq!(worker.ask(&request).await, Err(UNKNOWN.to_owned()));
        quiet.await.unwrap();
    }
}
