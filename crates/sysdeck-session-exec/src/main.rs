//! `sysdeck-session-exec [--keep-input] USER PROGRAM [ARG...]`, with the environment of the session
//! on its input as `NAME=value` entries each ended by a NUL. See the library for what it does and
//! refuses.
//!
//! With `--keep-input` the environment ends with an empty entry (one more NUL), **what follows is
//! not read** and the program gets the input as its own. Without it the input is read to its end
//! and the program gets `/dev/null`.
#![forbid(unsafe_code)]

use std::{io, process::ExitCode};

use sysdeck_session_exec::{
    Error, Request,
    input::{Unbuffered, read_to_end, read_until_terminator},
    os::Os,
    run,
};

const KEEP_INPUT: &str = "--keep-input";

fn main() -> ExitCode {
    let error = match request() {
        Ok(request) => run(&mut Os, &request),
        Err(error) => error,
    };
    eprintln!("sysdeck-session-exec: {error}");
    ExitCode::FAILURE
}

fn request() -> Result<Request, Error> {
    let mut arguments = std::env::args_os().skip(1).peekable();
    let keep_input = arguments.next_if(|first| first == KEEP_INPUT).is_some();
    let environment = if keep_input {
        read_until_terminator(Unbuffered::stdin())?
    } else {
        read_to_end(io::stdin())?
    };
    let mut request = Request::parse(arguments, &environment)?;
    request.keep_input = keep_input;
    Ok(request)
}
