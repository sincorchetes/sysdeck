//! The real pseudo-terminal. This is the only place of the crate that starts a process
//! (see the PTY exception in AGENTS.md): the user's own login shell, or the program a
//! test asks for, never through `sh -c`, and never with more privileges than sysdeck has.

use std::{
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use sysdeck_core::nesting;

use crate::procfs;
use crate::session::{Session, Size, Spawned, Spawner};

const FALLBACK_SHELL: &str = "/bin/sh";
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
mod tests {
    use std::io::Read;

    use super::*;

    fn run_sized(script: &str, size: Size, act: impl FnOnce(&mut dyn Session)) -> String {
        let spawner = SystemSpawner::command("/bin/sh", ["-c".to_string(), script.to_string()]);
        let mut spawned = spawner.spawn(size, None).unwrap();
        act(spawned.session.as_mut());
        let mut out = String::new();
        let _ = spawned.output.read_to_string(&mut out);
        out
    }

    fn run(program: &str, args: &[&str]) -> String {
        let spawner = SystemSpawner::command(program, args.iter().map(|a| a.to_string()));
        let mut spawned = spawner.spawn(Size::DEFAULT, None).unwrap();
        let mut out = String::new();
        let _ = spawned.output.read_to_string(&mut out);
        out
    }

    #[test]
    fn the_program_gets_the_size_that_was_asked_for() {
        let out = run_sized("stty size", Size::clamped(10, 30), |_| {});
        assert!(out.contains("10 30"), "{out:?}");
    }

    #[test]
    fn what_is_written_reaches_the_program() {
        let out = run_sized(
            "read line; printf got:%s \"$line\"",
            Size::DEFAULT,
            |session| {
                session.write_all(b"hi\n").unwrap();
            },
        );
        assert!(out.contains("got:hi"), "{out:?}");
    }

    #[test]
    fn a_resize_reaches_the_program() {
        let out = run_sized("read line; stty size", Size::DEFAULT, |session| {
            session.resize(Size::clamped(10, 30)).unwrap();
            session.write_all(b"\n").unwrap();
        });
        assert!(out.contains("10 30"), "{out:?}");
    }

    #[test]
    fn dropping_the_session_ends_the_program_and_reaps_it() {
        let spawner = SystemSpawner::command(
            "/bin/sh",
            ["-c".to_string(), "echo $$; exec sleep 60".to_string()],
        );
        let mut spawned = spawner.spawn(Size::DEFAULT, None).unwrap();
        let mut first_line = Vec::new();
        let mut byte = [0_u8];
        while spawned.output.read(&mut byte).unwrap() == 1 && byte[0] != b'\n' {
            first_line.push(byte[0]);
        }
        let pid = String::from_utf8(first_line).unwrap().trim().to_string();
        let process = std::path::PathBuf::from("/proc").join(pid);
        assert!(process.exists());
        drop(spawned.session);
        assert!(!process.exists(), "killed and reaped, not left as a zombie");
    }

    #[test]
    fn it_runs_the_program_in_a_pty_and_reads_its_output() {
        assert_eq!(run("/bin/sh", &["-c", "printf hi"]), "hi");
    }

    #[test]
    fn the_program_sees_a_terminal_and_the_size() {
        let out = run("/bin/sh", &["-c", "[ -t 1 ] && stty size && echo $TERM"]);
        assert_eq!(out.replace("\r\n", " ").trim(), "24 80 xterm-256color");
    }

    #[test]
    fn a_program_that_cannot_start_is_an_error() {
        let spawner = SystemSpawner::command("/nonexistent/shell", []);
        assert!(spawner.spawn(Size::DEFAULT, None).is_err());
    }

    #[test]
    fn the_program_starts_in_the_folder_it_is_given() {
        let spawner = SystemSpawner::command("/bin/sh", ["-c".to_string(), "pwd".to_string()]);
        let mut spawned = spawner
            .spawn(Size::DEFAULT, Some(Path::new("/etc")))
            .unwrap();
        let mut out = String::new();
        let _ = spawned.output.read_to_string(&mut out);
        assert_eq!(out.trim(), "/etc");
    }

    #[test]
    fn the_session_says_its_folder_and_the_shell_in_front_is_named_by_it() {
        let spawner = SystemSpawner::command("/bin/sh", ["-c".to_string(), "sleep 30".to_string()]);
        let spawned = spawner
            .spawn(Size::DEFAULT, Some(Path::new("/etc")))
            .unwrap();
        assert_eq!(
            spawned.session.directory().as_deref(),
            Some(Path::new("/etc"))
        );
        assert_eq!(spawned.session.title().as_deref(), Some("etc"));
    }

    /// What a shell started with `spawner` says `SYSDECK_DEPTH` is.
    fn depth_seen_by(spawner: &SystemSpawner) -> String {
        let mut spawned = spawner.spawn(Size::DEFAULT, None).unwrap();
        let mut out = String::new();
        let _ = spawned.output.read_to_string(&mut out);
        out.trim().to_owned()
    }

    fn print_the_depth() -> Vec<String> {
        vec![
            "-c".to_string(),
            "printf %s \"${SYSDECK_DEPTH-unset}\"".to_string(),
        ]
    }

    #[test]
    fn the_shell_of_the_panel_is_told_it_is_one_level_deeper_than_the_program_that_started_it() {
        let mut spawner = SystemSpawner::command("/bin/sh", print_the_depth());
        spawner.marks_nesting = true;
        let own = std::env::var(nesting::VARIABLE).ok();
        let expected = nesting::shell_depth(own.as_deref()).to_string();
        assert_eq!(depth_seen_by(&spawner), expected);
    }

    #[test]
    fn a_program_that_the_window_starts_is_not_marked_and_keeps_what_it_inherits() {
        let spawner = SystemSpawner::command("/bin/sh", print_the_depth());
        let inherited = std::env::var(nesting::VARIABLE).unwrap_or_else(|_| "unset".to_owned());
        assert_eq!(depth_seen_by(&spawner), inherited);
    }

    #[test]
    fn only_the_login_shell_marks_what_it_starts() {
        assert!(SystemSpawner::login_shell().marks_nesting);
        assert!(!SystemSpawner::command("/bin/sh", []).marks_nesting);
    }

    #[test]
    fn only_an_absolute_executable_file_is_a_shell() {
        assert!(is_executable(Path::new("/bin/sh")));
        assert!(!is_executable(Path::new("sh")));
        assert!(!is_executable(Path::new("/etc/passwd")));
        assert!(!is_executable(Path::new("/tmp")));
    }
}
