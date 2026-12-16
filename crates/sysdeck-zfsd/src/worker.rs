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
/// Making a pool or destroying a dataset can take a while.
const WAIT: Duration = Duration::from_secs(120);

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
            Ok(Ok(Ok(reply))) => decode_reply(&reply),
            Ok(Ok(Err(e))) => Err(format!("could not reach the program that runs ZFS: {e}")),
            Ok(Err(_)) => Err("ZFS took too long".to_owned()),
            Err(e) => Err(e.to_string()),
        }
    }
}
