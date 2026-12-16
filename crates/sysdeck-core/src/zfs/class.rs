//! The sub-services of the runner. Each class of request is served by a program of its own, in a
//! unit of its own, that holds only the capability and the devices that class needs: what reads
//! has none, what makes a pool is the only one that opens disks, and what handles a passphrase
//! is apart from the rest. A request of another class is refused by each of them.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Lists. No capability.
    Read,
    /// Makes datasets and snapshots and sets properties.
    Dataset,
    /// Scrubs and exports pools.
    Pool,
    /// Makes pools: the only one that opens disks.
    Create,
    /// Destroys datasets and snapshots.
    Destroy,
    /// Makes encrypted datasets and loads and unloads keys: the only one that is given a passphrase.
    Key,
}

impl Class {
    pub const ALL: [Class; 6] = [
        Self::Read,
        Self::Dataset,
        Self::Pool,
        Self::Create,
        Self::Destroy,
        Self::Key,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Dataset => "dataset",
            Self::Pool => "pool",
            Self::Create => "create",
            Self::Destroy => "destroy",
            Self::Key => "key",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word)
    }

    /// The socket of its program, in `dir` (`/run` on a machine).
    pub fn socket(self, dir: &Path) -> PathBuf {
        dir.join(format!("sysdeck-zfs-{}.sock", self.word()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_class_has_its_word_and_its_own_socket() {
        let mut sockets = Vec::new();
        for class in Class::ALL {
            assert_eq!(Class::parse(class.word()), Some(class));
            sockets.push(class.socket(Path::new("/run")));
        }
        assert_eq!(sockets[0], Path::new("/run/sysdeck-zfs-read.sock"));
        sockets.sort();
        sockets.dedup();
        assert_eq!(sockets.len(), Class::ALL.len());
        assert_eq!(Class::parse("root"), None);
    }
}
