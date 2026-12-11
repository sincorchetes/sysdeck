//! Word that the configuration changed, so the colors follow at once and nothing has to look
//! now and then: a descriptor of inotify to put in an event loop.

use std::cell::Cell;
use std::fs;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::PathBuf;

use rustix::fd::OwnedFd;
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use crate::Colors;
use crate::chosen::{folder, in_folder};

pub struct Watch {
    changes: OwnedFd,
    folder: PathBuf,
    /// A cell: an event loop lends the descriptor, and so the whole, only to be read.
    colors: Cell<Colors>,
}

impl Watch {
    /// Watches the configuration of the user.
    pub fn of_user() -> io::Result<Self> {
        let folder = folder().ok_or(io::ErrorKind::NotFound)?;
        Self::of(folder)
    }

    /// Watches a folder, made if it is not there yet: the file is replaced whole when it is
    /// saved, so it is the folder that is watched.
    pub fn of(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        let changes = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        let flags = WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO | WatchFlags::DELETE;
        inotify::add_watch(&changes, &folder, flags)?;
        let colors = Cell::new(in_folder(&folder));
        Ok(Self {
            changes,
            folder,
            colors,
        })
    }

    pub fn colors(&self) -> Colors {
        self.colors.get()
    }

    /// To be called when the descriptor can be read: the new colors, if they are others.
    pub fn changed(&self) -> Option<Colors> {
        let mut room = [MaybeUninit::<u8>::uninit(); 1024];
        let mut events = inotify::Reader::new(&self.changes, &mut room);
        // All that is waiting is taken, or the loop would be woken again for it.
        while events.next().is_ok() {}
        let now = in_folder(&self.folder);
        let before = self.colors.replace(now);
        (now != before).then_some(now)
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
    use crate::{GRUVBOX, LATTE, MOCHA};

    #[test]
    fn a_saved_configuration_gives_its_colors_once() {
        let home = TempDir::new();
        let folder = home.path().join("sysdeck");
        let watch = Watch::of(folder.clone()).unwrap();
        assert_eq!(watch.colors(), MOCHA);
        assert_eq!(watch.changed(), None);

        fs::write(folder.join("new"), "profile = \"latte\"\n").unwrap();
        fs::rename(folder.join("new"), folder.join("config.toml")).unwrap();

        assert_eq!(watch.changed(), Some(LATTE));
        assert_eq!(watch.colors(), LATTE);
        assert_eq!(watch.changed(), None);

        // Written in place, and taken away.
        let file = folder.join("config.toml");
        assert!(!woken(&watch));
        fs::write(&file, "profile = \"gruvbox\"\n").unwrap();
        assert!(woken(&watch));
        assert_eq!(watch.colors(), GRUVBOX);
        fs::remove_file(&file).unwrap();
        assert!(woken(&watch));
        assert_eq!(watch.colors(), MOCHA);
    }

    /// Whether there was word of something, which is then taken. With none the colors are
    /// those of before.
    fn woken(watch: &Watch) -> bool {
        let mut room = [PollFd::new(watch, PollFlags::IN)];
        let none = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let ready = poll(&mut room, Some(&none)).unwrap();
        watch.changed();
        ready > 0
    }
}
