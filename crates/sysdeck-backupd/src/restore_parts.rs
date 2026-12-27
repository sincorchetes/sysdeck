//! What a request to the restore is made of before it is sent, and what its answers are made into: who is
//! asking, the checks of its fields as the class will read them, and the shapes that go on the bus.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

use sysdeck_backup_wire::{Asked, Kind, PEOPLE_GIDS, PEOPLE_UIDS, RestoreCounts};
use zbus::fdo;

use crate::restore_error::RestoreError;

/// Who is asking, as the bus says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Person {
    pub uid: u32,
    pub gid: u32,
}

/// Who may be given a restore.
#[derive(Debug, Clone)]
pub struct People {
    pub uids: Range<u32>,
    pub gids: Range<u32>,
}

impl People {
    pub fn of_the_system() -> Self {
        Self {
            uids: PEOPLE_UIDS,
            gids: PEOPLE_GIDS,
        }
    }

    /// The person for a user id and the groups of the caller, as the bus says them. The group is
    /// the `main` one of the user (what the file of accounts says) if the bus lists it and it is
    /// one of a person's: what is restored then belongs to the group that the files of that user
    /// have, and not to one that they share with others. Where that is not known (a user that
    /// is not in the file), it is the first group of the caller that is one of a person's.
    pub fn person(&self, uid: u32, groups: &[u32], main: Option<u32>) -> Option<Person> {
        let is_a_persons = |g: &u32| self.gids.contains(g) && groups.contains(g);
        let gid = main
            .filter(is_a_persons)
            .or_else(|| groups.iter().copied().find(|g| self.gids.contains(g)))?;
        self.uids.contains(&uid).then_some(Person { uid, gid })
    }
}

/// The most that is read of the file of accounts.
const MOST_ACCOUNTS: u64 = 1_048_576;

/// The main group of the user `uid` in the file of accounts at `passwd`, if it is there.
pub fn main_group_of(passwd: &Path, uid: u32) -> Option<u32> {
    let mut text = String::new();
    File::open(passwd)
        .ok()?
        .take(MOST_ACCOUNTS)
        .read_to_string(&mut text)
        .ok()?;
    text.lines().find_map(|line| {
        let mut fields = line.split(':').skip(2);
        let user: u32 = fields.next()?.parse().ok()?;
        let group: u32 = fields.next()?.parse().ok()?;
        (user == uid).then_some(group)
    })
}

/// 8 bytes of the system: nobody has a say in the name of a run.
pub fn fresh_run() -> Option<u64> {
    let mut bytes = [0u8; 8];
    File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut bytes)
        .ok()?;
    Some(u64::from_le_bytes(bytes))
}

pub fn hex64(text: &str) -> Result<(), RestoreError> {
    let fine = text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    fine.then_some(())
        .ok_or_else(|| RestoreError::Refused("an id is 64 lowercase hex digits".into()))
}

pub(crate) fn denied(error: fdo::Error) -> RestoreError {
    RestoreError::ZBus(error.into())
}

/// The request as the class will read it, or why it will not.
pub fn shaped(line: &str) -> Result<(), RestoreError> {
    Asked::decode(line.trim_end())
        .map(drop)
        .map_err(|_| RestoreError::Refused("that is not a request that fits".into()))
}

pub type SnapshotRow = (String, i64, String, String, u32);
pub type EntryRow = (String, u64, String, String);

pub fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::File => "file",
        Kind::Folder => "folder",
        Kind::Link => "link",
        Kind::Special => "special",
    }
}

pub fn counts_map(counts: &RestoreCounts) -> HashMap<String, u64> {
    [
        ("folders", counts.folders),
        ("files", counts.files),
        ("bytes", counts.bytes),
        ("links", counts.links),
        ("links_skipped", counts.links_skipped),
        ("specials_skipped", counts.specials_skipped),
        ("special_bits_cleared", counts.special_bits_cleared),
        ("world_write_cleared", counts.world_write_cleared),
        ("xattrs_dropped", counts.xattrs_dropped),
        ("names_refused", counts.names_refused),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}
