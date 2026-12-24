//! The command line the three programs that serve a class share (`sysdeck-backup-run`,
//! `sysdeck-backup-run-zfs` and `sysdeck-backup-run-btrfs`): `CLASS [--bin-dir DIR]
//! [--mount-root DIR] [--volumes FILE]`. Each program has its own table, with its name and its
//! classes, and its own `handle`; the options and what is made of them are here, once.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use sysdeck_cli::{Opt, Parsed, Spec, handle};

use crate::Class;

/// What follows the name of the program, in its `usage`.
pub const SYNOPSIS: &str = "CLASS [--bin-dir DIR] [--mount-root DIR] [--volumes FILE]";

/// The three options, for the `options` of the table of each program.
pub const OPTIONS: &[Opt<'static>] = &[
    Opt {
        long: "bin-dir",
        short: None,
        value: Some("DIR"),
        help: "The folder of the tools it runs (by default /run/current-system/sw/bin).",
    },
    Opt {
        long: "mount-root",
        short: None,
        value: Some("DIR"),
        help: "The folder where the snapshots are mounted (by default /run/sysdeck-backup-mnt).",
    },
    Opt {
        long: "volumes",
        short: None,
        value: Some("FILE"),
        help: "The list of what the snapshot class may touch (required by that class).",
    },
];

/// What was asked of a program that serves a class.
#[derive(Debug, PartialEq, Eq)]
pub struct RunLine {
    pub class: Class,
    pub bin_dir: PathBuf,
    pub mount_root: PathBuf,
    pub volumes: Option<PathBuf>,
}

impl RunLine {
    /// The class, one of those `accepts`, and the options with their defaults. A class of another
    /// program is refused, so the unit of one cannot be made to serve the other's.
    pub fn from_parsed(parsed: &Parsed<'_>, accepts: &[Class]) -> Result<Self, &'static str> {
        let [name] = parsed.rest.as_slice() else {
            return Err("give one class");
        };
        let class = name
            .to_str()
            .and_then(Class::parse)
            .filter(|class| accepts.contains(class))
            .ok_or("that is not a class this program serves")?;
        Ok(Self {
            class,
            bin_dir: parsed.value("bin-dir").map_or_else(
                || PathBuf::from("/run/current-system/sw/bin"),
                PathBuf::from,
            ),
            mount_root: parsed
                .value("mount-root")
                .map_or_else(|| PathBuf::from("/run/sysdeck-backup-mnt"), PathBuf::from),
            volumes: parsed.value("volumes").map(PathBuf::from),
        })
    }
}

impl RunLine {
    /// Reads `args` with the table of the program. `Err` is the code to end with, after the help,
    /// the version or the reason has been written to `out` or `err`.
    pub fn read(
        spec: &Spec<'_>,
        accepts: &[Class],
        args: &[OsString],
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<Self, u8> {
        let parsed = handle(spec, args, out, err)?;
        Self::from_parsed(&parsed, accepts).map_err(|reason| {
            let _ = write!(
                err,
                "{name}: {reason}\n{try_help} '{name} --help'.\n",
                name = spec.name,
                try_help = spec.words.try_help
            );
            sysdeck_cli::USAGE
        })
    }
}

#[cfg(test)]
mod tests;
