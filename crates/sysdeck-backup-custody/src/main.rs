#![cfg_attr(test, allow(clippy::unwrap_used))]
//! `sysdeck-backup-custody setup|seal|status [options]`, run by root at a terminal.
//!
//!   setup    makes the key, seals it, makes and pins the repository, and confirms the recovery key
//!   seal     does the same for a repository that has its key in `/etc/sysdeck/backup-repository-key`
//!   status   says where things stand; ends 0 only if all is well
//!
//! Options: `--repository F`, `--pin F`, `--recovery F`, `--credential F`, `--sealing F`,
//! `--from F` (the plain key of `seal`), `--owner UID:GID`, `--systemd-creds PATH`. The verb and the
//! options are read in `cli` (`sysdeck-cli`); what a value means is said here.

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

use std::ffi::OsString;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_backup_capture::{Owner, Paths};
use sysdeck_backup_custody::cli::{self, Verb};
use sysdeck_backup_custody::{Confirmed, Console, Layout, migrate, setup, status};
use sysdeck_backup_key::{Sealer, SystemdCreds, Urandom};

/// `systemd-creds` has this long for each call; a TPM is slow.
const DEADLINE: Duration = Duration::from_secs(60);
const PROGRAMS: [&str; 3] = [
    "/run/current-system/sw/bin/systemd-creds",
    "/usr/bin/systemd-creds",
    "/bin/systemd-creds",
];

struct Terminal;

impl Console for Terminal {
    fn tell(&mut self, text: &str) {
        println!("{text}");
    }

    fn ask(&mut self, prompt: &str) -> Option<String> {
        print!("{prompt}");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line).ok()?;
        (read > 0).then(|| line.trim_end().to_owned())
    }
}

struct Options {
    layout: Layout,
    program: Option<PathBuf>,
}

fn options(given: &[(String, String)]) -> Result<Options, &'static str> {
    let mut paths = Paths::system(Path::new("/nonexistent"));
    let mut layout = Layout {
        paths: paths.clone(),
        credential: "/etc/sysdeck/backup-repository-key.cred".into(),
        sealing: "/etc/sysdeck/backup-key-sealing".into(),
        owner: None,
        legacy_key: "/etc/sysdeck/backup-repository-key".into(),
    };
    let mut program = None;
    for (name, value) in given {
        match name.as_str() {
            "repository" => paths.repository = value.into(),
            "pin" => paths.pin = value.into(),
            "recovery" => paths.recovery = value.into(),
            "credential" => layout.credential = value.into(),
            "sealing" => layout.sealing = value.into(),
            "from" => layout.legacy_key = value.into(),
            "owner" => layout.owner = Some(Owner::parse(value).ok_or("an owner is uid:gid")?),
            "systemd-creds" => program = Some(value.into()),
            _ => return Err("an option of this program"),
        }
    }
    layout.paths = paths;
    Ok(Options { layout, program })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sealer(program: Option<PathBuf>) -> Option<SystemdCreds> {
    let program = program.or_else(|| {
        PROGRAMS
            .iter()
            .map(PathBuf::from)
            .find(|candidate| candidate.is_file())
    })?;
    SystemdCreds::new(&program, DEADLINE).ok()
}

fn say_status(layout: &Layout) -> ExitCode {
    let found = status(layout);
    println!(
        "sealed: {}",
        found
            .sealing
            .as_deref()
            .unwrap_or(if found.sealed { "yes" } else { "no" })
    );
    println!(
        "pinned: {}",
        found.pin.as_ref().map_or("no", |pin| pin.as_str())
    );
    println!(
        "recovery key: {}",
        match found.confirmed {
            Confirmed::No => "not confirmed".to_owned(),
            Confirmed::OfAnother => "confirmed for another repository".to_owned(),
            Confirmed::Yes(at) => format!("confirmed at {at}"),
        }
    );
    if found.plain_key {
        println!("a key in a plain file is still there: run seal");
    }
    if found.is_well() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let request = match cli::read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ) {
        Ok(request) => request,
        Err(code) => return ExitCode::from(code),
    };
    let options = match options(&request.given) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("sysdeck-backup-custody: {why}");
            return ExitCode::from(2);
        }
    };
    if request.verb == Verb::Status {
        return say_status(&options.layout);
    }
    // The recovery key is shown once and typed back: there must be somebody at a terminal.
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        eprintln!("sysdeck-backup-custody: this needs a terminal: the recovery key is shown once");
        return ExitCode::from(2);
    }
    let Some(mut sealer) = sealer(options.program) else {
        eprintln!("sysdeck-backup-custody: systemd-creds was not found");
        return ExitCode::from(2);
    };
    println!(
        "The key is sealed with: {}",
        if sealer.tpm2_available() {
            "the TPM2 of this machine"
        } else {
            "the key of this host (no TPM2)"
        }
    );
    let done = if request.verb == Verb::Setup {
        setup(
            &options.layout,
            &mut sealer,
            &mut Urandom,
            &mut Terminal,
            now(),
        )
    } else {
        migrate(
            &options.layout,
            &mut sealer,
            &mut Urandom,
            &mut Terminal,
            now(),
        )
    };
    match done {
        Ok(done) => {
            println!("sealed: {}", done.sealing);
            println!("pinned: {}", done.repository.as_str());
            println!("recovery key: confirmed");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("sysdeck-backup-custody: {why}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn nothing_given_leaves_the_places_of_the_system() {
        let options = options(&[]).unwrap();
        assert_eq!(
            options.layout.credential,
            PathBuf::from("/etc/sysdeck/backup-repository-key.cred")
        );
        assert_eq!(
            options.layout.legacy_key,
            PathBuf::from("/etc/sysdeck/backup-repository-key")
        );
        assert!(options.layout.owner.is_none() && options.program.is_none());
    }

    #[test]
    fn each_option_changes_its_own_place() {
        let options = options(&given(&[
            ("repository", "/r"),
            ("pin", "/p"),
            ("recovery", "/y"),
            ("credential", "/c"),
            ("sealing", "/s"),
            ("from", "/f"),
            ("owner", "7:8"),
            ("systemd-creds", "/bin/sc"),
        ]))
        .unwrap();
        let layout = &options.layout;
        assert_eq!(layout.paths.repository, PathBuf::from("/r"));
        assert_eq!(layout.paths.pin, PathBuf::from("/p"));
        assert_eq!(layout.paths.recovery, PathBuf::from("/y"));
        assert_eq!(layout.credential, PathBuf::from("/c"));
        assert_eq!(layout.sealing, PathBuf::from("/s"));
        assert_eq!(layout.legacy_key, PathBuf::from("/f"));
        assert!(layout.owner.is_some());
        assert_eq!(options.program, Some(PathBuf::from("/bin/sc")));
    }

    #[test]
    fn the_last_value_of_an_option_wins() {
        let options = options(&given(&[("sealing", "/a"), ("sealing", "/b")])).unwrap();
        assert_eq!(options.layout.sealing, PathBuf::from("/b"));
    }

    #[test]
    fn an_owner_that_is_not_uid_and_gid_is_refused() {
        for owner in ["7", "a:b", "7:", ":8", "7:8:9", ""] {
            assert!(options(&given(&[("owner", owner)])).is_err(), "{owner:?}");
        }
    }
}
