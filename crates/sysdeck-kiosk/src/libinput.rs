//! libinput on the devices that the seat opens: what it reads is the keys, and nothing else is kept.
//!
//! The thinnest layer there can be over the crate: it needs a device of evdev to run, so it is tried in a
//! virtual machine and on a real machine (`sysdeck-kiosk --keys`), not by the tests of this crate. What
//! can be decided without a device is in `keys.rs`.
//!
//! Of the crate `input`, the kiosk uses `new_from_path`, `path_add_device`, `path_remove_device`,
//! `dispatch`, the iteration of the events and what is read from a key and from a device that was added.
//! It never calls `into_event`, `into_keyboard_event` or `into_device_event`: each makes a second owner of
//! the event that the first frees when it is dropped (`docs/design/kiosk-audit.md`, I1).

use std::cell::RefCell;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;
use std::rc::Rc;

use input::event::keyboard::{KeyState, KeyboardEvent, KeyboardEventTrait};
use input::event::{DeviceEvent, EventTrait};
use input::{DeviceCapability, Event, Libinput, LibinputInterface};

use crate::keys::Key;
use crate::session::{Session, checked};

/// The errors of the system that libinput is told when a device cannot be opened.
const EBUSY: i32 = 16;
const EIO: i32 = 5;

/// Opens what libinput asks for through the seat: a device of the seat is the only way the kiosk, with no
/// privilege, has one.
struct Opener(Rc<RefCell<Session>>);

impl LibinputInterface for Opener {
    fn open_restricted(&mut self, path: &Path, _flags: i32) -> Result<OwnedFd, i32> {
        // The seat is borrowed by the loop only between two calls to libinput, never inside one.
        let mut session = self.0.try_borrow_mut().map_err(|_| EBUSY)?;
        session
            .open_device(path)
            .map(crate::session::Device::into_fd)
            .map_err(|error| error.raw_os_error().unwrap_or(EIO))
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        drop(fd);
    }
}

pub struct Input {
    libinput: Libinput,
}

impl Input {
    pub fn new(session: Rc<RefCell<Session>>) -> Self {
        Self {
            libinput: Libinput::new_from_path(Opener(session)),
        }
    }

    /// Asks libinput to take the device at `path`. It is kept if it is a keyboard: a device that is not is
    /// let go when libinput says it was added (`dispatch`).
    pub fn add(&mut self, path: &Path) -> io::Result<()> {
        let path = checked(path)?;
        self.libinput
            .path_add_device(path)
            .map(drop)
            .ok_or_else(|| io::Error::other("libinput could not use the device"))
    }

    /// Lets go of every device (libinput closes the descriptors it was given): the console was taken away.
    pub fn suspend(&mut self) {
        self.libinput.suspend();
    }

    /// Opens the devices again, through the seat: the console is back. The seat must not be borrowed.
    pub fn resume(&mut self) -> io::Result<()> {
        self.libinput
            .resume()
            .map_err(|()| io::Error::other("libinput could not open the devices again"))
    }

    /// The descriptor to wait on for the keys.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.libinput.as_fd()
    }

    /// Reads what the devices have said, and gives the keys, in order. A device that is not a keyboard is
    /// let go.
    pub fn dispatch(&mut self) -> io::Result<Vec<Key>> {
        self.libinput.dispatch()?;
        let mut keys = Vec::new();
        let mut not_keyboards = Vec::new();
        for event in &mut self.libinput {
            match event {
                Event::Keyboard(KeyboardEvent::Key(key)) => keys.push(Key {
                    code: key.key(),
                    pressed: key.key_state() == KeyState::Pressed,
                    time: key.time(),
                }),
                Event::Device(DeviceEvent::Added(added)) => {
                    let device = added.device();
                    if !device.has_capability(DeviceCapability::Keyboard) {
                        not_keyboards.push(device);
                    }
                }
                _ => {}
            }
        }
        for device in not_keyboards {
            self.libinput.path_remove_device(device);
        }
        Ok(keys)
    }
}
