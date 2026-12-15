//! Word that one of the folders changed, for the compositor to read the wishes again: a
//! descriptor of inotify to put in an event loop. Nothing looks now and then.

use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::DirBuilderExt;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};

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

    /// Waits until something changed or `timeout` passed, and says whether something did. The
    /// changes are then taken. For a thread that has nothing else to do.
    pub fn wait(&self, timeout: Duration) -> bool {
        let mut room = [PollFd::new(self, PollFlags::IN)];
        let limit = Timespec {
            tv_sec: i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
            tv_nsec: i64::from(timeout.subsec_nanos()),
        };
        let changed = poll(&mut room, Some(&limit)).is_ok_and(|ready| ready > 0);
        if changed {
            self.taken();
        }
        changed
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

    #[test]
    fn waiting_ends_when_something_changed_or_when_the_time_is_up_and_takes_what_it_saw() {
        let home = TempDir::new();
        let folders = Folders {
            config: home.path().join("config"),
            session: home.path().join("session"),
        };
        let watch = Watch::of(&folders).unwrap();
        let little = Duration::from_millis(20);
        assert!(!watch.wait(little));
        write(&folders.saved(), &[Entry::wanted("DP-1", Wish::default())]).unwrap();
        assert!(watch.wait(Duration::from_secs(5)));
        assert!(!watch.wait(little), "it was taken");
    }
}
