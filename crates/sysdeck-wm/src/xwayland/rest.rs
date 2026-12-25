//! X at rest: after too many quick stops the display is taken away for a while and offered again,
//! and the services of the session are told which display there is, if any.

use std::ffi::{OsStr, OsString};
use std::io;
use std::ops::RangeInclusive;
use std::process::Command;
use std::time::Duration;

use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::calloop::{LoopHandle, RegistrationToken};

use super::policy::REST;
use super::{DISPLAYS, is_free};
use crate::app::App;
use crate::state::State;

impl State {
    /// X stops being offered for `REST`, and then is offered again with the stops forgotten.
    pub(super) fn rest_x(&mut self) {
        self.rest_x_for(REST);
    }

    /// X rests for `rest`. Gives what will offer it again, or nothing if that cannot be set.
    pub(super) fn rest_x_for(&mut self, rest: Duration) -> Option<RegistrationToken> {
        let server = self.x_server.as_ref()?;
        let events = server.events.clone();
        let program = server.program.clone();
        self.give_up_x();
        let again = events.clone();
        let inserted = events.insert_source(Timer::from_duration(rest), move |_, _, app| {
            app.state
                .offer_after_rest(&again, &program, 0..=DISPLAYS, is_free);
            TimeoutAction::Drop
        });
        inserted
            .inspect_err(|_| {
                eprintln!("sysdeck-wm: X programs cannot be offered again after the rest");
            })
            .ok()
    }

    /// The rest is over: the display is offered again, unless something offers it already.
    pub(super) fn offer_after_rest(
        &mut self,
        events: &LoopHandle<'static, App>,
        program: &OsString,
        numbers: RangeInclusive<u32>,
        free: impl Fn(u32) -> bool,
    ) {
        if self.x_server.is_some() {
            return;
        }
        eprintln!("sysdeck-wm: X programs are offered again after resting");
        self.offer_display(events, program, numbers, free);
        self.tell_session_display();
    }

    /// Tells the services of the user's session, which keep the environment that the session began
    /// with, which display there is now. One that kept a display that is not offered would point
    /// at nothing, or at a number that another session or X server may take. Only on the bare
    /// screen, where the session is ours: nested, that environment is the host's.
    pub(super) fn tell_session_display(&mut self) {
        self.tell_session_display_with(|command| self.run_command(command));
    }

    /// The same, running each command with `run`.
    pub(super) fn tell_session_display_with(&self, mut run: impl FnMut(Command) -> io::Result<()>) {
        if !self.bare {
            return;
        }
        for (program, arguments) in session_display_commands(self.x_display.as_deref()) {
            let mut command = Command::new(program);
            command.args(arguments);
            if let Err(error) = run(command) {
                eprintln!("sysdeck-wm: the session was not told of the X display: {error}");
            }
        }
    }
}

/// The commands that tell the session of the display: to set it for the services that the bus
/// starts and for those of systemd, or to take it away from both.
pub(super) fn session_display_commands(
    display: Option<&OsStr>,
) -> Vec<(&'static str, Vec<OsString>)> {
    match display {
        Some(display) => {
            let mut assignment = OsString::from("DISPLAY=");
            assignment.push(display);
            vec![(
                "dbus-update-activation-environment",
                vec!["--systemd".into(), assignment],
            )]
        }
        None => vec![
            (
                "dbus-update-activation-environment",
                vec!["DISPLAY=".into()],
            ),
            (
                "systemctl",
                vec![
                    "--user".into(),
                    "unset-environment".into(),
                    "DISPLAY".into(),
                ],
            ),
        ],
    }
}
