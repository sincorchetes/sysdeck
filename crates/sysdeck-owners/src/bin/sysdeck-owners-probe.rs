//! `sysdeck-owners-probe`: answers one question for the service that started it, over the socket
//! it was given as its input: "is the process of this descriptor one of the owners". It has no
//! capability, no network and nothing to write; it reads `/proc` and stats files. It lives
//! outside the Landlock domain of its service, and ends as soon as the service does (the channel
//! closes). See `sysdeck-owners`.
//!
//! It is its own small program, not a mode of the service, so that it holds none of the
//! service's code or memory and is as little as the question needs.

#![forbid(unsafe_code)]

use std::{os::fd::AsFd, path::Path, process::ExitCode};

use rustix::process::{DumpableBehavior, Resource, Rlimit, Signal};
use sysdeck_owners::{args, serve};

fn main() -> ExitCode {
    let Some((trusted, names)) = args::parse(std::env::args().skip(1)) else {
        eprintln!("sysdeck-owners-probe: it is started by a service, with the user and the names");
        return ExitCode::FAILURE;
    };
    keep_to_itself();
    let Ok(socket) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::FAILURE;
    };
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    match serve::serve(&socket, Path::new("/proc"), trusted, &names) {
        serve::Ended::Closed => ExitCode::SUCCESS,
        ended => {
            eprintln!("sysdeck-owners-probe: the channel ended ({ended:?})");
            ExitCode::FAILURE
        }
    }
}

/// No core dump, not traceable, and it ends with the service that started it. What is said
/// about each is for the journal; none of them keeps it from answering.
fn keep_to_itself() {
    let none = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    if let Err(error) = rustix::process::setrlimit(Resource::Core, none)
        .and_then(|()| rustix::process::set_dumpable_behavior(DumpableBehavior::NotDumpable))
    {
        eprintln!("sysdeck-owners-probe: the memory is not protected as it should be: {error}");
    }
    // The channel closing is what ends it; this covers a service that dies without closing it.
    if let Err(error) = rustix::process::set_parent_process_death_signal(Some(Signal::TERM)) {
        eprintln!("sysdeck-owners-probe: it will not end with its service by itself: {error}");
    }
}
