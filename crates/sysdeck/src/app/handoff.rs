//! What one panel hands to another: a command for the terminal, a package file for the
//! panel that installs packages, a unit for the panel that shows the journal, a path for the
//! panel that shows files, or a running stream
//! (the console of a machine) for the terminal. The shell takes the user there.

use sysdeck_panel::{Attach, Focus, Job, PanelView};

use super::App;

impl App {
    /// Does nothing when no panel asked, or when no panel can take it. A command is also shown
    /// by the panel that asked, so it can still be typed by hand.
    pub(super) fn hand_over(&mut self) -> Vec<Job> {
        let Some(panel) = self.selected_panel_mut() else {
            return vec![];
        };
        if let Some(command) = panel.take_command() {
            self.go_to(|panel| panel.type_command(&command))
        } else if let Some(path) = panel.take_package_file() {
            self.go_to(|panel| panel.open_package_file(&path))
        } else if let Some(unit) = panel.take_log_unit() {
            self.go_to(|panel| panel.open_unit_log(&unit))
        } else if let Some(path) = panel.take_reveal() {
            self.go_to(|panel| panel.reveal(&path))
        } else if let Some(stream) = panel.take_stream() {
            self.show_stream(stream)
        } else {
            vec![]
        }
    }

    /// Gives the stream to the first panel that can show it, which is the terminal. A stream that
    /// nobody takes is dropped, which ends it.
    pub(super) fn show_stream(&mut self, stream: Attach) -> Vec<Job> {
        let mut pending = Some(stream);
        self.go_to(|panel| {
            let stream = pending.take()?;
            match panel.open_stream(stream) {
                Ok(jobs) => Some(jobs),
                Err(back) => {
                    pending = Some(back);
                    None
                }
            }
        })
    }

    /// Selects the first panel that takes it.
    fn go_to(
        &mut self,
        mut take: impl FnMut(&mut Box<dyn PanelView>) -> Option<Vec<Job>>,
    ) -> Vec<Job> {
        let taken = self
            .panels
            .iter_mut()
            .enumerate()
            .find_map(|(at, panel)| Some((at, take(panel)?)));
        let Some((at, mut jobs)) = taken else {
            return vec![];
        };
        self.selected = at;
        self.focus = Focus::Work;
        jobs.extend(self.open_selected());
        jobs
    }
}
