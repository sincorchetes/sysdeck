//! A recording that was asked for by file is confirmed on the screen before it starts: any
//! program of the user can write the file, so the words in it are a question for the user and
//! not an order. The compositor starts `sysdeck-confirm`, a box with the keyboard, and reads its
//! answer from a socket that only that program holds: one byte, and only `y` is yes. One question
//! at a time, none behind the lock, and none that stays for long. The keys of recording do not
//! come through here: the keyboard is the user's.

use std::env;
use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sysdeck_compositor::reexports::calloop::generic::Generic;
use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::calloop::{
    Interest, LoopHandle, Mode, PostAction, RegistrationToken,
};
use sysdeck_compositor::reexports::wayland_server::backend::protocol::ProtocolError;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle};
use sysdeck_monitors::Folders;
use sysdeck_monitors::record::Request;

use crate::app::App;
use crate::client::ClientState;
use crate::state::State;
use quiet::Quiet;
mod quiet;

const PROGRAM: &str = "sysdeck-confirm";

/// The program that asks, instead of `sysdeck-confirm`.
const NAMED: &str = "SYSDECK_WM_CONFIRM";

/// How long a question may stay on the screen: after it, it is a no.
pub const LONGEST: Duration = Duration::from_secs(30);

/// The code of `wl_display.error` for what is the compositor's doing, not the program's.
const IMPLEMENTATION: u32 = 3;

/// The question that is on the screen, if there is one.
pub struct Confirm {
    events: LoopHandle<'static, App>,
    pending: Option<Question>,
    /// The number of the last question, which its sources name: one that is over is not answered
    /// by what was left of it.
    last: u64,
    /// No question for a while after one that was not a yes (`quiet.rs`).
    pub(super) quiet: Quiet,
}

struct Question {
    number: u64,
    request: Request,
    answer: UnixStream,
    program: Option<Client>,
    sources: Vec<RegistrationToken>,
}

/// What putting the question on the screen gives back: our end of the socket that the answer
/// comes by, and the program that asks, to be told to go.
pub struct Asked {
    pub answer: UnixStream,
    pub program: Option<Client>,
}

/// What puts the question on the screen, given the word that says what is asked.
pub type Ask<'a> = dyn FnMut(&mut State, &'static str) -> io::Result<Asked> + 'a;

impl Confirm {
    pub fn new(events: LoopHandle<'static, App>) -> Self {
        Self {
            events,
            pending: None,
            last: 0,
            quiet: Quiet::default(),
        }
    }

    /// The number of the question that is on the screen.
    pub fn asking(&self) -> Option<u64> {
        self.pending.as_ref().map(|question| question.number)
    }
}

/// The word that `sysdeck-confirm` is told for a request to begin: its kind, and never the name
/// in it.
pub fn word_of(request: &Request) -> Option<&'static str> {
    match request {
        Request::Screen { .. } => Some("record-screen"),
        Request::Window { .. } => Some("record-window"),
        Request::Area { .. } => Some("record-area"),
        Request::Stop | Request::Pause => None,
    }
}

/// The program that asks: what `SYSDECK_WM_CONFIRM` names, or `sysdeck-confirm`.
fn program_named(named: Option<OsString>) -> OsString {
    named
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| OsString::from(PROGRAM))
}

/// What the box said: exactly one byte, `y` for yes or `n` for no. The socket is read once and
/// never waited for; room for two bytes tells one byte from more. Nothing to read, a closed
/// socket, an error and anything else are no answer, which is a no.
fn answer_of(mut answer: &UnixStream) -> Option<bool> {
    let mut bytes = [0_u8; 2];
    answer.set_nonblocking(true).ok()?;
    match (answer.read(&mut bytes), bytes) {
        (Ok(1), [b'y', _]) => Some(true),
        (Ok(1), [b'n', _]) => Some(false),
        _ => None,
    }
}

impl State {
    /// Starts `sysdeck-confirm` with a connection of its own and a socket as its output.
    pub(super) fn start_confirm(&mut self, word: &'static str) -> io::Result<Asked> {
        let (ours, theirs) = UnixStream::pair()?;
        let program = program_named(env::var_os(NAMED));
        let client = self.start_session_program_with(
            &program,
            &[OsString::from(word)],
            ClientState::confirm(),
            Some(theirs),
        )?;
        Ok(Asked {
            answer: ours,
            program: Some(client),
        })
    }

    /// Puts the question of a request to begin on the screen, and keeps the request until it is
    /// answered. A second one while the first is there is dropped: a program cannot stack boxes.
    /// If the question cannot be asked, nothing is recorded.
    pub(super) fn ask_to_confirm(&mut self, request: Request, ask: &mut Ask<'_>) {
        if self.confirm.pending.is_some() {
            return eprintln!(
                "sysdeck-wm: a recording is waiting to be confirmed: another request is dropped"
            );
        }
        if self.confirm.quiet.holds(Instant::now()) {
            return eprintln!("sysdeck-wm: the last question was not a yes: this one is dropped");
        }
        let Some(word) = word_of(&request) else {
            return;
        };
        let asked = match ask(self, word) {
            Ok(asked) => asked,
            Err(error) => {
                return eprintln!(
                    "sysdeck-wm: could not ask whether to record: {error}: nothing is recorded"
                );
            }
        };
        if let Err(error) = self.wait_for_answer(request, asked) {
            eprintln!("sysdeck-wm: could not wait for the answer: {error}: nothing is recorded");
        }
    }

    /// Keeps the question, with a source of the event loop for its answer and another for its
    /// time. If either cannot be had, the question is taken away.
    fn wait_for_answer(&mut self, request: Request, asked: Asked) -> io::Result<()> {
        let number = self.confirm.last.wrapping_add(1);
        self.confirm.last = number;
        // A copy is watched, so the socket stays ours to read.
        let watched = asked.answer.try_clone();
        let sources = watched.and_then(|watched| self.confirm.sources_of(number, watched));
        let mut question = Question {
            number,
            request,
            answer: asked.answer,
            program: asked.program,
            sources: Vec::new(),
        };
        match sources {
            Ok(sources) => {
                question.sources = sources;
                self.confirm.pending = Some(question);
                Ok(())
            }
            Err(error) => {
                question.dismiss(&self.display);
                Err(error)
            }
        }
    }

    /// The socket of question `number` can be read, or was closed.
    pub(crate) fn confirm_answered(&mut self, number: u64) {
        match Folders::of_user(&self.socket) {
            Some(folders) => self.confirm_answered_in(&folders, number),
            None => self.forget_question("there is no folder of the session"),
        }
    }

    /// On yes the request is looked at again as if it had just arrived, and then done; on
    /// anything else it is forgotten.
    pub(super) fn confirm_answered_in(&mut self, folders: &Folders, number: u64) {
        if self.confirm.asking() != Some(number) {
            return;
        }
        let Some(question) = self.confirm.take() else {
            return;
        };
        match answer_of(&question.answer) {
            Some(true) => self.begin_recording_in(folders, question.request),
            // The box said no, and leaves by itself.
            Some(false) => {
                self.confirm.quiet.from(Instant::now());
                eprintln!("sysdeck-wm: the user said no: nothing is recorded");
            }
            None => {
                self.confirm.quiet.from(Instant::now());
                question.dismiss(&self.display);
                eprintln!("sysdeck-wm: the question had no answer: nothing is recorded");
            }
        }
    }

    /// The time of question `number` ended.
    pub(crate) fn confirm_timed_out(&mut self, number: u64) {
        if self.confirm.asking() == Some(number) {
            self.confirm.quiet.from(Instant::now());
            self.forget_question("nobody answered in time");
        }
    }

    /// Takes the question away without an answer, and tells its program to go.
    pub(crate) fn forget_question(&mut self, why: &str) {
        if let Some(question) = self.confirm.take() {
            question.dismiss(&self.display);
            eprintln!(
                "sysdeck-wm: the question about a recording was taken away: {why}: nothing is \
                 recorded"
            );
        }
    }
}

impl Confirm {
    /// The sources of a question: its answer, read once whatever it is, and its time.
    fn sources_of(&self, number: u64, watched: UnixStream) -> io::Result<Vec<RegistrationToken>> {
        let readable = Generic::new(watched, Interest::READ, Mode::Level);
        let answer = self
            .events
            .insert_source(readable, move |_, _, app| {
                app.state.confirm_answered(number);
                Ok(PostAction::Remove)
            })
            .map_err(|error| io::Error::other(error.error))?;
        let time = self
            .events
            .insert_source(Timer::from_duration(LONGEST), move |_, _, app| {
                app.state.confirm_timed_out(number);
                TimeoutAction::Drop
            });
        match time {
            Ok(time) => Ok(vec![answer, time]),
            Err(error) => {
                self.events.remove(answer);
                Err(io::Error::other(error.error))
            }
        }
    }

    /// The question, which is over: its sources are taken off the event loop.
    fn take(&mut self) -> Option<Question> {
        let question = self.pending.take()?;
        for source in &question.sources {
            self.events.remove(*source);
        }
        Some(question)
    }
}

impl Question {
    /// Tells the program that asks to go, if it has not gone: its connection is closed.
    fn dismiss(self, display: &DisplayHandle) {
        let Some(program) = self.program else {
            return;
        };
        program.kill(
            display,
            ProtocolError {
                code: IMPLEMENTATION,
                object_id: 1,
                object_interface: "wl_display".into(),
                message: "the question was taken away".into(),
            },
        );
    }
}

#[cfg(test)]
pub(super) mod tests;

#[cfg(test)]
mod answer_tests;
