//! How to reach polkit's helper, which checks the password with PAM as root.
//!
//! Where systemd provides the socket, the helper is a socket-activated service and
//! nothing is spawned. Otherwise the setuid `polkit-agent-helper-1` is started, the
//! exception recorded in `AGENTS.md`.

use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::{io::AsyncWriteExt, net::UnixStream, process::Command};

use crate::session::Session;

pub const HELPER_SOCKET: &str = "/run/polkit/agent-helper.socket";

/// Where distributions put the setuid helper.
const HELPER_PROGRAMS: [&str; 4] = [
    "/run/wrappers/bin/polkit-agent-helper-1",
    "/usr/lib/polkit-1/polkit-agent-helper-1",
    "/usr/libexec/polkit-1/polkit-agent-helper-1",
    "/usr/lib/policykit-1/polkit-agent-helper-1",
];

#[derive(Debug, Clone)]
pub struct SystemHelper {
    socket: PathBuf,
    programs: Vec<PathBuf>,
}

impl Default for SystemHelper {
    fn default() -> Self {
        Self::new(
            HELPER_SOCKET,
            HELPER_PROGRAMS.iter().map(PathBuf::from).collect(),
        )
    }
}

impl SystemHelper {
    pub fn new(socket: impl Into<PathBuf>, programs: Vec<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
            programs,
        }
    }

    /// Starts a conversation to authenticate `user` for the request `cookie`: through
    /// the socket if it answers, by spawning the helper if not.
    pub async fn open(&self, user: &str, cookie: &str) -> io::Result<Session> {
        single_line(user)?;
        single_line(cookie)?;
        match self.connect(user, cookie).await {
            Ok(session) => Ok(session),
            Err(socket_error) => self.spawn(user, cookie).await.map_err(|spawn_error| {
                io::Error::other(format!(
                    "no polkit helper: socket: {socket_error}; program: {spawn_error}"
                ))
            }),
        }
    }

    async fn connect(&self, user: &str, cookie: &str) -> io::Result<Session> {
        let (read, mut write) = UnixStream::connect(&self.socket).await?.into_split();
        write
            .write_all(format!("{user}\n{cookie}\n").as_bytes())
            .await?;
        Ok(Session::new(Box::new(read), Box::new(write), None))
    }

    async fn spawn(&self, user: &str, cookie: &str) -> io::Result<Session> {
        let program = self
            .programs
            .iter()
            .find(|path| Path::new(path).exists())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no polkit-agent-helper-1"))?;
        let mut child = Command::new(program)
            .arg(user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("the helper has no pipes"));
        };
        stdin.write_all(format!("{cookie}\n").as_bytes()).await?;
        Ok(Session::new(Box::new(stdout), Box::new(stdin), Some(child)))
    }
}

/// The helper reads the user and the cookie one per line, so neither can hold a line
/// break (or be empty, or hold a NUL).
fn single_line(text: &str) -> io::Result<()> {
    if text.is_empty() || text.contains(['\n', '\r', '\0']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the user and the cookie must be one non-empty line",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
