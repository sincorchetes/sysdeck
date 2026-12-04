//! A command one panel hands to the terminal: the shell takes the user there with it written.

use sysdeck_panel::{Focus, Job};

use super::App;

impl App {
    /// Does nothing when no panel asked, or when there is no terminal that can take it: the
    /// panel that asked shows the command, so it can still be typed by hand.
    pub(super) fn hand_over_command(&mut self) -> Vec<Job> {
        let Some(command) = self.selected_panel_mut().and_then(|p| p.take_command()) else {
            return vec![];
        };
        let taken = self
            .panels
            .iter_mut()
            .enumerate()
            .find_map(|(at, panel)| Some((at, panel.type_command(&command)?)));
        let Some((at, mut jobs)) = taken else {
            return vec![];
        };
        self.selected = at;
        self.focus = Focus::Work;
        jobs.extend(self.open_selected());
        jobs
    }
}
