//! The screens of the loop: the wall that shows the picture. It is made again when the console goes and
//! comes back, and when a screen is plugged or unplugged (`plug.rs`): the client is not told any of it unless
//! the size of the picture changes, and then it is told the new size, as a window is.

use std::time::Instant;

use sysdeck_kiosk_wayland::Mode;

use super::Machine;
use super::open::{borrowed, build_wall, open_card, step};
use crate::bench::Screen;
use crate::comeback::Verdict;
use crate::output::{self, Output};
use crate::wall::Wall;

use super::open::Scanout;

/// What `plug.rs` compares: the connector and the mode of each output.
pub fn keys_of(outputs: &[Output]) -> Vec<output::Key> {
    outputs.iter().map(Output::key).collect()
}

impl Machine {
    /// The console was taken: the card and the keys are let go, in this order, and the seat is told.
    pub(super) fn suspend(&mut self) {
        self.comeback.done();
        self.let_go_of_the_card();
        self.input.suspend();
        self.hand_back();
    }

    /// The console is back: the card is waited for, up to the limit of `comeback`. The first try is at once,
    /// and one that fails is tried again at each tick (`serve`) until it works or the limit is over, when the
    /// kiosk ends with why, and is started again.
    pub(super) fn resume(&mut self) -> Result<(), String> {
        match self.reopen() {
            Ok(()) => {
                self.comeback.done();
                Ok(())
            }
            Err(error) => {
                self.abandon();
                match self.comeback.failed(Instant::now()) {
                    Verdict::Retry => {
                        eprintln!("sysdeck-kiosk: the card is not back yet: {error}");
                        Ok(())
                    }
                    Verdict::GiveUp => Err(format!("the card did not come back: {error}")),
                }
            }
        }
    }

    /// One try to have the card again: opened, the screens that are there asked, the whole picture shown,
    /// and the keys.
    fn reopen(&mut self) -> Result<(), String> {
        let card = open_card(&self.seat, &self.path)?;
        let outputs = step("find the outputs", output::find_all(&card, true))?;
        self.plug.changed(keys_of(&outputs));
        self.device = Some(card);
        self.show(outputs)?;
        if let Err(error) = self.input.resume() {
            eprintln!("sysdeck-kiosk: the keys: {error}");
        }
        self.enabled = true;
        self.kiosk.repaint();
        Ok(())
    }

    /// A try that failed leaves nothing held: the seat does not give a device that it still has, so the
    /// next try could not open the card if this one kept it.
    fn abandon(&mut self) {
        self.let_go_of_the_card();
        self.hand_back();
    }

    /// The screen and the card are dropped, which closes the descriptors that the kiosk made of it.
    fn let_go_of_the_card(&mut self) {
        self.enabled = false;
        self.put_wall(None);
        self.device = None;
    }

    /// Tells the seat that every device it opened is let go (once nothing holds them).
    fn hand_back(&mut self) {
        let released = borrowed(&self.seat)
            .and_then(|mut seat| seat.release_devices().map_err(|error| error.to_string()));
        if let Err(error) = released {
            eprintln!("sysdeck-kiosk: handing the devices back: {error}");
        }
    }

    /// Whether the card is being waited for: the console is ours and the screen is not yet.
    pub(super) fn waiting_for_the_card(&self) -> bool {
        self.comeback.waiting()
    }

    /// Looks at what the kernel knows of the connectors, which costs nothing, and makes the wall again if
    /// a screen came or went. A wall that cannot be made is said and left for the next change: the login
    /// goes on, with no screen to show it on, and does not try again every tick.
    pub(super) fn replug(&mut self) -> Result<(), String> {
        let Some(card) = self.device.as_ref().filter(|_| self.enabled) else {
            return Ok(());
        };
        let outputs = step("look at the outputs", output::find_all(card, false))?;
        if !self.plug.changed(keys_of(&outputs)) {
            return Ok(());
        }
        match self.show(outputs) {
            Ok(()) => self.kiosk.repaint(),
            Err(error) => eprintln!("sysdeck-kiosk: the screens: {error}"),
        }
        Ok(())
    }

    /// Makes the wall of `outputs` and shows it. The old one goes first: a CRTC drives one connector, and the
    /// ones of the new wall may be the ones of the old.
    pub(super) fn show(&mut self, outputs: Vec<Output>) -> Result<(), String> {
        self.put_wall(None);
        let Some(card) = self.device.as_ref() else {
            return Err("there is no card".to_owned());
        };
        let Some(wall) = build_wall(card, outputs)? else {
            eprintln!("sysdeck-kiosk info: no screen is connected");
            return Ok(());
        };
        let (width, height) = wall.size();
        let mode = Mode {
            width,
            height,
            refresh: wall.refresh_hz().saturating_mul(1000),
        };
        self.kiosk.resize(mode).map_err(|e| e.to_string())?;
        self.put_wall(Some(wall));
        Ok(())
    }

    /// Puts the wall where the server shows through it, or takes it away (and so lets go of the card).
    fn put_wall(&self, wall: Option<Wall<Scanout>>) {
        if let Ok(mut slot) = self.screen.try_borrow_mut() {
            *slot = wall;
        }
    }
}
