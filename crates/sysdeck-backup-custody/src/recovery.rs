//! The recovery key: made, added to the repository as a second key, shown once and asked back.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;

use sysdeck_backup_key::{Challenge, Confirmation, RandomSource, RecoveryKey};
use sysdeck_backup_repo::{Password, RepoId, RepoPath, Repository, RusticRepository};

use crate::{console::Console, error::Error, layout::Layout};

const TRIES: usize = 3;

/// The group of a prompt, which a person reads and types: `Type group 3 of the recovery key:`.
fn ask_for(console: &mut impl Console, position: usize) -> Option<String> {
    console.ask(&format!("Type group {position} of the recovery key: "))
}

/// Makes the recovery key, adds it to the repository **and checks that it opens it**, shows it once
/// and asks for two of its groups, which the machine chooses, up to three times. Only then is the
/// record written, naming `pinned`. If the person goes away, or gets it wrong, nothing is recorded
/// and the next run makes a new one (the one that was added stays, known to nobody).
pub(crate) fn confirm(
    layout: &Layout,
    repo: &mut RusticRepository,
    folder: &RepoPath,
    pinned: &RepoId,
    random: &mut impl RandomSource,
    console: &mut impl Console,
    now: u64,
) -> Result<(), Error> {
    let recovery = RecoveryKey::generate(random)?;
    let password = Password::new(recovery.shown().to_owned())?;
    repo.add_key(&password)?;
    RusticRepository::open(folder, &password)?;
    let challenge = Challenge::draw(random)?;
    console.tell("The recovery key. It is shown once; write it down and keep it off this machine:");
    console.tell(&format!("\n    {}\n", recovery.shown()));
    console.tell("The system is not enabled until two of its groups are typed back.");
    let (first, second) = challenge.positions();
    let confirmed = (0..TRIES).any(|_| {
        let one = ask_for(console, first);
        let two = ask_for(console, second);
        matches!((one, two), (Some(a), Some(b)) if challenge.verify(&recovery, &a, &b))
    });
    if !confirmed {
        return Err(Error::NotConfirmed);
    }
    let record = Confirmation {
        repository: pinned.clone(),
        at: now,
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&layout.paths.recovery)
        .map_err(|_| Error::Exists("the record of the recovery key"))?;
    file.write_all(record.encode().as_bytes())
        .map_err(|_| Error::Io("the record of the recovery key"))
}

/// Gives the repository to the user of the repository **again**: what root wrote while the tool ran
/// (the second key, the lock) is root's, and the programs that run as that user could not open it.
pub(crate) fn hand_over(layout: &Layout, folder: &RepoPath) -> Result<(), Error> {
    match layout.owner {
        Some(owner) => sysdeck_backup_capture::give(&folder.to_path_buf(), owner)
            .map_err(|_| Error::Io("the owner of the repository")),
        None => Ok(()),
    }
}
