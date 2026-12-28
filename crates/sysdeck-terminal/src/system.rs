//! The real pseudo-terminal. This is the only place of the crate that starts a process
//! (see the PTY exception in AGENTS.md): the user's own login shell, or the program a
//! test asks for, never through `sh -c`, and never with more privileges than sysdeck has.

use std::{
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use sysdeck_core::nesting;

use crate::session::{Session, Size, Spawned, Spawner};
use crate::{link, procfs};

const FALLBACK_SHELL: &str = "/bin/sh";
const OPENER: &str = "xdg-open";
/// Writes waiting for a program that is not reading; past this they are refused.
const PENDING_WRITES: usize = 256;

/// Writes on a thread of its own. A long paste fills the terminal's buffer while the program
/// echoes it, so writing from the thread that reads that echo would stop both for good.
fn writer_thread(mut writer: Box<dyn Write + Send>) -> SyncSender<Vec<u8>> {
    let (sender, receiver) = sync_channel::<Vec<u8>>(PENDING_WRITES);
    thread::spawn(move || {
        for bytes in receiver {
            if writer
                .write_all(&bytes)
                .and_then(|()| writer.flush())
                .is_err()
            {
                break;
            }
        }
    });
    sender
}

/// Starts a program in a new pseudo-terminal.
pub struct SystemSpawner {
    program: PathBuf,
    args: Vec<String>,
    /// Whether what it starts is told that it is inside a Terminal panel (`nesting`): the shell
    /// of the panel is, a program that the window of sysdeck starts is not.
    marks_nesting: bool,
    /// What opens a web address: `xdg-open`, found through the user's `PATH`.
    opener: PathBuf,
}

impl SystemSpawner {
    /// The user's shell, from `$SHELL` if it names an executable file, else `/bin/sh`. It is
    /// told that it is inside a sysdeck, so that a sysdeck started in it has no Terminal panel.
    pub fn login_shell() -> Self {
        let shell = std::env::var_os("SHELL").map(PathBuf::from);
        Self {
            marks_nesting: true,
            ..Self::command(
                shell
                    .filter(|p| is_executable(p))
                    .unwrap_or_else(|| FALLBACK_SHELL.into()),
                [],
            )
        }
    }

    /// A given program with its arguments, started directly.
    pub fn command(program: impl Into<PathBuf>, args: impl IntoIterator<Item = String>) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().collect(),
            marks_nesting: false,
            opener: OPENER.into(),
        }
    }

    /// The same, opening addresses with another program.
    #[cfg(test)]
    fn opening_with(self, opener: impl Into<PathBuf>) -> Self {
        Self {
            opener: opener.into(),
            ..self
        }
    }
}

fn is_executable(path: &Path) -> bool {
    path.is_absolute()
        && std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn pty_size(size: Size) -> PtySize {
    PtySize {
        rows: size.rows,
        cols: size.cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn io_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

impl Spawner for SystemSpawner {
    fn spawn(&self, size: Size, directory: Option<&Path>) -> io::Result<Spawned> {
        let pair = native_pty_system()
            .openpty(pty_size(size))
            .map_err(io_error)?;
        let mut command = CommandBuilder::new(&self.program);
        command.args(&self.args);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        if self.marks_nesting {
            let own = std::env::var(nesting::VARIABLE).ok();
            command.env(
                nesting::VARIABLE,
                nesting::shell_depth(own.as_deref()).to_string(),
            );
        }
        if let Some(directory) = directory {
            command.cwd(directory);
        }
        let child = pair.slave.spawn_command(command).map_err(io_error)?;
        // What runs here is the user's and not ours: it leaves a core file if the user's limit
        // says so, whatever this program did to its own.
        if let Some(pid) = child.process_id() {
            sysdeck_core::hardening::give_back_core_limit(pid);
        }
        // The child holds the slave end now; ours must close so the reader sees EOF.
        drop(pair.slave);
        let output = pair.master.try_clone_reader().map_err(io_error)?;
        let writer = pair.master.take_writer().map_err(io_error)?;
        Ok(Spawned {
            session: Box::new(SystemSession {
                master: pair.master,
                input: writer_thread(writer),
                child,
            }),
            output,
        })
    }

    /// Starts the opener with the address as its only argument (never through a shell), with
    /// nothing to read or write, and reaps it when it ends. Anything that is not a plain web
    /// address is refused, so what the screen showed cannot become an option or another scheme.
    fn open_link(&self, url: &str) -> io::Result<()> {
        if !link::is_openable(url) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut child = Command::new(&self.opener)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        sysdeck_core::hardening::give_back_core_limit(child.id());
        thread::spawn(move || child.wait());
        Ok(())
    }
}

struct SystemSession {
    master: Box<dyn MasterPty + Send>,
    input: SyncSender<Vec<u8>>,
    child: Box<dyn Child + Send + Sync>,
}

impl Session for SystemSession {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.input.try_send(bytes.to_vec()).map_err(io_error)
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        self.master.resize(pty_size(size)).map_err(io_error)
    }

    fn directory(&self) -> Option<PathBuf> {
        procfs::directory_of(self.child.process_id()?)
    }

    fn title(&self) -> Option<String> {
        let shell = self.child.process_id()?;
        let front = self
            .master
            .process_group_leader()
            .and_then(|group| u32::try_from(group).ok());
        // The shell itself in front: the folder says more than its name.
        match front.filter(|front| *front != shell) {
            Some(front) => procfs::command_of(front),
            None => procfs::folder_name(&self.directory()?),
        }
    }
}

impl Drop for SystemSession {
    /// Closing the panel ends its program, and reaps it so no zombie is left behind.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests;
