//! `sysdeck-session-exec [--keep-input] USER PROGRAM [ARG...]`, with the environment of the session
//! on its input as `NAME=value` entries each ended by a NUL. See the library for what it does and
//! refuses.
//!
//! With `--keep-input` the environment ends with an empty entry (one more NUL), **what follows is
//! not read** and the program gets the input as its own. Without it the input is read to its end
//! and the program gets `/dev/null`.
#![forbid(unsafe_code)]
// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::{io, process::ExitCode};

use sysdeck_session_exec::{
    Error, Request,
    cli::{self, Invocation},
    input::{Unbuffered, read_to_end, read_until_terminator},
    os::Os,
    run,
};

fn main() -> ExitCode {
    // Before a byte of the input: `-h`, `--version` and a wrong option end here.
    let invocation = match cli::from_env() {
        Ok(invocation) => invocation,
        Err(code) => return ExitCode::from(code),
    };
    let error = match request(invocation) {
        Ok(request) => run(&mut Os, &request),
        Err(error) => error,
    };
    eprintln!("sysdeck-session-exec: {error}");
    ExitCode::FAILURE
}

fn request(invocation: Invocation) -> Result<Request, Error> {
    let Invocation {
        keep_input,
        arguments,
    } = invocation;
    let environment = if keep_input {
        read_until_terminator(Unbuffered::stdin())?
    } else {
        read_to_end(io::stdin())?
    };
    let mut request = Request::parse(arguments, &environment)?;
    request.keep_input = keep_input;
    Ok(request)
}
