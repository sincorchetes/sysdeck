//! `sysdeck-backup-init init|pin [--repository F] [--key F] [--pin F] [--owner UID:GID]`, run by root once: `init`
//! makes the repository in the folder that the file names, with the key of the file, and writes
//! its pin, and gives the new repository to `--owner`, the user of the class that copies; `pin` writes the pin of a repository that is already there. Nothing is overwritten:
//! a folder with something in it, or a pin that exists, is refused.

use std::path::Path;
use std::process::ExitCode;

use sysdeck_backup_capture::{Owner, Paths, ToolError, make_repository, pin_repository};

/// Where root keeps the key of the repository, for the credential of the unit.
const KEY: &str = "/etc/sysdeck/backup-repository-key";

fn options(args: &[String]) -> Result<(Paths, Option<Owner>), &'static str> {
    let mut owner = None;
    let mut paths = Paths::system(Path::new("/nonexistent"));
    paths.key = KEY.into();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--repository" => paths.repository = value.into(),
            "--key" => paths.key = value.into(),
            "--pin" => paths.pin = value.into(),
            "--owner" => owner = Some(Owner::parse(value).ok_or("an owner is uid:gid, numbers")?),
            _ => return Err("an option of this program"),
        }
    }
    Ok((paths, owner))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((verb, rest)) = args.split_first() else {
        eprintln!("sysdeck-backup-init: init or pin");
        return ExitCode::from(2);
    };
    let (paths, owner) = match options(rest) {
        Ok(chosen) => chosen,
        Err(why) => {
            eprintln!("sysdeck-backup-init: {why}");
            return ExitCode::from(2);
        }
    };
    let done = match verb.as_str() {
        "init" => make_repository(&paths, owner),
        "pin" => pin_repository(&paths),
        _ => {
            eprintln!("sysdeck-backup-init: init or pin");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(id) => {
            println!("pinned {}", id.as_str());
            ExitCode::SUCCESS
        }
        Err(ToolError::Exists) => {
            eprintln!("sysdeck-backup-init: something is already there; nothing was changed");
            ExitCode::from(1)
        }
        Err(why) => {
            eprintln!("sysdeck-backup-init: {why:?}");
            ExitCode::from(1)
        }
    }
}
