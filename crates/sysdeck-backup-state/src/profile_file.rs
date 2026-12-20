//! Reading the profile from its file: `/etc/sysdeck/backup-schedule`, a file of root's that is
//! optional. A link is not followed, and a file longer than any profile can be is refused before
//! it is parsed.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;

use crate::{error::StateError, profile::Profile};

/// Root's optional file of the calendar.
pub const PROFILE_FILE: &str = "/etc/sysdeck/backup-schedule";

/// Three keys of a few digits each fit in a tenth of this, even with comments.
const MAX_FILE: u64 = 4096;

/// The profile of the file, or the default one if there is no file: nothing is configured, and the
/// calendar still runs. A file that is there and cannot be read, or is not strict, is an error:
/// then **nothing is scheduled**, which is told, instead of being scheduled by guesswork.
pub fn load_profile(path: &Path) -> Result<Profile, StateError> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Profile::default()),
        Err(_) => return Err(StateError::Io),
    };
    let mut text = String::new();
    file.take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|_| StateError::Malformed("the profile is text"))?;
    if text.len() as u64 > MAX_FILE {
        return Err(StateError::Malformed("the profile is a few lines"));
    }
    Profile::parse(&text)
}
