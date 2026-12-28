//! Started by systemd for one connection of `sysdeck-zfsd`, in the unit of one class
//! (`sysdeck-zfs-run read`, `... key`): reads a request from standard input, runs `zpool` or
//! `zfs` if it is of that class, and writes the answer to standard output. The line is read with
//! `sysdeck-cli`: one `CLASS`.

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

use std::{
    env,
    ffi::OsString,
    io::{self, Read, Write},
    process::ExitCode,
};

use sysdeck_cli::{Rest, Spec, USAGE, Version, Words, handle};
use sysdeck_core::zfs::{
    Class,
    protocol::{MAX_REQUEST, decode, encode_reply},
};
use sysdeck_zfsd::runner::{SystemZfs, answer};

const NAME: &str = "sysdeck-zfs-run";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "Serves one request of one class of sysdeck-zfsd, read from its input, and writes the answer to its output. CLASS is read, dataset, pool, create, destroy or key.",
    usage: "CLASS < REQUEST",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// The class asked for, or the code to end with after the help, the version or the reason has been
/// written. Nothing is read from the input before that.
fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Class, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    let class = match parsed.rest.as_slice() {
        [word] => word.to_str().and_then(Class::parse),
        _ => None,
    };
    class.ok_or_else(|| {
        let _ = write!(
            err,
            "{NAME}: give one class: read, dataset, pool, create, destroy or key\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

fn main() -> io::Result<ExitCode> {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let class = match read(&args, &mut io::stdout().lock(), &mut io::stderr().lock()) {
        Ok(class) => class,
        Err(code) => return Ok(ExitCode::from(code)),
    };
    let mut line = String::new();
    io::stdin()
        .take(MAX_REQUEST as u64)
        .read_to_string(&mut line)?;
    let reply = match decode(&line) {
        Some(request) => answer(&SystemZfs, &request, class),
        None => Err("not a request".to_owned()),
    };
    io::stdout().write_all(encode_reply(&reply).as_bytes())?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(list: &[&str]) -> (Result<Class, u8>, String, String) {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let class = read(&args, &mut out, &mut err);
        (
            class,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn each_class_of_the_units_is_read() {
        for word in ["read", "dataset", "pool", "create", "destroy", "key"] {
            assert_eq!(run(&[word]).0, Ok(Class::parse(word).unwrap()), "{word}");
        }
    }

    #[test]
    fn the_help_and_the_version_end_with_zero() {
        let (class, out, _) = run(&["-h"]);
        assert_eq!(class, Err(0));
        assert!(out.contains("CLASS"), "{out}");
        let (class, out, _) = run(&["--version"]);
        assert_eq!(class, Err(0));
        assert!(out.starts_with("sysdeck-zfs-run "), "{out}");
    }

    #[test]
    fn what_is_not_one_class_ends_with_two_and_says_it() {
        for args in [
            &[][..],
            &["nope"],
            &["read", "key"],
            &["--nope"],
            &["read", "-x"],
        ] {
            let (class, out, err) = run(args);
            assert_eq!(class, Err(2), "{args:?}");
            assert!(out.is_empty());
            assert!(err.contains("Try 'sysdeck-zfs-run --help'."), "{err}");
        }
    }
}
