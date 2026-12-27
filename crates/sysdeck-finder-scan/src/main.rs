use std::env;
use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use sysdeck_confine::confine_or_stop;

use sysdeck_finder_index::{Plan, RealFilesystem, plan};
use sysdeck_finder_scan::run::{now_seconds, pass, prepare_folder};

const NAME: &str = "sysdeck-finder-scan";

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-finder-scan",
        "Scans the files of the user for the finder.",
    );
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let wanted = plan(env::var_os("XDG_STATE_HOME"), env::var_os("HOME"))?;
    // The real path of the home: the walk follows no link, not even the one in its own name.
    let plan = Plan {
        home: fs::canonicalize(&wanted.home)?,
        folder: wanted.folder,
    };
    prepare_folder(&plan.folder)?;
    // From here on it can write only in that folder. It is said, and it goes on if the kernel has
    // no Landlock; any other failure to confine ends the scan.
    eprintln!("{NAME}: {}", confine_or_stop(Some(&plan.folder))?);
    let started = Instant::now();
    let summary = pass(&RealFilesystem, &plan, now_seconds())?;
    eprintln!("{NAME}: {}", summary.line(started.elapsed()));
    Ok(())
}
