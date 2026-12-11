//! `sysdeck-clipboard TYPE`: copies what comes in and stays until something else is copied.

#![forbid(unsafe_code)]

use std::error::Error;
use std::io::stdin;
use std::process::ExitCode;

use sysdeck_clipboard::{is_type, keep, take};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-clipboard: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [kind] = arguments.as_slice() else {
        return Err("usage: sysdeck-clipboard TYPE < content".into());
    };
    if !is_type(kind) {
        return Err("that is not a type of content".into());
    }
    keep(kind, take(stdin().lock())?)
}
