//! `sysdeck-owners-probe`: answers one question for the service it works for, over the socket it
//! was given as its input: "is the process of this descriptor one of the owners". It has no
//! capability, no network and nothing to write; it reads `/proc` and stats files. It lives
//! outside the Landlock domain of its service (a child of it) or outside its namespace (a unit of
//! the user manager that the service connects to, with `--client`), which is the whole point: a
//! confined process cannot read `/proc/<pid>/exe` of the others. It ends as soon as the service
//! does (the channel closes). See `sysdeck-owners`.
//!
//! It is its own small program, not a mode of the service, so that it holds none of the
//! service's code or memory and is as little as the question needs.

#![forbid(unsafe_code)]

use std::{os::fd::AsFd, path::Path, process::ExitCode};

use rustix::process::{DumpableBehavior, Resource, Rlimit, Signal};
use sysdeck_owners::{args, peer, serve};

fn main() -> ExitCode {
    let Some(args) = args::parse(std::env::args().skip(1)) else {
        eprintln!(
            "sysdeck-owners-probe: it is started by a service or its unit, with the user and the names"
        );
        return ExitCode::FAILURE;
    };
    keep_to_itself();
    let Ok(socket) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::FAILURE;
    };
    let proc = Path::new("/proc");
    if let Some(client) = &args.client {
        // Started by its unit for one program: anything else that connected is closed on.
        if let Err(denied) = peer::check_client(&socket, proc, args.trusted, client) {
            eprintln!(
                "sysdeck-owners-probe: refused, the other end is not {client}: {}",
                sysdeck_owners::reason(&denied)
            );
            return ExitCode::FAILURE;
        }
    }
    let names: Vec<&str> = args.names.iter().map(String::as_str).collect();
    match serve::serve(&socket, proc, args.trusted, &names) {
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
