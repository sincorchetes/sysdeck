//! The screen as the server sees it: a place that may have a scanout in it or not.
//!
//! The server keeps one presenter for as long as it lives. The scanout does not: when the console is taken
//! away it is dropped (the card is no longer the kiosk's), and when the console comes back it is made again
//! on a descriptor that the seat opened again. The slot is what both share.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;

use sysdeck_kiosk_wayland::Presenter;
use sysdeck_kiosk_wayland::damage::Rect;

use crate::bench::Screen;

/// Where the scanout is, if there is one.
pub type Slot<S> = Rc<RefCell<Option<S>>>;

/// Whether a picture could not be shown: the loop looks, and makes the screens again.
pub type Lost = Rc<Cell<bool>>;

/// What the server shows through: the scanout of the slot while it has one, and nothing while it has not
/// (the client goes on drawing, and what it draws is shown in full when the screen comes back).
///
/// A picture that cannot be shown (a screen that was unplugged a moment ago, a card that is slow after a
/// resume) is **not an error of the server**: that would end the login screen, and with it what the user was
/// typing. It is said, and `lost` is set, and the loop lets the screens go and makes them again.
pub struct Shared<S> {
    pub slot: Slot<S>,
    pub lost: Lost,
}

impl<S: Screen> Presenter for Shared<S> {
    fn present(&mut self, picture: &[u8], stride: usize, damage: &[Rect]) -> io::Result<()> {
        let mut slot = self
            .slot
            .try_borrow_mut()
            .map_err(|_| io::Error::other("the screen is in use"))?;
        if let Some(screen) = slot.as_mut()
            && let Err(error) = screen.present(picture, stride, damage)
        {
            eprintln!("sysdeck-kiosk: a picture could not be shown: {error}");
            self.lost.set(true);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
