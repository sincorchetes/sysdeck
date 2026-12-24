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
#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::{ffi::OsString, io::Write, os::fd::AsFd, path::Path, process::ExitCode};

use rustix::process::{DumpableBehavior, Resource, Rlimit, Signal};
use sysdeck_cli::{Opt, Rest, Spec, USAGE, Version, Words, handle};
use sysdeck_owners::{args, peer, serve};

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-owners-probe",
    about: "Answers, over the socket it was given as its input, whether the process of a descriptor is one of the owners of a service. It is started by a service or by its unit. UID is the user that must own the file of an owner, NAME the executables that are owners.",
    usage: "[--client NAME] UID [NAME...]",
    options: &[Opt {
        long: "client",
        short: None,
        value: Some("NAME"),
        help: "The only program that may be at the other end of the socket.",
    }],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// What it was started with, or the code to end with after the help, the version or the reason
/// has been written. `args::parse` still decides what is a user and a name: the table only adds
/// the help.
fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<args::Args, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    let mut words: Vec<String> = Vec::new();
    if let Some(client) = parsed.value("client") {
        words.extend(["--client".to_owned(), client.to_owned()]);
    }
    for word in &parsed.rest {
        words.push(word.to_str().unwrap_or_default().to_owned());
    }
    args::parse(words).ok_or_else(|| {
        let _ = write!(
            err,
            "sysdeck-owners-probe: it is started by a service or its unit, with the user and the names\n{} 'sysdeck-owners-probe --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let args = match read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ) {
        Ok(args) => args,
        Err(code) => return ExitCode::from(code),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn read_line(list: &[&str]) -> (Result<args::Args, u8>, String, String) {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let result = read(&args, &mut out, &mut err);
        (
            result,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn the_line_of_the_unit_is_the_one_that_was_given_before() {
        let (line, out, err) = read_line(&[
            "--client",
            "sysdeck-clipboardd",
            "0",
            "sysdeck",
            "sysdeck-window",
        ]);
        let line = line.unwrap();
        assert_eq!(line.client.as_deref(), Some("sysdeck-clipboardd"));
        assert_eq!(line.trusted, 0);
        assert_eq!(line.names, ["sysdeck", "sysdeck-window"]);
        assert!(out.is_empty() && err.is_empty());
    }

    #[test]
    fn a_probe_that_is_a_child_of_its_service_has_no_client() {
        let line = read_line(&["1000", "sysdeck"]).0.unwrap();
        assert_eq!(line.client, None);
        assert_eq!(line.trusted, 1000);
    }

    #[test]
    fn the_help_and_the_version_end_with_zero() {
        let (line, out, _) = read_line(&["-h"]);
        assert_eq!(line.err(), Some(0));
        assert!(out.contains("[--client NAME] UID [NAME...]"), "{out}");
        let (line, out, _) = read_line(&["--version"]);
        assert_eq!(line.err(), Some(0));
        assert!(out.starts_with("sysdeck-owners-probe "), "{out}");
    }

    #[test]
    fn what_a_service_does_not_give_ends_with_two_and_says_it() {
        for list in [
            &[][..],
            &["nobody"],
            &["--client"],
            &["--client", "a/b", "0"],
            &["--bogus", "0"],
        ] {
            let (line, out, err) = read_line(list);
            assert_eq!(line.err(), Some(2), "{list:?}");
            assert!(out.is_empty(), "{list:?}");
            assert!(
                err.contains("Try 'sysdeck-owners-probe --help'."),
                "{list:?}: {err}"
            );
        }
    }

    #[test]
    fn a_name_that_is_not_text_is_refused() {
        use std::os::unix::ffi::OsStringExt;
        let args = [OsString::from("0"), OsString::from_vec(vec![0xff])];
        let result = read(&args, &mut Vec::new(), &mut Vec::new());
        assert_eq!(result.err(), Some(2));
    }
}
