//! The seat: what logind (or seatd) lets the kiosk open, and when it takes the screen away.
//!
//! The kiosk runs as an unprivileged user (`sysdeck-greeter`) with no capability. The card and the
//! input devices are opened **by the seat**, which hands over a descriptor, and which also says when a
//! change of console takes them away (`Disabled`) and gives them back (`Enabled`). Asking the seat for a
//! change of console, the one key that the kiosk takes, comes with the loop that reads the keys.
//!
//! The binding is the `libseat` crate, whose `unsafe` is its own (docs/design/kiosk.md, "Unsafe code");
//! what this module adds is checking what the kiosk gives it, since the crate panics on a path that is
//! not text or has a zero in it.

use std::cell::RefCell;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Component, Path};
use std::rc::Rc;
use std::time::{Duration, Instant};

use libseat::{Seat, SeatEvent};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::dup;

/// What the seat says of the screen and the devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The kiosk may use the devices: it has the console.
    Enabled,
    /// It may not, until it is `Enabled` again. The seat has been told that it was let go.
    Disabled,
}

/// A device that the seat opened, and a descriptor of the kiosk's own for it.
///
/// The descriptor that `libseat` gives is a number that the crate does not tie to the life of the seat
/// (`Device::as_fd` is `BorrowedFd::borrow_raw`), so one that outlived the seat would name a closed
/// descriptor, or another file that took its number. A duplicate is the same open file (so the same
/// state of the card, its master included) and is the kiosk's: it stays good until it is dropped.
pub struct Device {
    fd: OwnedFd,
}

impl AsFd for Device {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl Device {
    /// The descriptor, for what takes it over (libinput closes the ones it was given).
    pub fn into_fd(self) -> OwnedFd {
        self.fd
    }
}

pub struct Session {
    seat: Seat,
    changes: Rc<RefCell<Vec<Change>>>,
}

fn io_error(error: impl Into<i32>) -> io::Error {
    io::Error::from_raw_os_error(error.into())
}

/// The path as text, if it is one that the kiosk opens through the seat: absolute, in `/dev`, with no `..`
/// and no zero, which the crate would turn into a panic.
pub(crate) fn checked(path: &Path) -> io::Result<&str> {
    let refused = |why: &'static str| io::Error::new(io::ErrorKind::InvalidInput, why);
    let text = path
        .to_str()
        .ok_or_else(|| refused("the path of a device is text"))?;
    if text.contains('\0') {
        return Err(refused("the path of a device has no zero in it"));
    }
    let mut parts = path.components();
    // The root, `dev`, and something in it.
    let in_dev = parts.next() == Some(Component::RootDir)
        && parts.next() == Some(Component::Normal("dev".as_ref()))
        && parts.next().is_some();
    if !in_dev || path.components().any(|part| part == Component::ParentDir) {
        return Err(refused("a device is a file of /dev"));
    }
    Ok(text)
}

impl Session {
    /// Opens the seat of this session. Which backend takes it is libseat's to say (`LIBSEAT_BACKEND` names
    /// one): logind, seatd, or none that works, which is an error.
    pub fn open() -> io::Result<Self> {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = Rc::clone(&changes);
        let seat = Seat::open(move |seat, event| {
            let change = match event {
                SeatEvent::Enable => Change::Enabled,
                SeatEvent::Disable => {
                    // The seat is told that the devices are let go, as it asked.
                    let _ = seat.disable();
                    Change::Disabled
                }
            };
            if let Ok(mut list) = heard.try_borrow_mut() {
                list.push(change);
            }
        })
        .map_err(|error| io_error(error.0))?;
        Ok(Self { seat, changes })
    }

    /// The descriptor to wait on for what the seat has to say.
    pub fn fd(&mut self) -> io::Result<BorrowedFd<'_>> {
        self.seat.get_fd().map_err(|error| io_error(error.0))
    }

    /// Takes what the seat has said, without waiting: the changes since the last call, in order.
    pub fn dispatch(&mut self) -> io::Result<Vec<Change>> {
        self.seat.dispatch(0).map_err(|error| io_error(error.0))?;
        Ok(self
            .changes
            .try_borrow_mut()
            .map(|mut list| std::mem::take(&mut *list))
            .unwrap_or_default())
    }

    /// Waits, for up to `limit`, until the seat says that the kiosk has the console. A seat that does
    /// not say it in that time is an error: it is another session's, or nobody's.
    pub fn wait_enabled(&mut self, limit: Duration) -> io::Result<()> {
        wait_enabled(self, limit)
    }

    /// Opens a device of `/dev` through the seat: the card, or a device of input. It fails while the
    /// kiosk does not have the console.
    pub fn open_device(&mut self, path: &Path) -> io::Result<Device> {
        let path = checked(path)?;
        let opened = self
            .seat
            .open_device(&path)
            .map_err(|error| io_error(error.0))?;
        // The record of the device stays in the seat until the seat is closed, which lets it go: handing it
        // back before then, and opening it again when the console returns, is for the loop that handles
        // `Disabled` and `Enabled`.
        let fd = dup(opened.as_fd()).map_err(io::Error::from)?;
        Ok(Device { fd })
    }
}

/// What `wait_enabled` needs of the seat, so that the wait can be tried with one that says what the test says.
trait Source {
    /// What the seat said since the last time, without waiting.
    fn take(&mut self) -> io::Result<Vec<Change>>;
    /// Waits for up to `left` for the seat to have something to say.
    fn wait(&mut self, left: Duration) -> io::Result<()>;
}

impl Source for Session {
    fn take(&mut self) -> io::Result<Vec<Change>> {
        self.dispatch()
    }

    fn wait(&mut self, left: Duration) -> io::Result<()> {
        let timeout = Timespec {
            tv_sec: i64::try_from(left.as_secs()).unwrap_or(0),
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        let fd = self.fd()?;
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        poll(&mut fds, Some(&timeout))
            .map(|_| ())
            .map_err(io::Error::from)
    }
}

fn wait_enabled(seat: &mut impl Source, limit: Duration) -> io::Result<()> {
    // A limit that cannot be added is no limit that is waited for: the seat is asked once.
    let now = Instant::now();
    let end = now.checked_add(limit).unwrap_or(now);
    loop {
        if seat.take()?.contains(&Change::Enabled) {
            return Ok(());
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the seat did not give the console",
            ));
        }
        seat.wait(left)?;
    }
}

#[cfg(test)]
mod tests;
