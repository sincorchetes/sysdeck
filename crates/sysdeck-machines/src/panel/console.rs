//! `o`: the serial console of the chosen machine, in a tab of the Terminal.

use super::MachinesPanel;
use crate::{job::open_console, notice};
use sysdeck_panel::Job;

impl MachinesPanel {
    /// Asks for the console of the chosen machine. Nothing is asked of a connection that has no
    /// console, or of a machine that is not running (it has none yet): the notice says so.
    pub(crate) fn request_console(&mut self) -> Vec<Job> {
        let Some(machine) = self.chosen_machine() else {
            return vec![];
        };
        let (uuid, name, running) = (
            machine.uuid(),
            machine.name().as_str().to_owned(),
            machine.state().is_active(),
        );
        if !self.hypervisor.capabilities().console {
            self.notice = Some(notice::no_console_here());
            return vec![];
        }
        if !running {
            self.notice = Some(notice::not_running());
            return vec![];
        }
        vec![open_console(self.hypervisor.clone(), uuid, name)]
    }
}
