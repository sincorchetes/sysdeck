//! What the fake keeps of one entry of a snapshot: the content and everything a record can say,
//! so that a test can plant what a hostile repository would (setuid, root as the owner, a link that
//! points out of the tree, a device, extended attributes).

use crate::info::EntryKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub kind: EntryKind,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub mtime: i64,
    pub link: Option<String>,
    pub xattrs: u32,
    pub data: Vec<u8>,
    /// A size that the record says and that is not the one of the content: what a hostile
    /// repository could claim, to see that the room is asked for by what is said.
    pub claimed: Option<u64>,
}

impl Record {
    /// A regular file: `0644`, owned by root, with a time of its own.
    pub fn file(data: &[u8]) -> Self {
        Self {
            kind: EntryKind::File,
            mode: 0o644,
            uid: 0,
            gid: 0,
            mtime: 1_700_000_000,
            link: None,
            xattrs: 0,
            data: data.to_vec(),
            claimed: None,
        }
    }

    /// A folder with a record of its own: its mode and owner.
    pub fn folder() -> Self {
        Self {
            kind: EntryKind::Folder,
            mode: 0o755,
            ..Self::file(b"")
        }
    }

    /// A symbolic link, to whatever the test says.
    pub fn symlink(target: &str) -> Self {
        Self {
            kind: EntryKind::Symlink,
            mode: 0o777,
            link: Some(target.to_owned()),
            ..Self::file(b"")
        }
    }

    /// A device, a FIFO or a socket.
    pub fn special() -> Self {
        Self {
            kind: EntryKind::Special,
            mode: 0o666,
            ..Self::file(b"")
        }
    }

    #[must_use]
    pub fn mode(mut self, mode: u32) -> Self {
        self.mode = mode;
        self
    }

    #[must_use]
    pub fn owner(mut self, uid: u32, gid: u32) -> Self {
        (self.uid, self.gid) = (uid, gid);
        self
    }

    #[must_use]
    pub fn xattrs(mut self, count: u32) -> Self {
        self.xattrs = count;
        self
    }
}

impl Record {
    /// The record says its size is `size`, whatever the content is.
    #[must_use]
    pub fn claiming(mut self, size: u64) -> Self {
        self.claimed = Some(size);
        self
    }

    /// The size that the record says.
    pub(super) fn size(&self) -> u64 {
        self.claimed.unwrap_or(self.data.len() as u64)
    }
}
