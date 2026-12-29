//! The screen as the server sees it: a place that may have a scanout in it or not.
//!
//! The server keeps one presenter for as long as it lives. The scanout does not: when the console is taken
//! away it is dropped (the card is no longer the kiosk's), and when the console comes back it is made again
//! on a descriptor that the seat opened again. The slot is what both share.

use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use sysdeck_kiosk_wayland::Presenter;
use sysdeck_kiosk_wayland::damage::Rect;

use crate::bench::Screen;

/// Where the scanout is, if there is one.
pub type Slot<S> = Rc<RefCell<Option<S>>>;

/// What the server shows through: the scanout of the slot while it has one, and nothing while it has not
/// (the client goes on drawing, and what it draws is shown in full when the screen comes back).
pub struct Shared<S>(pub Slot<S>);

impl<S: Screen> Presenter for Shared<S> {
    fn present(&mut self, picture: &[u8], stride: usize, damage: &[Rect]) -> io::Result<()> {
        let mut slot = self
            .0
            .try_borrow_mut()
            .map_err(|_| io::Error::other("the screen is in use"))?;
        match slot.as_mut() {
            Some(screen) => screen.present(picture, stride, damage).map(drop),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
