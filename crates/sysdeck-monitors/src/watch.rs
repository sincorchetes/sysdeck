//! Word that one of the folders changed, for the compositor to read the wishes again: a
//! descriptor of inotify to put in an event loop. Nothing looks now and then.

use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::DirBuilderExt;

use rustix::fd::OwnedFd;
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use crate::Folders;

pub struct Watch {
    changes: OwnedFd,
}

impl Watch {
    /// Watches both folders, made if they are not there yet: files are replaced whole, so it is
    /// the folders that are watched.
    pub fn of(folders: &Folders) -> io::Result<Self> {
        let changes = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        let flags = WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO | WatchFlags::DELETE;
        for folder in [&folders.config, &folders.session] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)?;
            inotify::add_watch(&changes, folder, flags)?;
        }
        Ok(Self { changes })
    }

    /// Takes all that is waiting, or the loop would be woken again for it.
    pub fn taken(&self) {
        let mut room = [MaybeUninit::<u8>::uninit(); 1024];
        let mut events = inotify::Reader::new(&self.changes, &mut room);
        while events.next().is_ok() {}
    }
}

impl AsFd for Watch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.changes.as_fd()
    }
}

#[cfg(test)]
mod tests {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    use super::*;
    use crate::testing::TempDir;
    use crate::{Entry, Wish, write};

    fn woken(watch: &Watch) -> bool {
        let mut room = [PollFd::new(watch, PollFlags::IN)];
        let none = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let ready = poll(&mut room, Some(&none)).unwrap();
        watch.taken();
        ready > 0
    }

    #[test]
    fn a_change_in_either_folder_wakes_once() {
        let home = TempDir::new();
        let folders = Folders {
            config: home.path().join("config"),
            session: home.path().join("session"),
        };
        let watch = Watch::of(&folders).unwrap();
        assert!(!woken(&watch));
        let entries = [Entry::wanted("DP-1", Wish::default())];
        for path in [folders.saved(), folders.trial()] {
            write(&path, &entries).unwrap();
            assert!(woken(&watch));
            assert!(!woken(&watch));
        }
        std::fs::remove_file(folders.trial()).unwrap();
        assert!(woken(&watch));
    }
}
