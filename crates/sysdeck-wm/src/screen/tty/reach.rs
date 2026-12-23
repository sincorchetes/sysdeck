//! How the application reaches the cards, when the screen is the tty.

use super::{Cards, Tty};
use crate::app::App;
use crate::screen::Screen;
use crate::state::State;

impl App {
    pub(super) fn on_tty(&mut self, act: impl FnOnce(&mut Cards, &mut State)) {
        if let Screen::Tty(screen) = &mut self.screen {
            act(screen, &mut self.state);
        }
    }

    /// What one card does, if there is one in that place.
    pub(super) fn on_card(&mut self, index: usize, act: impl FnOnce(&mut Tty, &mut State)) {
        self.on_tty(|cards, state| {
            if let Some(card) = cards.card_mut(index) {
                act(card, state);
            }
        });
    }
}
