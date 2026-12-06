//! The NixOS modal: asking the selected panel for its configuration, and copying it.

use crossterm::event::KeyCode;

use super::App;
use crate::nix_modal::NixModal;

impl App {
    /// Opens the modal with what the selected panel says, which may be nothing.
    pub(super) fn open_nix(&mut self) {
        let text = self.panels.get(self.selected).and_then(|p| p.nixos());
        let note = self
            .panels
            .get(self.selected)
            .and_then(|p| p.nixos_note())
            .map(std::borrow::Cow::into_owned);
        self.nix.open(text, note);
    }

    pub(super) fn nix_key(&mut self, code: KeyCode) {
        self.nix.handle_key(code);
    }

    /// The modal for the screen to draw, with the title of the selected panel.
    pub fn nix_modal_mut(&mut self) -> (String, &mut NixModal) {
        let title = self
            .panels
            .get(self.selected)
            .map(|p| p.title().into_owned())
            .unwrap_or_default();
        (title, &mut self.nix)
    }
}
