//! What the panel knows of the backups, whatever made them: a snapshot is an id, a time, where it
//! was taken and what it holds. Nothing here says LVM, Btrfs or ZFS, so a backend that comes later
//! adds a field and not a state.

/// A snapshot of the repository, as the service lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub id: String,
    /// Seconds since the epoch.
    pub time: i64,
    pub host: String,
    /// The folder that was copied.
    pub source: String,
    /// How many folders the snapshot holds.
    pub paths: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    Link,
    Special,
}

impl Kind {
    pub fn from_word(word: &str) -> Self {
        match word {
            "file" => Self::File,
            "folder" => Self::Folder,
            "link" => Self::Link,
            _ => Self::Special,
        }
    }
}

/// One entry of a folder of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub size: u64,
    /// What a restore of the entry is confirmed by; empty when there is nothing to restore.
    pub id: String,
    pub name: String,
}

impl Entry {
    /// Only what has an id and is not a device, a socket or a pipe can be restored.
    pub fn restorable(&self) -> bool {
        !self.id.is_empty() && self.kind != Kind::Special
    }
}

/// A list as the service gives it: bounded, and it says what it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing<T> {
    pub rows: Vec<T>,
    /// There were more than the service sends.
    pub truncated: bool,
    /// Entries left out because their name is not plain.
    pub hidden: u32,
}

/// What a restore is for, pinned when the person asks: the snapshot, the path and the id that were on
/// screen. Nothing that is read afterwards changes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub snapshot: String,
    pub path: String,
    pub id: String,
    /// How it is called in the question; not sent.
    pub name: String,
}

/// What a finished restore says: the counts and where the folder is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Delivered {
    pub folders: u64,
    pub files: u64,
    pub bytes: u64,
    /// What was left out or made safer, in all (links, special files, bits, attributes, names).
    pub adjusted: u64,
    pub folder: String,
}

/// Why a call did not give what was asked. The first eight are the words of the service; the others
/// are what the bus says before the service is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Refused,
    Changed,
    Missing,
    Limit,
    NoSpace,
    Busy,
    Failed,
    Unavailable,
    /// Polkit said no, or the person closed its question.
    Denied,
    /// The bus stopped waiting for the answer.
    TimedOut,
}

/// How a restore that was begun goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobState {
    Running,
    /// Told to stop; the class is being waited for.
    Cancelling,
    Done(Delivered),
    Failed(Failure),
    Cancelled,
}

/// What the service says of a job: its state and what is written so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: JobState,
    pub files: u64,
    pub bytes: u64,
}

impl Status {
    /// Nothing more will come of the job.
    pub fn ended(&self) -> bool {
        !matches!(self.state, JobState::Running | JobState::Cancelling)
    }
}

impl Failure {
    /// The word that the service gives for a restore that failed.
    pub fn from_word(word: &str) -> Self {
        match word {
            "refused" => Self::Refused,
            "changed" => Self::Changed,
            "missing" => Self::Missing,
            "limit" => Self::Limit,
            "nospace" => Self::NoSpace,
            "busy" => Self::Busy,
            "unavailable" => Self::Unavailable,
            _ => Self::Failed,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Changed => "changed",
            Self::Missing => "missing",
            Self::Limit => "limit",
            Self::NoSpace => "nospace",
            Self::Busy => "busy",
            Self::Failed => "failed",
            Self::Unavailable => "unavailable",
            Self::Denied => "denied",
            Self::TimedOut => "timed_out",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: Kind, id: &str) -> Entry {
        Entry {
            kind,
            size: 0,
            id: id.into(),
            name: "n".into(),
        }
    }

    #[test]
    fn each_word_of_the_service_is_its_kind() {
        assert_eq!(Kind::from_word("file"), Kind::File);
        assert_eq!(Kind::from_word("folder"), Kind::Folder);
        assert_eq!(Kind::from_word("link"), Kind::Link);
        assert_eq!(Kind::from_word("special"), Kind::Special);
        assert_eq!(Kind::from_word("anything else"), Kind::Special);
    }

    #[test]
    fn only_what_has_an_id_and_is_not_special_is_restorable() {
        assert!(entry(Kind::File, "i").restorable());
        assert!(entry(Kind::Folder, "i").restorable());
        assert!(entry(Kind::Link, "i").restorable());
        assert!(!entry(Kind::File, "").restorable(), "no id");
        assert!(
            !entry(Kind::Special, "i").restorable(),
            "a device or a pipe"
        );
        assert!(!entry(Kind::Special, "").restorable());
    }
}
