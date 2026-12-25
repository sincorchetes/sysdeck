//! Starting programs inside the compositor, never in the host's.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;

use sysdeck_compositor::reexports::wayland_server::Client;

use crate::client::ClientState;
use crate::state::State;

impl State {
    /// Starts a program inside this compositor, never in the host's.
    pub fn start(&self, program: &OsStr, arguments: &[OsString]) {
        let mut command = self.command(program);
        command.args(arguments);
        if let Err(error) = self.run_command(command) {
            eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            );
        }
    }

    /// Starts a program of the session: it gets a connection of its own as its input, which
    /// no other program can reach, and so what that connection is allowed to ask for.
    pub fn start_session_program(
        &mut self,
        program: &OsStr,
        arguments: &[OsString],
        client: ClientState,
    ) -> io::Result<Client> {
        self.start_session_program_with(program, arguments, client, None)
    }

    /// The same, with `output` as the output of the program, and a word in its environment that
    /// says so: a channel that only that program holds.
    pub fn start_session_program_with(
        &mut self,
        program: &OsStr,
        arguments: &[OsString],
        client: ClientState,
        output: Option<UnixStream>,
    ) -> io::Result<Client> {
        let (ours, theirs) = UnixStream::pair()?;
        let client = self.display.insert_client(ours, Arc::new(client))?;
        let mut command = self.command(program);
        command
            .args(arguments)
            .env_remove("WAYLAND_DISPLAY")
            // For what it starts itself, which connects as any program does.
            .env("SYSDECK_WM_DISPLAY", &self.socket)
            .env("WAYLAND_SOCKET", "0")
            .stdin(Stdio::from(OwnedFd::from(theirs)));
        if let Some(output) = output {
            command
                .env("SYSDECK_WM_PIXELS", "1")
                .stdout(Stdio::from(OwnedFd::from(output)));
        }
        self.run_command(command)?;
        Ok(client)
    }

    pub fn command(&self, program: &OsStr) -> Command {
        let mut command = Command::new(program);
        command
            .env("WAYLAND_DISPLAY", &self.socket)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY");
        // Never the host's: ours, or none.
        if let Some(display) = &self.x_display {
            command.env("DISPLAY", display);
        }
        command
    }

    pub fn run_command(&self, mut command: Command) -> io::Result<()> {
        let mut child = command.spawn()?;
        // Waited for, so it does not stay as a zombie.
        thread::spawn(move || child.wait());
        Ok(())
    }
}
