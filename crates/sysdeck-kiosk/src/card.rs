//! The device of the card: a file that is opened, or a device that the seat opened.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;

use crate::session::Device;

pub enum Card {
    /// Opened by the program: for a console where nobody else has the card.
    File(File),
    /// Opened by the seat, which is what the login screen does: no privilege, and the seat takes it back
    /// when the console changes.
    Seat(Device),
}

impl Card {
    pub fn open(path: &Path) -> io::Result<Self> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map(Self::File)
    }

    /// Another descriptor of the same card, with the same state (its master too).
    pub fn duplicate(&self) -> io::Result<Self> {
        match self {
            Self::File(file) => file.try_clone().map(Self::File),
            Self::Seat(device) => device.duplicate().map(Self::Seat),
        }
    }
}

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::File(file) => file.as_fd(),
            Self::Seat(device) => device.as_fd(),
        }
    }
}

impl drm::Device for Card {}
impl drm::control::Device for Card {}
