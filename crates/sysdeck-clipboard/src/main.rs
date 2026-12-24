//! `sysdeck-clipboard TYPE`: copies what comes in and stays until something else is copied.

#![forbid(unsafe_code)]

mod cli;

use std::error::Error;
use std::io::stdin;
use std::process::ExitCode;

use sysdeck_clipboard::{keep, take};

fn main() -> ExitCode {
    // Read before anything is taken from the input.
    let kind = match cli::from_env() {
        Ok(kind) => kind,
        Err(code) => return ExitCode::from(code),
    };
    match run(&kind) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-clipboard: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(kind: &str) -> Result<(), Box<dyn Error>> {
    keep(kind, take(stdin().lock())?)
}
