use std::convert::Infallible;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sysdeck_cli::{Opt, Parsed, Rest, Spec, Version, Words, from_env};
use sysdeck_confine::{Place, holds_back_path_sockets, isolate_places, say_allowed};
use sysdeck_xwayland_confine::dev::names_in;
use sysdeck_xwayland_confine::plan::{Environment, Wanted, nvidia_nodes, plan, wanted};
use sysdeck_xwayland_confine::{private, said};

const NAME: &str = "sysdeck-xwayland-confine";

const OPTIONS: &[Opt<'static>] = &[
    Opt {
        long: "folder",
        short: None,
        value: Some("PATH"),
        help: "also leave this folder writable (repeat it for more); it must exist",
    },
    Opt {
        long: "device",
        short: None,
        value: Some("PATH"),
        help: "also leave this device, or folder of devices, writable (repeat it for more); it must exist",
    },
    Opt {
        long: "socket",
        short: None,
        value: Some("PATH"),
        help: "also leave this socket by path, or folder of them, connectable where the kernel holds the others back (repeat it for more); it must exist",
    },
];

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "Runs PROGRAM confined with Landlock: it can write only in a runtime folder of its own, the cache of Mesa and the devices of the graphics card, and it is told that folder as its runtime directory.",
    usage: "[OPTIONS] PROGRAM [ARGUMENTS]...",
    options: OPTIONS,
    rest: Rest::Verbatim,
    words: Words::EN,
    version: Version::HERE,
};

fn main() -> ExitCode {
    match from_env(&SPEC) {
        Ok(parsed) => match run(parsed) {
            Ok(never) => match never {},
            Err(error) => {
                eprintln!("{NAME}: {error}");
                ExitCode::FAILURE
            }
        },
        Err(code) => code,
    }
}

/// Only an error comes back: the program takes the place of this process.
fn run(parsed: Parsed<'_>) -> Result<Infallible, Box<dyn Error>> {
    let Parsed { given, rest } = parsed;
    let mut rest = rest.into_iter();
    let program = rest.next().ok_or("there is no program to run")?;
    let arguments: Vec<OsString> = rest.collect();
    let extra = Wanted {
        folders: values(&given, "folder"),
        devices: values(&given, "device"),
        sockets: values(&given, "socket"),
    };

    let plan = plan(&Environment::from_env())?;
    private::prepare(&plan.runtime, &plan.private)
        .map_err(|error| format!("{}: {error}", plan.private.display()))?;
    if let Some(cache) = plan.caches.first() {
        // Mesa makes it at its first use; it is made here so that it can be named. A cache that
        // cannot be made only costs the shaders being built again.
        let _ = fs::create_dir_all(cache);
    }
    let wanted = wanted(
        &plan,
        nvidia_nodes(names_in(Path::new("/dev"))),
        extra,
        |path| path.exists(),
    );
    let places: Vec<Place<'_>> = wanted
        .folders
        .iter()
        .map(|path| Place::Folder(path))
        .chain(wanted.devices.iter().map(|path| Place::Device(path)))
        .chain(wanted.sockets.iter().map(|path| Place::Socket(path)))
        .collect();
    let confined = isolate_places(&places);
    let allowed = said::allowed(holds_back_path_sockets());
    eprintln!("{NAME}: {}", say_allowed(&confined, &allowed));
    // A failure to confine is not run through: it was asked for. A kernel with no Landlock is said
    // above and goes on, like the other programs that confine themselves.
    confined?;

    let error = Command::new(&program)
        .args(&arguments)
        .env("XDG_RUNTIME_DIR", &plan.private)
        .env("WAYLAND_DISPLAY", &plan.wayland)
        .exec();
    Err(format!("{}: {error}", program.to_string_lossy()).into())
}

fn values(given: &[(&str, Option<String>)], option: &str) -> Vec<PathBuf> {
    given
        .iter()
        .filter(|(name, _)| *name == option)
        .filter_map(|(_, value)| value.as_deref().map(PathBuf::from))
        .collect()
}
