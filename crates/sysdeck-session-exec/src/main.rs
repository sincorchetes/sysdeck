//! `sysdeck-session-exec USER PROGRAM [ARG...]`, with the environment of the session on its input
//! as `NAME=value` entries each ended by a NUL. See the library for what it does and refuses.
#![forbid(unsafe_code)]

use std::{
    io::{self, Read},
    process::ExitCode,
};

use sysdeck_session_exec::{Error, MAX_ENV_BYTES, Request, os::Os, run};

fn main() -> ExitCode {
    let error = match request() {
        Ok(request) => run(&mut Os, &request),
        Err(error) => error,
    };
    eprintln!("sysdeck-session-exec: {error}");
    ExitCode::FAILURE
}

fn request() -> Result<Request, Error> {
    // One byte more than the most it may be, to tell a list that fits from one that is too long.
    let mut environment = Vec::new();
    io::stdin()
        .take(MAX_ENV_BYTES as u64 + 1)
        .read_to_end(&mut environment)
        .map_err(Error::step("reading the environment"))?;
    if environment.len() > MAX_ENV_BYTES {
        return Err(Error::Environment("it is longer than it may be"));
    }
    Request::parse(std::env::args_os().skip(1), &environment)
}
